use super::{alternate, format, notes::NoteKind, skipped, Parser, MAX_TEXT};
use crate::model::{
    AnchorHRelative, AnchorVRelative, Element, ElementType, Paragraph, Run, VertAlign, WrapMode,
};
use crate::xml::Node;
use crate::{Error, Result};

impl Parser<'_> {
    pub(super) fn paragraph(&mut self, node: &Node, in_cell: bool) -> Result<Vec<Element>> {
        let (mut format, font) =
            self.styles
                .paragraph(node, &mut self.numbering, &mut self.document)?;
        let outline_level = if in_cell { None } else { format.outline_level };
        let initial_page_break = !in_cell
            && (format.page_break_before || std::mem::take(&mut self.pending_next_page_break));
        if !in_cell {
            if self.last_contextual
                && format.contextual_spacing
                && !format.style_id.is_empty()
                && self.last_style_id.as_deref() == Some(&format.style_id)
            {
                if let Some(last_block) = self.document.blocks.last_mut() {
                    if let Some(prev_p) = last_block.paragraphs.last_mut() {
                        prev_p.after = 0.0;
                        format.paragraph.before = 0.0;
                    }
                }
            }
            self.last_style_id = Some(format.style_id.clone());
            self.last_contextual = format.contextual_spacing;
        }
        let paragraph = format.paragraph;
        let mut flow = Flow {
            current: paragraph.clone(),
            template: paragraph,
            elements: Vec::new(),
            floating: Vec::new(),
            saw_inline_drawing: false,
            split_inline_drawing: false,
            width: self.flow_width(),
            in_cell,
            limit: if in_cell {
                100
            } else {
                self.block_limit
                    .count
                    .saturating_sub(self.document.blocks.len())
            },
            limit_message: self.block_limit.message,
            text_bytes: self.text_bytes,
            pending_page_break: initial_page_break,
        };
        self.inline(node, &font, &mut flow)?;
        if flow.elements.is_empty() && flow.floating.is_empty() && flow.current.runs.is_empty() {
            let mut mark = font;
            format::font(
                &mut mark,
                node.child("pPr").and_then(|n| n.child("rPr")),
                Some(&self.styles.theme_fonts),
            )?;
            if !mark.hidden {
                flow.text(mark.run("", &mut self.document))?;
            }
        }
        if !flow.current.runs.is_empty() {
            flow.flush()?;
        } else {
            flow.flush_floating()?;
        }
        if flow.pending_page_break && !in_cell {
            self.pending_next_page_break = true;
        }
        if flow.split_inline_drawing {
            self.document.warn(
                "Inline images use separate flow blocks; surrounding layout and spacing are approximate.",
            );
        }
        self.text_bytes = flow.text_bytes;
        self.last_outline_level = outline_level;
        Ok(flow.elements)
    }

    fn note_reference(
        &mut self,
        kind: NoteKind,
        id: &str,
        font: &format::Font,
        flow: &mut Flow,
    ) -> Result<()> {
        let number = self.note_collection_mut(kind).reference(id);
        if let Some(number) = number {
            self.write_note_number(number, font, flow)
        } else {
            self.document
                .warn("DOCX references with missing note targets are omitted.");
            Ok(())
        }
    }

    fn note_mark(&mut self, font: &format::Font, flow: &mut Flow) -> Result<()> {
        if let Some(number) = self.active_note {
            self.write_note_number(number, font, flow)
        } else {
            self.document
                .warn("DOCX note marks outside note bodies are omitted.");
            Ok(())
        }
    }

    fn write_note_number(
        &mut self,
        number: u32,
        font: &format::Font,
        flow: &mut Flow,
    ) -> Result<()> {
        let mut run = font.run(&number.to_string(), &mut self.document);
        run.vert_align = VertAlign::Superscript;
        flow.text(run)
    }

    fn inline(&mut self, parent: &Node, font: &format::Font, flow: &mut Flow) -> Result<()> {
        for node in &parent.children {
            match node.name.as_str() {
                "r" => {
                    let mut font = font.clone();
                    let properties = node.child("rPr");
                    let id = properties
                        .and_then(|n| n.child("rStyle"))
                        .map_or(self.styles.default_character.as_str(), |n| n.attr("val"));
                    for style in self.styles.chain(id, &mut self.document).iter().rev() {
                        format::font(
                            &mut font,
                            style.child("rPr"),
                            Some(&self.styles.theme_fonts),
                        )?;
                    }
                    format::font(&mut font, properties, Some(&self.styles.theme_fonts))?;
                    if font.hidden {
                        continue;
                    }
                    self.inline(node, &font, flow)?;
                }
                "t" => {
                    let mut runs = font.runs(&node.text, &mut self.document);
                    if let Some(link) = &self.active_link {
                        for run in &mut runs {
                            run.link = Some(link.clone());
                        }
                    }
                    flow.texts(runs)?;
                }
                "hyperlink" => {
                    let rid = node.get_attr("r:id").unwrap_or_else(|| node.attr("id"));
                    let resolved = if !rid.is_empty() {
                        self.external_relationships.get(rid).cloned()
                    } else {
                        let anchor = node.attr("anchor").trim();
                        if !anchor.is_empty()
                            && anchor.len() <= 256
                            && !anchor.bytes().any(|b| b < 0x20 || b == 0x7f)
                        {
                            Some(format!("#bookmark:{anchor}"))
                        } else {
                            None
                        }
                    };
                    let prev_link = self.active_link.clone();
                    if resolved.is_some() {
                        self.active_link = resolved;
                    }
                    self.inline(node, font, flow)?;
                    self.active_link = prev_link;
                }
                "bookmarkStart" => {
                    let name = node.attr("name").trim();
                    if !flow.in_cell
                        && !name.is_empty()
                        && !name.starts_with('_')
                        && name.len() <= 256
                        && self.bookmarks.len() < 2000
                    {
                        self.bookmarks
                            .entry(name.to_owned())
                            .or_insert(self.document.blocks.len());
                    }
                }
                "tab" | "ptab" => flow.text(font.run("\t", &mut self.document))?,
                "br" | "cr" => {
                    if node.name == "br" && node.attr("type") == "page" && !flow.in_cell {
                        if !flow.current.runs.is_empty() || !flow.current.bullet.is_empty() {
                            flow.current.after = 0.0;
                            flow.flush()?;
                        } else {
                            flow.flush_floating()?;
                        }
                        flow.current = flow.template.clone();
                        flow.current.before = 0.0;
                        flow.current.bullet.clear();
                        flow.pending_page_break = true;
                    } else {
                        if node.attr("type") == "column" {
                            self.document
                                .warn("Page and column breaks are rendered as line breaks.");
                        }
                        flow.text(font.run("\n", &mut self.document))?;
                    }
                }
                "noBreakHyphen" => flow.text(font.run("\u{2011}", &mut self.document))?,
                "softHyphen" => flow.text(font.run("\u{ad}", &mut self.document))?,
                "footnoteReference" => {
                    self.note_reference(NoteKind::Footnote, node.attr("id"), font, flow)?
                }
                "endnoteReference" => {
                    self.note_reference(NoteKind::Endnote, node.attr("id"), font, flow)?
                }
                "footnoteRef" | "endnoteRef" => self.note_mark(font, flow)?,
                "drawing" => {
                    self.text_bytes = flow.text_bytes;
                    let images = self.drawings(node)?;
                    flow.text_bytes = self.text_bytes;
                    for image in images {
                        if flow.in_cell {
                            flow.cell_image(image)?;
                        } else {
                            flow.image(image)?;
                        }
                    }
                }
                "sdt" => {
                    if let Some(content) = node.child("sdtContent") {
                        self.inline(content, font, flow)?;
                    }
                }
                "AlternateContent" => {
                    if let Some(content) = alternate(node) {
                        self.inline(content, font, flow)?;
                    }
                }
                "sym" => self
                    .document
                    .warn("Symbol fonts are unsupported; symbols are omitted."),
                "pict" | "object" | "txbxContent" => {
                    if matches!(node.name.as_str(), "pict" | "object") {
                        for image in self.legacy_images(node) {
                            if flow.in_cell {
                                flow.cell_image(image)?;
                            } else {
                                flow.image(image)?;
                            }
                        }
                    }
                    if let Some(content) = node.descendant("txbxContent") {
                        if !flow.current.runs.is_empty() {
                            flow.current.after = 0.0;
                            flow.flush()?;
                        } else {
                            flow.flush_floating()?;
                        }
                        for paragraph in content.children.iter().filter(|n| n.name == "p") {
                            for block in self.paragraph(paragraph, flow.in_cell)? {
                                flow.push(block)?;
                            }
                        }
                    }
                }
                name if skipped(name) => (),
                _ => self.inline(node, font, flow)?,
            }
        }
        Ok(())
    }
}

