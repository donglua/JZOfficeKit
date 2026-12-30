// Donglu Huang (donglua)
pub mod support;

use jz_office_core::annotations::{
    relocate_pptx_anchor, relocate_sidecar_annotations, relocate_xlsx_anchor, Anchor, Annotation,
    AnnotationFilter, AnnotationKind, AnnotationSidecar, AnnotationStatus, DocxAnchor, PdfAnchor,
    PptxAnchor, RelocationStatus, Reply, StructuredLocator, XlsxAnchor,
};
use jz_office_core::model::Document;
use jz_office_core::{parse_reader, Error};
use std::io::Cursor;
use support::package::{archive, replace, Parts, TestResult};
use support::{pptx, xlsx};

const QUOTE: &str = "营收同比增长百分之二十";
const TARGET: &str = "说明：营收同比增长百分之二十，超出预期。";

// ---------------------------------------------------------------------------
// XLSX 锚点
// ---------------------------------------------------------------------------

fn cell(reference: &str, text: &str) -> String {
    format!(r#"<c r="{reference}" t="inlineStr"><is><t>{text}</t></is></c>"#)
}

fn xlsx_document(rows: &str) -> TestResult<Document> {
    let mut parts = xlsx::parts();
    replace(
        &mut parts,
        "xl/worksheets/sheet1.xml",
        &xlsx::sheet(&format!("<sheetData>{rows}</sheetData>")),
    );
    Ok(parse_reader(Cursor::new(archive(&parts)?))?)
}

fn base_xlsx() -> TestResult<Document> {
    xlsx_document(&format!(
        "<row r=\"1\">{}{}</row>",
        cell("A1", "项目"),
        cell("B1", TARGET),
    ))
}

fn capture_xlsx(document: &Document) -> TestResult<XlsxAnchor> {
    let hits = document.search(QUOTE);
    assert_eq!(hits.len(), 1, "fixture must contain exactly one quote hit");
    let hit = &hits[0];
    Ok(XlsxAnchor::capture(
        document,
        &StructuredLocator::from(hit),
        hit.start_char,
        hit.end_char,
    )?)
}

#[test]
fn docx_capture_rejects_non_docx_documents() -> TestResult {
    let xlsx_doc = base_xlsx()?;
    let xlsx_hit = &xlsx_doc.search(QUOTE)[0];
    let xlsx_err = DocxAnchor::capture(
        &xlsx_doc,
        &StructuredLocator::from(xlsx_hit),
        xlsx_hit.start_char,
        xlsx_hit.end_char,
    );
    assert!(matches!(xlsx_err, Err(Error::InvalidAnnotation(_))));

    let pptx_doc = base_pptx()?;
    let pptx_hit = &pptx_doc.search(QUOTE)[0];
    let pptx_err = DocxAnchor::capture(
        &pptx_doc,
        &StructuredLocator::from(pptx_hit),
        pptx_hit.start_char,
        pptx_hit.end_char,
    );
    assert!(matches!(pptx_err, Err(Error::InvalidAnnotation(_))));
    Ok(())
}

#[test]
fn xlsx_anchor_capture_and_round_trip() -> TestResult {
    let document = base_xlsx()?;
    let anchor = capture_xlsx(&document)?;
    assert_eq!(anchor.quoted_text, QUOTE);
    assert_eq!(anchor.sheet_name, "Data");
    assert_eq!(anchor.cell_ref, "B1");
    assert_eq!(anchor.row, 0);
    assert_eq!(anchor.column, 1);
    assert_eq!(anchor.ext.sheet_name.as_deref(), Some("Data"));

    let mut sidecar = AnnotationSidecar::new(Some("book.xlsx".to_string()));
    let mut item = sample_annotation("ann-xlsx");
    item.anchor = Some(Anchor::Xlsx(anchor));
    sidecar.insert(item)?;
    let restored = AnnotationSidecar::from_json(&sidecar.to_json()?)?;
    assert_eq!(restored, sidecar);
    Ok(())
}

#[test]
fn xlsx_relocation_follows_inserted_row() -> TestResult {
    let before = base_xlsx()?;
    let anchor = capture_xlsx(&before)?;

    // 在目标行上方插入一整行：单元格整体下移，引用文本不变。
    let after = xlsx_document(&format!(
        "<row r=\"1\">{}</row><row r=\"2\">{}{}</row>",
        cell("A1", "新增行"),
        cell("A2", "项目"),
        cell("B2", TARGET),
    ))?;
    let result = relocate_xlsx_anchor(&anchor, &after);
    assert_eq!(result.status, RelocationStatus::Located);
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.row, 1);
    assert_eq!(relocated.cell_ref, "B2");
    assert_eq!(relocated.quoted_text, QUOTE);
    Ok(())
}

