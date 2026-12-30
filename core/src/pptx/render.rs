#[cfg(feature = "pptx")]
use super::colors::Theme;
#[cfg(feature = "pptx")]
use super::geometry::Bounds;
#[cfg(feature = "pptx")]
use super::inheritance;
#[cfg(feature = "pptx")]
use super::parts::Part;
#[cfg(feature = "pptx")]
use super::styles::Styles;
#[cfg(feature = "pptx")]
use super::text::{RunOverride, Text};
#[cfg(feature = "pptx")]
use super::transform::{self, Transform};
#[cfg(feature = "pptx")]
use super::{flag, relation_id, Budget};
use crate::model::{Document, ImageCrop};
#[cfg(feature = "pptx")]
use crate::model::{Element, ElementType, GradientFill, Page, Paragraph};
use crate::xml::Node;
#[cfg(feature = "pptx")]
use crate::{Package, Result};

#[cfg(feature = "pptx")]
pub(super) struct Render<'a> {
    pub doc: &'a mut Document,
    pub theme: &'a Theme,
    pub pkg: &'a mut Package,
    pub budget: &'a mut Budget,
    pub defaults: Option<&'a Node>,
    pub layout: Option<&'a Node>,
    pub master: Option<&'a Node>,
    pub background_gradient: Option<GradientFill>,
    /// 包级 `ppt/tableStyles.xml`；`None` 表示该包没有表样式定义库。
    pub table_styles: Option<&'a Part>,
    /// 幻灯片部件路径到 1-based 页码的映射，供内部跳转超链接（`hlinksldjump`）解析。
    pub slide_pages: &'a std::collections::HashMap<String, usize>,
}

#[cfg(feature = "pptx")]
#[derive(Clone, Copy)]
pub(super) struct ShapeTree<'a> {
    pub part: &'a Part,
    pub inherited: bool,
    pub transform: Transform,
}