fn utf16_len(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
}

struct Flow {
    template: Paragraph,
    current: Paragraph,
    elements: Vec<Element>,
    floating: Vec<Element>,
    saw_inline_drawing: bool,
    split_inline_drawing: bool,
    width: f32,
    in_cell: bool,
    limit: usize,
    limit_message: &'static str,
    text_bytes: usize,
    pending_page_break: bool,
}

impl Flow {
    fn has_visible_content(&self) -> bool {
        !self.current.bullet.is_empty()
            || self
                .current
                .runs
                .iter()
                .any(|run| !run.text.trim().is_empty())
    }

    fn record_inline_drawing(&mut self, wrap_mode: WrapMode) {
        if wrap_mode != WrapMode::Inline {
            return;
        }
        if self.saw_inline_drawing || self.has_visible_content() {
            self.split_inline_drawing = true;
        }
        self.saw_inline_drawing = true;
    }

    fn texts(&mut self, runs: Vec<Run>) -> Result<()> {
        for run in runs {
            self.text(run)?;
        }
        Ok(())
    }

    fn text(&mut self, run: Run) -> Result<()> {
        self.text_bytes += run.text.len();
        if self.text_bytes > MAX_TEXT {
            return Err(Error::Limit("DOCX text exceeds 8 MiB"));
        }
        if self.saw_inline_drawing && !run.text.trim().is_empty() {
            self.split_inline_drawing = true;
        }
        self.current.runs.push(run);
        Ok(())
    }