#[test]
fn xlsx_relocation_orphans_when_quote_removed() -> TestResult {
    let before = base_xlsx()?;
    let anchor = capture_xlsx(&before)?;

    let after = xlsx_document(&format!(
        "<row r=\"1\">{}{}</row>",
        cell("A1", "项目"),
        cell("B1", "说明：整体情况已经完全改写。"),
    ))?;
    let result = relocate_xlsx_anchor(&anchor, &after);
    assert_eq!(result.status, RelocationStatus::Orphaned);
    assert!(result.anchor.is_none());
    Ok(())
}

#[test]
fn xlsx_relocation_orphans_when_ambiguous() -> TestResult {
    let before = base_xlsx()?;
    let anchor = capture_xlsx(&before)?;

    // 原单元格引用消失，另外两个单元格出现与原上下文完全相同的引用：
    // 两个候选无法消歧，应判孤立而不是随便挑一个。
    let after = xlsx_document(&format!(
        "<row r=\"1\">{}{}</row><row r=\"3\">{}</row><row r=\"4\">{}</row>",
        cell("A1", "项目"),
        cell("B1", "说明：数据待补充。"),
        cell("C3", TARGET),
        cell("D4", TARGET),
    ))?;
    let result = relocate_xlsx_anchor(&anchor, &after);
    assert_eq!(result.status, RelocationStatus::Orphaned);
    assert!(result.anchor.is_none());
    Ok(())
}

#[test]
fn xlsx_relocation_uses_context_to_disambiguate() -> TestResult {
    let before = base_xlsx()?;
    let anchor = capture_xlsx(&before)?;

    // 原单元格引用消失；两个新候选里只有一个与原上下文一致，应定位到它。
    let after = xlsx_document(&format!(
        "<row r=\"1\">{}{}</row><row r=\"3\">{}</row><row r=\"4\">{}</row>",
        cell("A1", "项目"),
        cell("B1", "说明：数据待补充。"),
        cell("C3", TARGET),
        cell("D4", "备注：营收同比增长百分之二十。"),
    ))?;
    let result = relocate_xlsx_anchor(&anchor, &after);
    assert_eq!(result.status, RelocationStatus::Located);
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.cell_ref, "C3");
    Ok(())
}

// ---------------------------------------------------------------------------
// PPTX 锚点
// ---------------------------------------------------------------------------

fn replace_in_part(parts: &mut Parts, name: &str, from: &str, to: &str) {
    for (path, bytes) in parts.iter_mut() {
        if *path == name {
            let text = match String::from_utf8(bytes.clone()) {
                Ok(text) => text,
                Err(_) => panic!("fixture part must be utf8"),
            };
            assert!(
                text.contains(from),
                "fixture part {name} must contain {from}"
            );
            *bytes = text.replace(from, to).into_bytes();
            return;
        }
    }
    panic!("fixture part missing: {name}");
}

fn pptx_document(first_title: &str, second_title: &str) -> TestResult<Document> {
    let mut parts = pptx::parts();
    replace_in_part(
        &mut parts,
        "ppt/slides/slide1.xml",
        "Second English",
        first_title,
    );
    replace_in_part(
        &mut parts,
        "ppt/slides/slide2.xml",
        "First &#x4E2D;&#x6587;",
        second_title,
    );
    Ok(parse_reader(Cursor::new(archive(&parts)?))?)
}

const PPTX_TARGET: &str = "目标段落：营收同比增长百分之二十，超出预期。";

fn base_pptx() -> TestResult<Document> {
    pptx_document(PPTX_TARGET, "结尾页，总结与展望。")
}

fn capture_pptx(document: &Document) -> TestResult<PptxAnchor> {
    let hits = document.search(QUOTE);
    assert_eq!(hits.len(), 1, "fixture must contain exactly one quote hit");
    let hit = &hits[0];
    Ok(PptxAnchor::capture(
        document,
        &StructuredLocator::from(hit),
        hit.start_char,
        hit.end_char,
    )?)
}

