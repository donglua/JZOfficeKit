// Donglu Huang (donglua)
pub mod support;

use jz_office_core::annotations::{
    relocate_docx_anchor, Anchor, Annotation, AnnotationKind, AnnotationSidecar, AnnotationStatus,
    DocxAnchor, Reply, StructuredLocator,
};
use jz_office_core::model::Document;
use jz_office_core::{parse_reader, Error};
use std::io::Cursor;
use support::{
    docx,
    package::{archive, replace, TestResult},
};

const P1: &str = "季度报告第一段，包含关键结论。";
const P2: &str = "目标段落：营收同比增长百分之二十，超出预期。";
const P3: &str = "结尾段落，总结与展望。";
const QUOTE: &str = "营收同比增长百分之二十";

fn document_xml(paragraphs: &[&str]) -> String {
    let mut body = String::new();
    for text in paragraphs {
        body.push_str(&format!(
            "<w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\n<w:body>{body}\n<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>\n</w:body></w:document>"
    )
}

fn parse_doc(paragraphs: &[&str]) -> TestResult<Document> {
    let mut parts = docx::parts();
    replace(&mut parts, "word/document.xml", &document_xml(paragraphs));
    Ok(parse_reader(Cursor::new(archive(&parts)?))?)
}

/// 在文档中检索 QUOTE 并据命中位置捕获锚点（走 SearchMatch → StructuredLocator 的公开路径）。
fn capture_quote_anchor(document: &Document) -> TestResult<DocxAnchor> {
    let hits = document.search(QUOTE);
    assert_eq!(hits.len(), 1, "fixture must contain exactly one quote hit");
    let hit = &hits[0];
    let locator = StructuredLocator::from(hit);
    Ok(DocxAnchor::capture(
        document,
        &locator,
        hit.start_char,
        hit.end_char,
    )?)
}

fn sample_annotation(anchor: DocxAnchor) -> Annotation {
    Annotation {
        id: "ann-1".to_string(),
        author: "reviewer".to_string(),
        created_at: "2026-12-29T10:00:00+08:00".to_string(),
        modified_at: "2026-12-29T10:00:00+08:00".to_string(),
        kind: AnnotationKind::Comment,
        body: "这段结论需要复核数据来源。".to_string(),
        status: AnnotationStatus::Open,
        deleted: false,
        replies: vec![Reply {
            id: "reply-1".to_string(),
            author: "author".to_string(),
            created_at: "2026-12-29T10:05:00+08:00".to_string(),
            modified_at: "2026-12-29T10:05:00+08:00".to_string(),
            body: "已补上数据出处。".to_string(),
            deleted: false,
        }],
        anchor: Some(Anchor::Docx(anchor)),
    }
}

#[test]
fn sidecar_round_trip_preserves_annotations() -> TestResult {
    let document = parse_doc(&[P1, P2, P3])?;
    let anchor = capture_quote_anchor(&document)?;
    assert_eq!(anchor.quoted_text, QUOTE);

    let mut sidecar = AnnotationSidecar::new(Some("report.docx".to_string()));
    sidecar.add(sample_annotation(anchor));
    let mut deleted = sample_annotation(capture_quote_anchor(&document)?);
    deleted.id = "ann-2".to_string();
    deleted.kind = AnnotationKind::Highlight;
    deleted.deleted = true;
    sidecar.add(deleted);

    let json = sidecar.to_json()?;
    let restored = AnnotationSidecar::from_json(&json)?;
    assert_eq!(restored, sidecar);
    assert_eq!(restored.active().count(), 1);
    let first = restored.get("ann-1").ok_or("ann-1 missing")?;
    assert_eq!(first.active_replies().count(), 1);
    Ok(())
}

#[test]
fn sidecar_save_and_load_path_round_trip() -> TestResult {
    let document = parse_doc(&[P1, P2, P3])?;
    let mut sidecar = AnnotationSidecar::new(Some("report.docx".to_string()));
    sidecar.add(sample_annotation(capture_quote_anchor(&document)?));

    let dir = std::env::temp_dir().join("jz-office-annotations-test");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("report.docx.annotations.json");
    sidecar.save_path(&path)?;
    let loaded = AnnotationSidecar::load_path(&path)?;
    assert_eq!(loaded, sidecar);
    std::fs::remove_file(&path)?;
    Ok(())
}

#[test]
fn sidecar_save_path_overwrites_preserves_perms_and_cleans_tmp() -> TestResult {
    let dir =
        std::env::temp_dir().join(format!("jz-office-annotations-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;

    let path_a = dir.join("a.json");
    let path_b = dir.join("a.annotations");
    let sidecar_a = AnnotationSidecar::new(Some("a.docx".to_string()));
    let sidecar_b = AnnotationSidecar::new(Some("b.docx".to_string()));
    sidecar_a.save_path(&path_a)?;
    sidecar_b.save_path(&path_b)?;
    assert_eq!(AnnotationSidecar::load_path(&path_a)?, sidecar_a);
    assert_eq!(AnnotationSidecar::load_path(&path_b)?, sidecar_b);

    // 覆盖已有文件并保留权限
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path_a, std::fs::Permissions::from_mode(0o600))?;
        sidecar_b.save_path(&path_a)?;
        let mode = std::fs::metadata(&path_a)?.permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    // 确认无残留 .tmp 文件
    let leftovers: Vec<_> = std::fs::read_dir(&dir)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn migration_from_v0_upgrades_without_data_loss() -> TestResult {
    // 0 版：无 schema_version，正文字段名为 text，无 kind/status/deleted/replies/modified_at。
    let v0 = r#"{
      "document_name": "legacy.docx",
      "annotations": [
        {
          "id": "old-1",
          "author": "reviewer",
          "created_at": "2026-12-20T09:00:00+08:00",
          "text": "旧版批注正文",
          "anchor": {
            "format": "docx",
            "locator": {
              "page_index": 0,
              "element_index": 1,
              "region": "body",
              "block_index": 1,
              "paragraph_index": 0
            },
            "start_char": 5,
            "end_char": 16,
            "quoted_text": "营收同比增长百分之二十",
            "quote_hash": "32dc90986c1410d0",
            "prefix": "目标段落：",
            "suffix": "，超出预期。"
          }
        }
      ]
    }"#;
    let sidecar = AnnotationSidecar::from_json(v0)?;
    assert_eq!(sidecar.schema_version, 1);
    let item = sidecar.get("old-1").ok_or("old-1 missing")?;
    assert_eq!(item.body, "旧版批注正文");
    assert_eq!(item.kind, AnnotationKind::Comment);
    assert_eq!(item.status, AnnotationStatus::Open);
    assert!(!item.deleted);
    assert!(item.replies.is_empty());
    assert_eq!(item.modified_at, item.created_at);
    match item.anchor.as_ref().ok_or("anchor missing")? {
        Anchor::Docx(anchor) => {
            assert_eq!(anchor.quoted_text, "营收同比增长百分之二十");
            assert_eq!(anchor.start_char, 5);
        }
        other => panic!("expected docx anchor, got {other:?}"),
    }
    Ok(())
}

#[test]
fn unknown_newer_schema_version_is_rejected() -> TestResult {
    let future = r#"{ "schema_version": 99, "annotations": [] }"#;
    match AnnotationSidecar::from_json(future) {
        Err(Error::UnsupportedSidecarVersion { found, supported }) => {
            assert_eq!(found, 99);
            assert_eq!(supported, 1);
        }
        other => panic!("expected UnsupportedSidecarVersion, got {other:?}"),
    }
    for invalid in [
        r#"{ "schema_version": "1", "annotations": [] }"#,
        r#"{ "schema_version": 1.5, "annotations": [] }"#,
        r#"{ "schema_version": -1, "annotations": [] }"#,
    ] {
        assert!(matches!(
            AnnotationSidecar::from_json(invalid),
            Err(Error::InvalidAnnotation(_))
        ));
    }
    Ok(())
}

#[test]
fn relocation_survives_single_char_edit_elsewhere() -> TestResult {
    let before = parse_doc(&[P1, P2, P3])?;
    let anchor = capture_quote_anchor(&before)?;

    // 改一个字：第一段「结论」→「结论」中的「结」改为「接」，引用段落本身不动。
    let edited_p1 = P1.replace('结', "接");
    assert_ne!(edited_p1, P1);
    let after = parse_doc(&[&edited_p1, P2, P3])?;

    let result = relocate_docx_anchor(&anchor, &after);
    assert_eq!(
        result.status,
        jz_office_core::annotations::RelocationStatus::Located
    );
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.quoted_text, QUOTE);
    assert_eq!(relocated.locator, anchor.locator);
    assert_eq!(relocated.start_char, anchor.start_char);
    assert_eq!(relocated.end_char, anchor.end_char);
    Ok(())
}

#[test]
fn relocation_follows_inserted_paragraph() -> TestResult {
    let before = parse_doc(&[P1, P2, P3])?;
    let anchor = capture_quote_anchor(&before)?;

    // 在引用段落之前插入一整段：段落序号整体后移，重定位应跟到新位置。
    let after = parse_doc(&[P1, "新增段落，插在目标段落之前。", P2, P3])?;
    let result = relocate_docx_anchor(&anchor, &after);
    assert_eq!(
        result.status,
        jz_office_core::annotations::RelocationStatus::Located
    );
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.quoted_text, QUOTE);
    assert_eq!(
        relocated.locator.block_index,
        anchor.locator.block_index.map(|idx| idx + 1)
    );
    assert_eq!(relocated.start_char, anchor.start_char);
    Ok(())
}

#[test]
fn relocation_orphans_when_quote_removed() -> TestResult {
    let before = parse_doc(&[P1, P2, P3])?;
    let anchor = capture_quote_anchor(&before)?;

    // 引用原文整段被改写：原文消失，应判孤立而不是错位到别处。
    let after = parse_doc(&[P1, "目标段落：整体经营情况已经完全改写。", P3])?;
    let result = relocate_docx_anchor(&anchor, &after);
    assert_eq!(
        result.status,
        jz_office_core::annotations::RelocationStatus::Orphaned
    );
    assert!(result.anchor.is_none());
    Ok(())
}

#[test]
fn capture_rejects_out_of_bounds_range() -> TestResult {
    let document = parse_doc(&[P1, P2, P3])?;
    let hits = document.search(QUOTE);
    let locator = StructuredLocator::from(&hits[0]);
    let err = DocxAnchor::capture(&document, &locator, 0, 10_000);
    assert!(matches!(err, Err(Error::InvalidAnnotation(_))));
    let mut no_region = locator.clone();
    no_region.region = None;
    assert!(matches!(
        DocxAnchor::capture(&document, &no_region, 0, 2),
        Err(Error::InvalidAnnotation(_))
    ));
    let mut no_block = locator;
    no_block.block_index = None;
    assert!(matches!(
        DocxAnchor::capture(&document, &no_block, 0, 2),
        Err(Error::InvalidAnnotation(_))
    ));
    Ok(())
}

#[test]
fn relocation_prefers_unique_context_over_stale_original_position() -> TestResult {
    let before = parse_doc(&["A 重复文本 B", "C 重复文本 D"])?;
    let hits = before.search("重复文本");
    assert_eq!(hits.len(), 2);
    let hit_c = hits
        .iter()
        .find(|hit| hit.block_index == Some(1))
        .ok_or("hit C missing")?;
    let anchor = DocxAnchor::capture(
        &before,
        &StructuredLocator::from(hit_c),
        hit_c.start_char,
        hit_c.end_char,
    )?;
    assert_eq!(anchor.prefix, "C ");
    assert_eq!(anchor.suffix, " D");

    // 在文首插入一段后，旧 block_index=1 恰好落到 A 且字符偏移相同；
    // 唯一上下文匹配的应为 block_index=2 的 C，而不是 A。
    let after = parse_doc(&["文首新增段落", "A 重复文本 B", "C 重复文本 D"])?;
    let result = relocate_docx_anchor(&anchor, &after);
    assert_eq!(
        result.status,
        jz_office_core::annotations::RelocationStatus::Located
    );
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.locator.block_index, Some(2));
    assert_eq!(relocated.prefix, "C ");
    assert_eq!(relocated.suffix, " D");
    Ok(())
}