#[cfg(feature = "pptx")]
impl Render<'_> {
    pub fn background(&mut self, page: &mut Page, sources: [&Part; 3]) -> Result<()> {
        for part in sources {
            let Some(bg) = part.root.child("cSld").and_then(|n| n.child("bg")) else {
                continue;
            };
            if let Some(properties) = bg.child("bgPr") {
                let picture = properties
                    .child("blipFill")
                    .and_then(|n| n.child("blip"))
                    .and_then(|n| part.rels.get(relation_id(n, "embed")))
                    .filter(|p| self.pkg.has(p));
                if let Some(path) = picture {
                    self.pkg.note_image_part(path);
                    let background = Element {
                        kind: ElementType::IMAGE,
                        width: page.width,
                        height: page.height,
                        image: Some(path.clone()),
                        ..Element::default()
                    };
                    self.emit(page, background, Transform::IDENTITY)?;
                } else if let Some(gradient) = self.theme.gradient(properties, self.doc) {
                    self.background_gradient = Some(gradient.clone());
                    let background = Element {
                        kind: ElementType::RECT,
                        width: page.width,
                        height: page.height,
                        fill_gradient: Some(gradient),
                        ..Element::default()
                    };
                    self.emit(page, background, Transform::IDENTITY)?;
                } else {
                    page.background = self.theme.fill(properties, page.background, self.doc);
                }
            } else if let Some(reference) = bg.child("bgRef") {
                page.background = self
                    .theme
                    .fill_reference(reference, page.background, self.doc);
            }
            return Ok(());
        }
        Ok(())
    }

    pub fn tree(&mut self, part: &Part, inherited: bool, page: &mut Page) -> Result<()> {
        super::unsupported::warn(&part.root, self.doc);
        let Some(tree) = inheritance::tree(&part.root) else {
            return Ok(());
        };
        self.shapes(
            tree,
            ShapeTree {
                part,
                inherited,
                transform: Transform::IDENTITY,
            },
            page,
        )
    }

    pub(super) fn shapes(
        &mut self,
        tree: &Node,
        scope: ShapeTree<'_>,
        page: &mut Page,
    ) -> Result<()> {
        for shape in &tree.children {
            if scope.inherited && inheritance::placeholder(shape).is_some() {
                continue;
            }
            let hidden = shape
                .children
                .iter()
                .find(|n| n.name.starts_with("nv"))
                .and_then(|n| n.child("cNvPr"))
                .is_some_and(|n| flag(n.attr("hidden"), false));
            if hidden {
                continue;
            }
            match shape.name.as_str() {
                "nvGrpSpPr" | "grpSpPr" | "extLst" => continue,
                "AlternateContent" => {
                    if let Some(branch) = super::unsupported::select_alternate(shape) {
                        self.shapes(branch.node, scope, page)?;
                    }
                    continue;
                }
                "grpSp" => {
                    self.budget.object()?;
                    if let Some(transform) = scope.transform.group(shape) {
                        if transform::flipped(shape) {
                            self.doc.warn("PPTX group flips are not supported.");
                        }
                        self.shapes(shape, ShapeTree { transform, ..scope }, page)?;
                    } else {
                        self.doc
                            .warn("PPTX groups with invalid or excessive transforms were omitted.");
                    }
                    continue;
                }
                "sp" | "cxnSp" | "pic" | "graphicFrame" => (),
                _ => {
                    self.doc.warn("Unsupported PPTX shape content was omitted.");
                    continue;
                }
            }
            let chain = if scope.inherited {
                vec![shape]
            } else {
                inheritance::chain(shape, self.layout, self.master)
            };
            let Some(raw_bounds) = Bounds::parse(&chain) else {
                self.doc
                    .warn("PPTX shapes with missing or invalid absolute bounds were omitted.");
                continue;
            };
            let Some((bounds, transform)) = raw_bounds.in_slide_units(scope.transform) else {
                self.doc
                    .warn("PPTX elements with excessive transformed bounds were omitted.");
                continue;
            };
            match shape.name.as_str() {
                "pic" => {
                    if let Some(element) = self.picture(scope.part, shape, bounds) {
                        self.emit(page, element, transform)?;
                    }
                }
                "graphicFrame" => {
                    if let Some(rel_ids) = shape
                        .child("graphic")
                        .and_then(|n| n.child("graphicData"))
                        .and_then(|n| n.child("relIds"))
                    {
                        self.diagram(scope.part, rel_ids, raw_bounds, scope.transform, page)?;
                    } else {
                        for element in self.graphic(scope.part, shape, bounds)? {
                            self.emit(page, element, transform)?;
                        }
                    }
                }
                _ => {
                    let mut element = bounds.element(ElementType::RECT);
                    let supported = Styles {
                        doc: self.doc,
                        theme: self.theme,
                    }
                    .drawing(&chain, &mut element);
                    if chain
                        .iter()
                        .rev()
                        .find_map(|node| node.get_attr("useBgFill"))
                        .is_some_and(|value| flag(value, false))
                    {
                        element.fill = page.background;
                        element.fill_gradient = self.background_gradient.clone().map(|mut fill| {
                            fill.in_slide_space = true;
                            fill
                        });
                    }
                    let shape_link = shape_hyperlink(shape, scope.part, self.slide_pages);
                    if shape_link.is_some() {
                        element.link = shape_link.clone();
                    }
                    if supported
                        && (element.fill != 0
                            || element.fill_gradient.is_some()
                            || element.stroke != 0
                            || shape.child("txBody").is_none())
                    {
                        self.emit(page, element, transform)?;
                    }
                    if let Some(body) = shape.child("txBody") {
                        let (tx_bounds, tx_transform) = shape
                            .child("txXfrm")
                            .and_then(Bounds::from_xfrm)
                            .and_then(|b| b.in_slide_units(scope.transform))
                            .unwrap_or((bounds, transform));
                        if let Some(mut text) = tx_bounds.text_element(&chain, self.doc) {
                            text.paragraphs = self.paragraphs(scope.part, body, &chain)?;
                            if text.link.is_none() {
                                text.link = shape_link;
                            }
                            if !text.paragraphs.is_empty() {
                                self.emit(page, text, tx_transform)?;
                            }
                        } else {
                            self.doc
                                .warn("PPTX text with empty or excessive bounds was omitted.");
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn picture(&mut self, part: &Part, shape: &Node, bounds: Bounds) -> Option<Element> {
        let fill = shape.child("blipFill");
        let blip = fill.and_then(|n| n.child("blip"));
        let path = blip.and_then(|n| part.rels.get(relation_id(n, "embed")));
        let Some(path) = path.filter(|p| self.pkg.has(p)) else {
            self.doc
                .warn("PPTX linked or missing pictures were omitted.");
            return None;
        };
        self.pkg.note_image_part(path);
        let image_crop = fill
            .and_then(|n| n.child("srcRect"))
            .and_then(|crop| parse_image_crop(crop, self.doc));
        if fill.is_some_and(|n| n.child("tile").is_some())
            || blip.is_some_and(|n| !n.children.is_empty())
        {
            self.doc
                .warn("PPTX picture tiling and effects are not supported.");
        }
        let mut element = bounds.element(ElementType::IMAGE);
        element.image = Some(path.clone());
        element.image_crop = image_crop;
        element.paths = Styles::picture_mask_paths(
            shape,
            [element.width, element.height],
            self.doc,
            "PPTX picture masks use rectangular bounds.",
        );
        if let Some(line) = shape.child("spPr").and_then(|p| p.child("ln")) {
            if line.child("noFill").is_none() {
                Styles {
                    doc: self.doc,
                    theme: self.theme,
                }
                .line_only(shape, &mut element);
            }
        }
        element.link = shape_hyperlink(shape, part, self.slide_pages);
        Some(element)
    }

    pub fn paragraphs(
        &mut self,
        part: &Part,
        body: &Node,
        chain: &[&Node],
    ) -> Result<Vec<Paragraph>> {
        Text {
            doc: self.doc,
            theme: self.theme,
            budget: self.budget,
            defaults: self.defaults,
            master: self.master,
            chain,
            part: Some(part),
            slide_pages: Some(self.slide_pages),
        }
        .read(body)
    }

    /// 以调用方给定的 `tcTxStyle` 覆盖项读取段落，供 PPTX 表格注入表头样式。
    pub(super) fn paragraphs_with_override(
        &mut self,
        part: &Part,
        body: &Node,
        chain: &[&Node],
        override_run: &RunOverride,
    ) -> Result<Vec<Paragraph>> {
        Text {
            doc: self.doc,
            theme: self.theme,
            budget: self.budget,
            defaults: self.defaults,
            master: self.master,
            chain,
            part: Some(part),
            slide_pages: Some(self.slide_pages),
        }
        .read_with_override(body, override_run)
    }

    fn emit(&mut self, page: &mut Page, mut element: Element, transform: Transform) -> Result<()> {
        self.budget.object()?;
        self.budget.path_commands += element
            .paths
            .iter()
            .map(|path| path.commands.len())
            .sum::<usize>();
        if self.budget.path_commands > 100_000 {
            return Err(crate::Error::Limit(
                "PPTX exceeds 100000 custom path commands",
            ));
        }
        element.transform = transform.0;
        if !transform.accepts(&element) || !super::drawing::prepare(&mut element, page, self.doc) {
            self.doc
                .warn("PPTX elements with excessive transformed bounds were omitted.");
            return Ok(());
        }
        page.elements.push(element);
        Ok(())
    }
}

const MIN_SOURCE_FRACTION: f32 = 0.001;

#[cfg(feature = "pptx")]
fn parse_image_crop(crop: &Node, doc: &mut Document) -> Option<ImageCrop> {
    parse_image_crop_with_warning(
        crop,
        "PPTX pictures with invalid crop bounds use the full image.",
        doc,
    )
}

/// 与 [`parse_image_crop`] 同一裁剪规则，告警文案由调用方指定，供 XLSX 工作表图片复用。
pub(crate) fn parse_image_crop_with_warning(
    crop: &Node,
    warning: &str,
    doc: &mut Document,
) -> Option<ImageCrop> {
    let Some(image_crop) = crop_values(crop) else {
        doc.warn(warning);
        return None;
    };
    let source_width = 1.0 - image_crop.left - image_crop.right;
    let source_height = 1.0 - image_crop.top - image_crop.bottom;
    if source_width > MIN_SOURCE_FRACTION && source_height > MIN_SOURCE_FRACTION {
        Some(image_crop)
    } else {
        doc.warn(warning);
        None
    }
}

fn crop_values(crop: &Node) -> Option<ImageCrop> {
    Some(ImageCrop {
        left: crop_percent(crop, "l")?,
        top: crop_percent(crop, "t")?,
        right: crop_percent(crop, "r")?,
        bottom: crop_percent(crop, "b")?,
    })
}

fn crop_percent(node: &Node, attr: &str) -> Option<f32> {
    let Some(raw) = node.get_attr(attr) else {
        return Some(0.0);
    };
    let value = parse_crop_percent(raw)?;
    if (0.0..=1.0).contains(&value) {
        Some(value)
    } else {
        None
    }
}

fn parse_crop_percent(value: &str) -> Option<f32> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let parsed = if let Some(percent) = value.strip_suffix('%') {
        percent.trim().parse::<f32>().ok()? / 100.0
    } else {
        value.parse::<f32>().ok()? / 100_000.0
    };
    parsed.is_finite().then_some(parsed)
}

/// 解析形状或图片 `nv*Pr/cNvPr/hlinkClick` 上的超链接目标。
#[cfg(feature = "pptx")]
fn shape_hyperlink(
    shape: &Node,
    part: &Part,
    slide_pages: &std::collections::HashMap<String, usize>,
) -> Option<String> {
    let hlink = shape
        .children
        .iter()
        .find(|n| n.name.starts_with("nv"))
        .and_then(|nv| nv.child("cNvPr"))
        .and_then(|c| c.child("hlinkClick"))?;
    super::text_style::resolve_pptx_hlink(hlink, part, slide_pages)
}