#[test]
fn pptx_anchor_capture_and_round_trip() -> TestResult {
    let document = base_pptx()?;
    let anchor = capture_pptx(&document)?;
    assert_eq!(anchor.quoted_text, QUOTE);
    assert_eq!(anchor.ext.page_index, Some(anchor.slide_index));

    let mut sidecar = AnnotationSidecar::new(Some("deck.pptx".to_string()));
    let mut item = sample_annotation("ann-pptx");
    item.anchor = Some(Anchor::Pptx(anchor));
    sidecar.insert(item)?;
    let restored = AnnotationSidecar::from_json(&sidecar.to_json()?)?;
    assert_eq!(restored, sidecar);
    Ok(())
}

#[test]
fn pptx_relocation_located_on_same_document() -> TestResult {
    let document = base_pptx()?;
    let anchor = capture_pptx(&document)?;
    let result = relocate_pptx_anchor(&anchor, &document);
    assert_eq!(result.status, RelocationStatus::Located);
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.locator, anchor.locator);
    Ok(())
}

#[test]
fn pptx_relocation_follows_quote_to_other_slide() -> TestResult {
    let before = base_pptx()?;
    let anchor = capture_pptx(&before)?;

    // 引用从原幻灯片消失、只在另一张幻灯片出现：唯一候选直接定位。
    let after = pptx_document("目标段落：内容待补充。", PPTX_TARGET)?;
    let result = relocate_pptx_anchor(&anchor, &after);
    assert_eq!(result.status, RelocationStatus::Located);
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_ne!(relocated.slide_index, anchor.slide_index);
    assert_eq!(relocated.quoted_text, QUOTE);
    Ok(())
}

#[test]
fn pptx_relocation_orphans_when_quote_removed() -> TestResult {
    let before = base_pptx()?;
    let anchor = capture_pptx(&before)?;

    let after = pptx_document("目标段落：整体已经完全改写。", "结尾页，总结与展望。")?;
    let result = relocate_pptx_anchor(&anchor, &after);
    assert_eq!(result.status, RelocationStatus::Orphaned);
    assert!(result.anchor.is_none());
    Ok(())
}

#[test]
fn pptx_relocation_orphans_when_ambiguous() -> TestResult {
    let before = base_pptx()?;
    let anchor = capture_pptx(&before)?;

    // 原幻灯片引用消失；另一张幻灯片的标题与表格单元格出现与原上下文
    // 完全相同的引用，两个候选无法消歧，应判孤立。
    let mut parts = pptx::parts();
    replace_in_part(
        &mut parts,
        "ppt/slides/slide1.xml",
        "Second English",
        "目标段落：内容待补充。",
    );
    replace_in_part(
        &mut parts,
        "ppt/slides/slide2.xml",
        "First &#x4E2D;&#x6587;",
        PPTX_TARGET,
    );
    replace_in_part(&mut parts, "ppt/slides/slide2.xml", "Language", PPTX_TARGET);
    let after = parse_reader(Cursor::new(archive(&parts)?))?;
    let result = relocate_pptx_anchor(&anchor, &after);
    assert_eq!(result.status, RelocationStatus::Orphaned);
    assert!(result.anchor.is_none());
    Ok(())
}

// ---------------------------------------------------------------------------
// PDF 几何锚点（仅 sidecar）
// ---------------------------------------------------------------------------

#[test]
fn pdf_anchor_round_trip() -> TestResult {
    // 多行选区逐行一个矩形，不存并集。
    let rects = vec![[10.0, 20.0, 100.0, 50.0], [10.0, 80.0, 60.0, 50.0]];
    let pdf = PdfAnchor::new(2, rects.clone(), "选区原文片段")?;
    assert_eq!(pdf.rects, rects);
    assert_eq!(pdf.quote, "选区原文片段");
    assert_eq!(pdf.coord_space, "pdf_user_space_unrotated");
    assert_eq!(pdf.origin, "lower_left");
    assert_eq!(pdf.unit, "pt");
    assert_eq!(pdf.base_box, None);
    assert_eq!(pdf.ext.page_index, Some(2));
    assert_eq!(pdf.ext.rects, Some(rects));

    let mut sidecar = AnnotationSidecar::new(Some("scan.pdf".to_string()));
    let mut item = sample_annotation("ann-pdf");
    item.anchor = Some(Anchor::Pdf(pdf));
    sidecar.insert(item)?;
    let json = sidecar.to_json()?;
    assert!(
        json.contains("\"pdf\""),
        "sidecar json must tag the pdf variant"
    );
    assert!(json.contains("\"rects\""), "json: {json}");
    assert!(
        json.contains("\"coord_space\": \"pdf_user_space_unrotated\""),
        "json: {json}"
    );
    let restored = AnnotationSidecar::from_json(&json)?;
    assert_eq!(restored, sidecar);
    Ok(())
}