#[test]
fn relocation_preserves_overlapping_match_position() -> TestResult {
    let document = parse_doc(&["aaaa"])?;
    let hits = document.search("aaa");
    assert!(!hits.is_empty());
    let locator = StructuredLocator::from(&hits[0]);
    let anchor = DocxAnchor::capture(&document, &locator, 1, 4)?;
    assert_eq!(anchor.quoted_text, "aaa");
    assert_eq!(anchor.prefix, "a");
    assert_eq!(anchor.suffix, "");

    // 未编辑文档中 `"aaa"` 在 0 与 1 存在重叠匹配，不应被 match_indices 误移到 0..3。
    let result = relocate_docx_anchor(&anchor, &document);
    assert_eq!(
        result.status,
        jz_office_core::annotations::RelocationStatus::Located
    );
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.start_char, 1);
    assert_eq!(relocated.end_char, 4);

    // 若两处重叠匹配上下文均缺失（例如整段变为 "xaaaay" -> 只剩 0 处不匹配，改用
    // "aaa" 重复出现且原位置被移到中间），应正确识别全部重叠候选。
    let ambiguous = parse_doc(&["aaaaa"])?;
    let mut shifted_anchor = anchor;
    shifted_anchor.prefix = "x".to_string();
    shifted_anchor.suffix = "y".to_string();
    let shifted_result = relocate_docx_anchor(&shifted_anchor, &ambiguous);
    // 原位置 1..4 仍唯一命中（上下文无匹配时回退原位置）；若把原位置改到越界处则应判孤立。
    assert_eq!(
        shifted_result.status,
        jz_office_core::annotations::RelocationStatus::Located
    );
    shifted_anchor.start_char = 10;
    shifted_anchor.end_char = 13;
    let orphan_result = relocate_docx_anchor(&shifted_anchor, &ambiguous);
    assert_eq!(
        orphan_result.status,
        jz_office_core::annotations::RelocationStatus::Orphaned
    );
    Ok(())
}

