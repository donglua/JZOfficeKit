// Donglu Huang (donglua)
pub mod support;

use jz_office_core::{
    annotation_capture_docx_to_json, annotation_capture_pptx_to_json,
    annotation_capture_xlsx_to_json, annotation_insert_json, annotation_pdf_anchor_to_json,
    annotation_reply_json, annotation_set_status_json, annotation_sidecar_load_to_json,
    annotation_sidecar_save_from_json, annotation_soft_delete_json, annotation_update_body_json,
    annotations_relocate_to_json, parse_reader, AnnotationSidecar, Error, StructuredLocator,
    SIDECAR_SCHEMA_VERSION,
};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use support::package::{archive, replace, TestResult};
use support::{docx, pptx, xlsx};

const QUOTE: &str = "营收同比增长百分之二十";
const TARGET: &str = "说明：营收同比增长百分之二十，超出预期。";

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> TestResult<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "jz-office-ann-bridge-{label}-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn docx_bytes(text: &str) -> TestResult<Vec<u8>> {
    let mut parts = docx::parts();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:body><w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>\
         <w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/></w:sectPr></w:body></w:document>"
    );
    replace(&mut parts, "word/document.xml", &xml);
    archive(&parts)
}

fn xlsx_bytes(text: &str) -> TestResult<Vec<u8>> {
    let mut parts = xlsx::parts();
    let body = format!(
        "<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>{text}</t></is></c></row></sheetData>"
    );
    replace(&mut parts, "xl/worksheets/sheet1.xml", &xlsx::sheet(&body));
    archive(&parts)
}

fn pptx_bytes(text: &str) -> TestResult<Vec<u8>> {
    let mut parts = pptx::parts();
    for (name, bytes) in &mut parts {
        if *name == "ppt/slides/slide1.xml" {
            let content = String::from_utf8(bytes.clone())?;
            *bytes = content.replace("Second English", text).into_bytes();
        }
    }
    archive(&parts)
}

fn first_hit(bytes: &[u8]) -> TestResult<(String, u32, u32)> {
    let doc = parse_reader(Cursor::new(bytes.to_vec()))?;
    let hits = doc.search(QUOTE);
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    let locator_json = serde_json::to_string(&StructuredLocator::from(hit))?;
    Ok((locator_json, hit.start_char, hit.end_char))
}

#[test]
fn sidecar_load_missing_save_round_trip_and_reject_future_version() -> TestResult {
    let dir = TempDir::new("sidecar")?;
    let sidecar_path = dir.path("doc.jzann.json");

    let empty_json = annotation_sidecar_load_to_json(&sidecar_path)?;
    let empty = AnnotationSidecar::from_json(&empty_json)?;
    assert_eq!(empty.schema_version, SIDECAR_SCHEMA_VERSION);
    assert!(empty.annotations.is_empty());

    annotation_sidecar_save_from_json(&sidecar_path, &empty_json)?;
    let loaded_json = annotation_sidecar_load_to_json(&sidecar_path)?;
    let loaded = AnnotationSidecar::from_json(&loaded_json)?;
    assert_eq!(loaded, empty);

    let future_path = dir.path("future.jzann.json");
    std::fs::write(
        &future_path,
        format!(
            r#"{{"schema_version":{},"annotations":[]}}"#,
            SIDECAR_SCHEMA_VERSION + 1
        ),
    )?;
    let err = annotation_sidecar_load_to_json(&future_path)
        .err()
        .ok_or("expected future schema version error")?;
    assert!(matches!(err, Error::UnsupportedSidecarVersion { .. }));
    Ok(())
}

#[test]
fn capture_three_formats_pdf_anchor_manage_and_relocate() -> TestResult {
    let dir = TempDir::new("ops")?;
    let docx_data = docx_bytes(TARGET)?;
    let xlsx_data = xlsx_bytes(TARGET)?;
    let pptx_data = pptx_bytes(TARGET)?;
    let docx_path = dir.path("a.docx");
    let xlsx_path = dir.path("b.xlsx");
    let pptx_path = dir.path("c.pptx");
    std::fs::write(&docx_path, &docx_data)?;
    std::fs::write(&xlsx_path, &xlsx_data)?;
    std::fs::write(&pptx_path, &pptx_data)?;

    let (d_loc, d_s, d_e) = first_hit(&docx_data)?;
    let docx_anchor = annotation_capture_docx_to_json(&docx_path, &d_loc, d_s, d_e)?;
    assert!(docx_anchor.contains(r#""format":"docx""#));

    let (x_loc, x_s, x_e) = first_hit(&xlsx_data)?;
    let xlsx_anchor = annotation_capture_xlsx_to_json(&xlsx_path, &x_loc, x_s, x_e)?;
    assert!(xlsx_anchor.contains(r#""format":"xlsx""#));

    let (p_loc, p_s, p_e) = first_hit(&pptx_data)?;
    let pptx_anchor = annotation_capture_pptx_to_json(&pptx_path, &p_loc, p_s, p_e)?;
    assert!(pptx_anchor.contains(r#""format":"pptx""#));

    let pdf_anchor = annotation_pdf_anchor_to_json(0, "[[10,20,100,12]]", "PDF原文")?;
    assert!(pdf_anchor.contains(r#""format":"pdf""#));

    let base = AnnotationSidecar::new(Some("a.docx".to_owned())).to_json()?;
    let annotation_json = format!(
        r#"{{"id":"a1","author":"u","created_at":"2026-12-31T10:00:00+08:00","modified_at":"2026-12-31T10:00:00+08:00","kind":"comment","body":"初稿","status":"open","deleted":false,"replies":[],"anchor":{docx_anchor}}}"#
    );
    let inserted = annotation_insert_json(&base, &annotation_json)?;
    let updated =
        annotation_update_body_json(&inserted, "a1", "修订稿", "2026-12-31T10:05:00+08:00")?;
    assert!(updated.contains("修订稿"));

    let reply_json = r#"{"id":"r1","author":"v","created_at":"2026-12-31T10:06:00+08:00","modified_at":"2026-12-31T10:06:00+08:00","body":"同意","deleted":false}"#;
    let replied = annotation_reply_json(&updated, "a1", reply_json)?;
    let resolved =
        annotation_set_status_json(&replied, "a1", "resolved", "2026-12-31T10:07:00+08:00")?;
    assert!(resolved.contains(r#""status": "resolved""#));
    let reopened =
        annotation_set_status_json(&resolved, "a1", "open", "2026-12-31T10:08:00+08:00")?;
    assert!(reopened.contains(r#""status": "open""#));

    let bad_status =
        annotation_set_status_json(&reopened, "a1", "invalid", "2026-12-31T10:09:00+08:00")
            .err()
            .ok_or("expected invalid status error")?;
    assert!(matches!(bad_status, Error::InvalidAnnotation(_)));

    let located = annotations_relocate_to_json(&docx_path, &reopened)?;
    assert!(located.contains(r#""status":"located""#));
    let orphaned = annotations_relocate_to_json(&xlsx_path, &reopened)?;
    assert!(orphaned.contains(r#""status":"orphaned""#));

    let deleted = annotation_soft_delete_json(&reopened, "a1", "2026-12-31T10:10:00+08:00")?;
    let deleted_twice = annotation_soft_delete_json(&deleted, "a1", "2026-12-31T10:11:00+08:00")?;
    assert_eq!(deleted, deleted_twice);
    Ok(())
}