#[test]
fn pdf_anchor_validation_rejects_bad_rect() -> TestResult {
    // 矩形数组为空、宽高非正、非有限值在构建时直接报错。
    assert!(matches!(
        PdfAnchor::new(0, vec![], ""),
        Err(Error::InvalidAnnotation(_))
    ));
    assert!(matches!(
        PdfAnchor::new(0, vec![[0.0, 0.0, 0.0, 10.0]], ""),
        Err(Error::InvalidAnnotation(_))
    ));
    assert!(matches!(
        PdfAnchor::new(0, vec![[0.0, 0.0, f32::NAN, 10.0]], ""),
        Err(Error::InvalidAnnotation(_))
    ));
    // 第二个矩形非法同样报错，不因第一个合法而放行。
    assert!(matches!(
        PdfAnchor::new(0, vec![[0.0, 0.0, 10.0, 10.0], [0.0, 0.0, -1.0, 10.0]], ""),
        Err(Error::InvalidAnnotation(_))
    ));
    // ext 与本体口径漂移时 validate 报错，insert 也会拦下。
    let drifted = PdfAnchor {
        page_index: 0,
        rects: vec![[0.0, 0.0, 10.0, 10.0]],
        quote: String::new(),
        coord_space: jz_office_core::annotations::PDF_COORD_SPACE.to_string(),
        origin: jz_office_core::annotations::PDF_COORD_ORIGIN.to_string(),
        unit: jz_office_core::annotations::PDF_COORD_UNIT.to_string(),
        base_box: None,
        ext: jz_office_core::annotations::LocatorExtension {
            page_index: Some(9),
            ..Default::default()
        },
    };
    assert!(matches!(
        drifted.validate(),
        Err(Error::InvalidAnnotation(_))
    ));
    let mut sidecar = AnnotationSidecar::new(None);
    let mut item = sample_annotation("ann-pdf-bad");
    item.anchor = Some(Anchor::Pdf(drifted));
    assert!(matches!(
        sidecar.insert(item),
        Err(Error::InvalidAnnotation(_))
    ));
    Ok(())
}

#[test]
fn pdf_anchor_quote_truncation_and_coord_space_validation() -> TestResult {
    // 构建时截断到上限；手写超长 quote 与非固定坐标自述在校验时报错。
    let long_quote = "原".repeat(jz_office_core::annotations::MAX_PDF_QUOTE_CHARS + 10);
    let pdf = PdfAnchor::new(0, vec![[0.0, 0.0, 10.0, 10.0]], &long_quote)?;
    assert_eq!(
        pdf.quote.chars().count(),
        jz_office_core::annotations::MAX_PDF_QUOTE_CHARS
    );

    let mut untruncated = pdf.clone();
    untruncated.quote = long_quote;
    assert!(matches!(
        untruncated.validate(),
        Err(Error::InvalidAnnotation(_))
    ));

    let mut wrong_space = pdf;
    wrong_space.coord_space = "pdfkit_page_space".to_string();
    assert!(matches!(
        wrong_space.validate(),
        Err(Error::InvalidAnnotation(_))
    ));
    Ok(())
}