#[test]
fn relocation_orphans_when_candidates_exceed_limit() -> TestResult {
    let repeated = "标".repeat(jz_office_core::annotations::MAX_RELOCATION_CANDIDATES + 5);
    let doc = parse_doc(&[&repeated])?;
    let hits = doc.search("标");
    let locator = StructuredLocator::from(&hits[0]);
    let anchor = DocxAnchor::capture(&doc, &locator, 0, 1)?;
    let result = relocate_docx_anchor(&anchor, &doc);
    assert_eq!(
        result.status,
        jz_office_core::annotations::RelocationStatus::Orphaned
    );
    assert!(result.anchor.is_none());
    Ok(())
}

#[test]
fn relocation_handles_non_bmp_surrogate_pairs_and_context_window() -> TestResult {
    // 超过 CONTEXT_CHARS 的前缀 + 代理对字符 😀（UTF-16 占 2 码元）
    let long_prefix = "前".repeat(40);
    let text = format!("{long_prefix}😀目标词汇😀后文");
    let doc = parse_doc(&[&text])?;
    let hits = doc.search("目标词汇");
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    let anchor = DocxAnchor::capture(
        &doc,
        &StructuredLocator::from(hit),
        hit.start_char,
        hit.end_char,
    )?;
    assert_eq!(anchor.prefix.chars().count(), 32);
    assert!(anchor.prefix.ends_with('😀'));
    assert_eq!(anchor.start_char, 42);
    assert_eq!(anchor.end_char, 46);

    let result = relocate_docx_anchor(&anchor, &doc);
    assert_eq!(
        result.status,
        jz_office_core::annotations::RelocationStatus::Located
    );
    let relocated = result.anchor.ok_or("relocated anchor missing")?;
    assert_eq!(relocated.start_char, 42);
    assert_eq!(relocated.end_char, 46);
    assert_eq!(relocated.prefix, anchor.prefix);
    assert_eq!(relocated.suffix, anchor.suffix);
    Ok(())
}