    fn image(&mut self, mut image: Element) -> Result<()> {
        if image.wrap_mode == WrapMode::Inline && image.horizontal_align == 0 {
            image.horizontal_align = match self.template.alignment {
                1 => 2,
                2 => 3,
                _ => 1,
            };
        }
        if matches!(image.kind, ElementType::TEXT)
            && !image.text_wrap
            && image.width == 0.0
            && image.paragraphs.len() == 1
            && image.paragraphs[0].alignment == 0
        {
            if image.horizontal_align == 2 {
                image.paragraphs[0].alignment = 1;
            } else if image.horizontal_align == 3 {
                image.paragraphs[0].alignment = 2;
            }
        }
        if image.wrap_mode != WrapMode::Inline {
            if self.elements.len() + self.floating.len() >= self.limit {
                return Err(Error::Limit(self.limit_message));
            }
            if image.anchor_h_relative == AnchorHRelative::Character
                || image.anchor_v_relative == AnchorVRelative::Line
            {
                let mut offset = utf16_len(&self.current.bullet);
                for run in &self.current.runs {
                    offset = offset.saturating_add(utf16_len(&run.text));
                }
                image.anchor_char_offset = Some(offset);
            }
            self.floating.push(image);
            return Ok(());
        }
        self.record_inline_drawing(image.wrap_mode);
        if !self.current.runs.is_empty() || !self.current.bullet.is_empty() {
            self.current.after = 0.0;
            self.flush()?;
        } else {
            self.flush_floating()?;
        }
        self.push(image)?;
        self.current = self.template.clone();
        self.current.before = 0.0;
        self.current.bullet.clear();
        Ok(())
    }

    fn cell_image(&mut self, image: Element) -> Result<()> {
        self.record_inline_drawing(image.wrap_mode);
        if !self.current.runs.is_empty() || !self.current.bullet.is_empty() {
            self.current.after = 0.0;
            self.flush()?;
        }
        if image.image.is_none() && !image.paragraphs.is_empty() {
            self.push(Element {
                width: self.width,
                padding: 0.0,
                paragraphs: image.paragraphs,
                ..Element::default()
            })?;
        } else {
            let mut img_para = self.template.clone();
            img_para.image = image.image;
            img_para.image_width = Some(image.width);
            img_para.image_height = Some(image.height);
            self.push(Element {
                width: self.width,
                padding: 0.0,
                paragraphs: vec![img_para],
                ..Element::default()
            })?;
        }
        self.current = self.template.clone();
        self.current.before = 0.0;
        self.current.bullet.clear();
        Ok(())
    }

    fn flush_floating(&mut self) -> Result<()> {
        if self.floating.is_empty() {
            return Ok(());
        }
        let floating = std::mem::take(&mut self.floating);
        for element in floating {
            self.push(element)?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        self.flush_floating()?;
        let paragraph = std::mem::replace(&mut self.current, self.template.clone());
        self.push(Element {
            width: self.width,
            padding: 0.0,
            paragraphs: vec![paragraph],
            ..Element::default()
        })
    }

    fn push(&mut self, mut element: Element) -> Result<()> {
        if self.elements.len() >= self.limit {
            return Err(Error::Limit(self.limit_message));
        }
        if self.pending_page_break && element.wrap_mode == WrapMode::Inline {
            element.page_break_before = true;
            self.pending_page_break = false;
        }
        self.elements.push(element);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docx_flow_rejects_exceeding_text_limit() {
        let mut flow = Flow {
            template: Paragraph::default(),
            current: Paragraph::default(),
            elements: Vec::new(),
            floating: Vec::new(),
            saw_inline_drawing: false,
            split_inline_drawing: false,
            width: 500.0,
            in_cell: false,
            limit: 5000,
            limit_message: "DOCX exceeds 5000 flow blocks",
            text_bytes: 0,
            pending_page_break: false,
        };
        let chunk = "a".repeat(1024 * 1024);
        let mut result = Ok(());
        for _ in 0..9 {
            result = flow.text(Run {
                text: chunk.clone(),
                ..Run::default()
            });
            if result.is_err() {
                break;
            }
        }
        assert!(matches!(
            result,
            Err(Error::Limit("DOCX text exceeds 8 MiB"))
        ));
    }
}