#[test]
fn pdf_anchor_from_json_and_load_path_reject_invalid_rect_and_ext() -> TestResult {
    let zero_width = r#"{
      "schema_version": 1,
      "annotations": [{
        "id": "bad-pdf-1",
        "author": "reviewer",
        "created_at": "2026-12-29T10:00:00+08:00",
        "modified_at": "2026-12-29T10:00:00+08:00",
        "kind": "comment",
        "body": "bad",
        "anchor": {
          "format": "pdf",
          "page_index": 0,
          "rects": [[0.0, 0.0, 0.0, 1.0]]
        }
      }]
    }"#;
    assert!(matches!(
        AnnotationSidecar::from_json(zero_width),
        Err(Error::InvalidAnnotation(_))
    ));

    let drifted_ext = r#"{
      "schema_version": 1,
      "annotations": [{
        "id": "bad-pdf-2",
        "author": "reviewer",
        "created_at": "2026-12-29T10:00:00+08:00",
        "modified_at": "2026-12-29T10:00:00+08:00",
        "kind": "comment",
        "body": "bad",
        "anchor": {
          "format": "pdf",
          "page_index": 1,
          "rects": [[0.0, 0.0, 10.0, 10.0]],
          "ext": { "page_index": 9 }
        }
      }]
    }"#;
    assert!(matches!(
        AnnotationSidecar::from_json(drifted_ext),
        Err(Error::InvalidAnnotation(_))
    ));

    // 坐标自述不是固定口径时加载期校验同样拒绝。
    let wrong_coord_space = r#"{
      "schema_version": 1,
      "annotations": [{
        "id": "bad-pdf-3",
        "author": "reviewer",
        "created_at": "2026-12-29T10:00:00+08:00",
        "modified_at": "2026-12-29T10:00:00+08:00",
        "kind": "comment",
        "body": "bad",
        "anchor": {
          "format": "pdf",
          "page_index": 0,
          "rects": [[0.0, 0.0, 10.0, 10.0]],
          "coord_space": "pdfkit_page_space",
          "origin": "lower_left",
          "unit": "pt"
        }
      }]
    }"#;
    assert!(matches!(
        AnnotationSidecar::from_json(wrong_coord_space),
        Err(Error::InvalidAnnotation(_))
    ));

    let tmp_path = std::env::temp_dir().join(format!(
        "jz-office-invalid-pdf-sidecar-{}.json",
        std::process::id()
    ));
    std::fs::write(&tmp_path, zero_width)?;
    let load_err = AnnotationSidecar::load_path(&tmp_path);
    let _ = std::fs::remove_file(&tmp_path);
    assert!(matches!(load_err, Err(Error::InvalidAnnotation(_))));
    Ok(())
}

// ---------------------------------------------------------------------------
// 批注管理 API
// ---------------------------------------------------------------------------

fn sample_annotation(id: &str) -> Annotation {
    Annotation {
        id: id.to_string(),
        author: "reviewer".to_string(),
        created_at: "2026-12-29T10:00:00+08:00".to_string(),
        modified_at: "2026-12-29T10:00:00+08:00".to_string(),
        kind: AnnotationKind::Comment,
        body: "正文".to_string(),
        status: AnnotationStatus::Open,
        deleted: false,
        replies: Vec::new(),
        anchor: None,
    }
}

fn managed_sidecar() -> TestResult<AnnotationSidecar> {
    let mut sidecar = AnnotationSidecar::new(Some("doc.docx".to_string()));
    sidecar.insert(sample_annotation("a1"))?;
    let mut resolved = sample_annotation("a2");
    resolved.kind = AnnotationKind::Highlight;
    resolved.status = AnnotationStatus::Resolved;
    sidecar.insert(resolved)?;
    sidecar.insert(sample_annotation("a3"))?;
    Ok(sidecar)
}

#[test]
fn management_list_filters_by_status_kind_and_deleted() -> TestResult {
    let mut sidecar = managed_sidecar()?;
    assert_eq!(sidecar.list(&AnnotationFilter::default()).len(), 3);
    assert_eq!(
        sidecar
            .list(&AnnotationFilter {
                status: Some(AnnotationStatus::Open),
                ..Default::default()
            })
            .len(),
        2
    );
    assert_eq!(
        sidecar
            .list(&AnnotationFilter {
                kind: Some(AnnotationKind::Highlight),
                ..Default::default()
            })
            .len(),
        1
    );

    sidecar.soft_delete("a1", "2026-12-29T11:00:00+08:00")?;
    // 默认口径不含软删；显式 include_deleted 才出现。
    assert_eq!(sidecar.list(&AnnotationFilter::default()).len(), 2);
    assert_eq!(
        sidecar
            .list(&AnnotationFilter {
                include_deleted: true,
                ..Default::default()
            })
            .len(),
        3
    );
    assert_eq!(sidecar.active().count(), 2);
    Ok(())
}