#[test]
fn relocation_validates_quote_hash_and_preserves_ext() -> TestResult {
    let before = parse_doc(&[P1, P2, P3])?;
    let mut anchor = capture_quote_anchor(&before)?;
    anchor.ext.part_uri = Some("word/document.xml".to_string());

    // 同区域重定位应保留 ext.part_uri
    let after = parse_doc(&[P1, "前插段落", P2, P3])?;
    let located = relocate_docx_anchor(&anchor, &after);
    assert_eq!(
        located.status,
        jz_office_core::annotations::RelocationStatus::Located
    );
    assert_eq!(
        located
            .anchor
            .ok_or("anchor missing")?
            .ext
            .part_uri
            .as_deref(),
        Some("word/document.xml")
    );

    // 坏 quote_hash / 倒置区间：重定位判孤立，from_json 拒绝载入。
    let mut bad_hash = anchor.clone();
    bad_hash.quote_hash = "0000000000000000".to_string();
    assert_eq!(
        relocate_docx_anchor(&bad_hash, &before).status,
        jz_office_core::annotations::RelocationStatus::Orphaned
    );
    let mut sidecar = AnnotationSidecar::new(Some("report.docx".to_string()));
    sidecar.add(sample_annotation(bad_hash));
    assert!(matches!(
        AnnotationSidecar::from_json(&sidecar.to_json()?),
        Err(Error::InvalidAnnotation(_))
    ));

    let mut reversed = anchor;
    reversed.start_char = 10;
    reversed.end_char = 5;
    assert_eq!(
        relocate_docx_anchor(&reversed, &before).status,
        jz_office_core::annotations::RelocationStatus::Orphaned
    );
    let mut sidecar_rev = AnnotationSidecar::new(Some("report.docx".to_string()));
    sidecar_rev.add(sample_annotation(reversed));
    assert!(matches!(
        AnnotationSidecar::from_json(&sidecar_rev.to_json()?),
        Err(Error::InvalidAnnotation(_))
    ));
    Ok(())
}