#[test]
fn management_insert_rejects_duplicate_id() -> TestResult {
    let mut sidecar = managed_sidecar()?;
    assert!(matches!(
        sidecar.insert(sample_annotation("a1")),
        Err(Error::InvalidAnnotation(_))
    ));
    Ok(())
}

#[test]
fn management_reply_resolve_reopen_and_soft_delete() -> TestResult {
    let mut sidecar = managed_sidecar()?;

    sidecar.reply_to(
        "a3",
        Reply {
            id: "r1".to_string(),
            author: "author".to_string(),
            created_at: "2026-12-29T10:30:00+08:00".to_string(),
            modified_at: "2026-12-29T10:30:00+08:00".to_string(),
            body: "已处理。".to_string(),
            deleted: false,
        },
    )?;
    let a3 = sidecar.get("a3").ok_or("a3 missing")?;
    assert_eq!(a3.replies.len(), 1);
    assert_eq!(a3.modified_at, "2026-12-29T10:30:00+08:00");

    sidecar.resolve("a3", "2026-12-29T10:40:00+08:00")?;
    assert_eq!(
        sidecar.get("a3").ok_or("a3 missing")?.status,
        AnnotationStatus::Resolved
    );
    sidecar.reopen("a3", "2026-12-29T10:50:00+08:00")?;
    let a3 = sidecar.get("a3").ok_or("a3 missing")?;
    assert_eq!(a3.status, AnnotationStatus::Open);
    assert_eq!(a3.modified_at, "2026-12-29T10:50:00+08:00");

    // 不存在的 id 全部报错；软删后不能再回复或改状态；重复软删为无操作。
    assert!(sidecar.reply_to("missing", sample_reply()).is_err());
    assert!(sidecar
        .resolve("missing", "2026-12-29T11:00:00+08:00")
        .is_err());
    assert!(sidecar
        .soft_delete("missing", "2026-12-29T11:00:00+08:00")
        .is_err());
    sidecar.soft_delete("a3", "2026-12-29T11:00:00+08:00")?;
    assert!(sidecar.get("a3").ok_or("a3 missing")?.deleted);
    assert!(sidecar.reply_to("a3", sample_reply()).is_err());
    assert!(sidecar.resolve("a3", "2026-12-29T11:10:00+08:00").is_err());
    sidecar.soft_delete("a3", "2026-12-29T11:20:00+08:00")?;
    assert_eq!(
        sidecar.get("a3").ok_or("a3 missing")?.modified_at,
        "2026-12-29T11:00:00+08:00"
    );
    Ok(())
}

fn sample_reply() -> Reply {
    Reply {
        id: "r-x".to_string(),
        author: "author".to_string(),
        created_at: "2026-12-29T11:00:00+08:00".to_string(),
        modified_at: "2026-12-29T11:00:00+08:00".to_string(),
        body: "回复".to_string(),
        deleted: false,
    }
}

// ---------------------------------------------------------------------------
// sidecar 级批量重定位
// ---------------------------------------------------------------------------

fn pdf_annotation(id: &str) -> TestResult<Annotation> {
    let mut item = sample_annotation(id);
    item.anchor = Some(Anchor::Pdf(PdfAnchor::new(
        2,
        vec![[10.0, 20.0, 100.0, 50.0]],
        "选区原文",
    )?));
    Ok(item)
}