#[test]
fn update_body_updates_body_and_timestamp() -> TestResult {
    let document = parse_doc(&[P1, P2, P3])?;
    let mut sidecar = AnnotationSidecar::new(Some("report.docx".to_string()));
    sidecar.add(sample_annotation(capture_quote_anchor(&document)?));

    sidecar.update_body("ann-1", "复核后更新的正文。", "2026-12-29T12:00:00+08:00")?;
    let item = sidecar.get("ann-1").ok_or("ann-1 missing")?;
    assert_eq!(item.body, "复核后更新的正文。");
    assert_eq!(item.modified_at, "2026-12-29T12:00:00+08:00");
    // 正文编辑不触碰其它字段。
    assert_eq!(item.created_at, "2026-12-29T10:00:00+08:00");
    assert_eq!(item.status, AnnotationStatus::Open);
    Ok(())
}

#[test]
fn update_body_rejects_missing_and_deleted() -> TestResult {
    let document = parse_doc(&[P1, P2, P3])?;
    let mut sidecar = AnnotationSidecar::new(Some("report.docx".to_string()));
    let mut deleted = sample_annotation(capture_quote_anchor(&document)?);
    deleted.deleted = true;
    sidecar.add(deleted);

    // 不存在与已软删都报错，且已软删批注的正文不被改动。
    assert!(matches!(
        sidecar.update_body("missing", "x", "2026-12-29T12:00:00+08:00"),
        Err(Error::InvalidAnnotation(_))
    ));
    assert!(matches!(
        sidecar.update_body("ann-1", "x", "2026-12-29T12:00:00+08:00"),
        Err(Error::InvalidAnnotation(_))
    ));
    let item = sidecar.get("ann-1").ok_or("ann-1 missing")?;
    assert_eq!(item.body, "这段结论需要复核数据来源。");
    assert_eq!(item.modified_at, "2026-12-29T10:00:00+08:00");
    Ok(())
}