#[test]
fn sidecar_relocate_mixed_variants_against_xlsx() -> TestResult {
    let document = base_xlsx()?;
    let xlsx_anchor = capture_xlsx(&document)?;

    let mut sidecar = AnnotationSidecar::new(Some("book.xlsx".to_string()));
    let mut xlsx_item = sample_annotation("ann-xlsx");
    xlsx_item.anchor = Some(Anchor::Xlsx(xlsx_anchor.clone()));
    sidecar.insert(xlsx_item)?;
    sidecar.insert(pdf_annotation("ann-pdf")?)?;
    sidecar.insert(sample_annotation("ann-plain"))?;

    let results = relocate_sidecar_annotations(&sidecar, &document);
    // 逐条同序对应：xlsx 已定位、pdf 跳过重定位原样返回、无锚点恒已定位。
    let ids: Vec<&str> = results.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, vec!["ann-xlsx", "ann-pdf", "ann-plain"]);
    assert!(results
        .iter()
        .all(|item| item.status == RelocationStatus::Located));
    match results[0].anchor.as_ref().ok_or("xlsx anchor missing")? {
        Anchor::Xlsx(anchor) => assert_eq!(anchor, &xlsx_anchor),
        other => panic!("expected xlsx anchor, got {other:?}"),
    }
    match results[1].anchor.as_ref().ok_or("pdf anchor missing")? {
        Anchor::Pdf(anchor) => {
            assert_eq!(anchor.page_index, 2);
            assert_eq!(anchor.rects, vec![[10.0, 20.0, 100.0, 50.0]]);
        }
        other => panic!("expected pdf anchor, got {other:?}"),
    }
    assert!(results[2].anchor.is_none());
    // 批量重定位不修改 sidecar 本身。
    assert_eq!(sidecar.list(&AnnotationFilter::default()).len(), 3);
    Ok(())
}

#[test]
fn sidecar_relocate_orphans_removed_quote_but_not_pdf() -> TestResult {
    let before = base_xlsx()?;
    let mut sidecar = AnnotationSidecar::new(Some("book.xlsx".to_string()));
    let mut xlsx_item = sample_annotation("ann-xlsx");
    xlsx_item.anchor = Some(Anchor::Xlsx(capture_xlsx(&before)?));
    sidecar.insert(xlsx_item)?;
    sidecar.insert(pdf_annotation("ann-pdf")?)?;

    let after = xlsx_document(&format!(
        "<row r=\"1\">{}{}</row>",
        cell("A1", "项目"),
        cell("B1", "说明：整体情况已经完全改写。"),
    ))?;
    let results = relocate_sidecar_annotations(&sidecar, &after);
    assert_eq!(results[0].status, RelocationStatus::Orphaned);
    assert!(results[0].anchor.is_none());
    // PDF 几何锚点无文本可校验，原文变化不影响它。
    assert_eq!(results[1].status, RelocationStatus::Located);
    assert!(results[1].anchor.is_some());
    Ok(())
}

#[test]
fn sidecar_relocate_follows_inserted_row() -> TestResult {
    let before = base_xlsx()?;
    let mut sidecar = AnnotationSidecar::new(Some("book.xlsx".to_string()));
    let mut xlsx_item = sample_annotation("ann-xlsx");
    xlsx_item.anchor = Some(Anchor::Xlsx(capture_xlsx(&before)?));
    sidecar.insert(xlsx_item)?;

    let after = xlsx_document(&format!(
        "<row r=\"1\">{}</row><row r=\"2\">{}{}</row>",
        cell("A1", "新增行"),
        cell("A2", "项目"),
        cell("B2", TARGET),
    ))?;
    let results = relocate_sidecar_annotations(&sidecar, &after);
    assert_eq!(results[0].status, RelocationStatus::Located);
    match results[0].anchor.as_ref().ok_or("anchor missing")? {
        Anchor::Xlsx(anchor) => {
            assert_eq!(anchor.row, 1);
            assert_eq!(anchor.cell_ref, "B2");
        }
        other => panic!("expected xlsx anchor, got {other:?}"),
    }
    Ok(())
}

#[test]
fn sidecar_relocate_pptx_located_on_same_document() -> TestResult {
    let document = base_pptx()?;
    let mut sidecar = AnnotationSidecar::new(Some("deck.pptx".to_string()));
    let mut pptx_item = sample_annotation("ann-pptx");
    pptx_item.anchor = Some(Anchor::Pptx(capture_pptx(&document)?));
    sidecar.insert(pptx_item)?;
    sidecar.insert(pdf_annotation("ann-pdf")?)?;

    let results = relocate_sidecar_annotations(&sidecar, &document);
    assert_eq!(results[0].status, RelocationStatus::Located);
    match results[0].anchor.as_ref().ok_or("anchor missing")? {
        Anchor::Pptx(anchor) => assert_eq!(anchor.quoted_text, QUOTE),
        other => panic!("expected pptx anchor, got {other:?}"),
    }
    assert_eq!(results[1].status, RelocationStatus::Located);
    Ok(())
}
