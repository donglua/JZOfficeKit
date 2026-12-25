pub mod support;

use jz_office_core::{
    parse_path_with_limits, parse_reader, parse_reader_with_limits, search_path_with_options,
    search_path_with_options_to_json, Error, LimitError, LimitKind, ParseLimits, SearchOptions,
};
use std::io::Cursor;
use std::time::Instant;
use support::{
    docx,
    package::{
        archive, content_types, relationships, replace, upsert, xml, Parts, TestResult, PNG,
    },
    pptx, xlsx,
};

fn docx_table_parts(rows: usize, columns: usize) -> TestResult<Parts> {
    let grid = "<w:gridCol w:w=\"2000\"/>".repeat(columns);
    let cell = "<w:tc><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc>".repeat(columns);
    let row = format!("<w:tr>{cell}</w:tr>").repeat(rows);
    let body = format!("<w:tbl><w:tblGrid>{grid}</w:tblGrid>{row}</w:tbl>");
    Ok(vec![
        xml(
            "[Content_Types].xml",
            &content_types(&[("word/document.xml", "wordprocessingml.document.main")]),
        ),
        xml(
            "_rels/.rels",
            &relationships(&[("rOffice", "officeDocument", "word/document.xml")]),
        ),
        xml(
            "word/document.xml",
            &format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body>
</w:document>"#
            ),
        ),
    ])
}

#[test]
fn input_bytes_limit_is_typed_and_configurable() -> TestResult {
    let bytes = archive(&docx_table_parts(1, 1)?)?;
    let total = bytes.len() as u64;
    let limits = ParseLimits {
        max_input_bytes: total - 1,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes.clone()), limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::InputBytes,
            limit,
            actual,
        })) if limit == total - 1 && actual == total
    ));
    // 默认限额下同一文档正常解析
    parse_reader(Cursor::new(bytes))?;
    Ok(())
}

#[test]
fn expanded_bytes_limit_is_typed_and_configurable() -> TestResult {
    let bytes = archive(&docx_table_parts(1, 1)?)?;
    let limits = ParseLimits {
        max_expanded_bytes: 64,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes), limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::ExpandedBytes,
            limit: 64,
            ..
        }))
    ));
    Ok(())
}

#[test]
fn docx_table_rows_and_columns_limits_are_typed() -> TestResult {
    let bytes = archive(&docx_table_parts(3, 3)?)?;
    let row_limits = ParseLimits {
        max_table_rows: 2,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes.clone()), row_limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::TableRows,
            limit: 2,
            actual: 3,
        }))
    ));
    let column_limits = ParseLimits {
        max_table_columns: 2,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes), column_limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::TableColumns,
            limit: 2,
            actual: 3,
        }))
    ));
    Ok(())
}

#[test]
fn pptx_table_rows_and_columns_limits_are_typed() -> TestResult {
    let cell = |text: &str| {
        format!(
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"#
        )
    };
    let rows = format!(
        "<a:tr h=\"360000\">{}{}</a:tr><a:tr h=\"360000\">{}{}</a:tr><a:tr h=\"360000\">{}{}</a:tr>",
        cell("a"),
        cell("b"),
        cell("c"),
        cell("d"),
        cell("e"),
        cell("f"),
    );
    let mut parts = pptx::parts();
    replace(
        &mut parts,
        "ppt/slides/slide2.xml",
        &format!(
            r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
<p:cSld><p:spTree><p:graphicFrame><p:xfrm><a:off x="0" y="0"/><a:ext cx="9144000" cy="2528580"/></p:xfrm>
<a:graphic><a:graphicData><a:tbl><a:tblGrid><a:gridCol w="3048000"/><a:gridCol w="3048000"/></a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic>
</p:graphicFrame></p:spTree></p:cSld></p:sld>"#
        ),
    );
    let bytes = archive(&parts)?;
    let row_limits = ParseLimits {
        max_table_rows: 2,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes.clone()), row_limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::TableRows,
            limit: 2,
            ..
        }))
    ));
    let column_limits = ParseLimits {
        max_table_columns: 1,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes), column_limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::TableColumns,
            limit: 1,
            actual: 2,
        }))
    ));
    Ok(())
}

#[test]
fn xlsx_sheet_rows_and_columns_limits_are_typed() -> TestResult {
    let mut parts = xlsx::parts();
    replace(
        &mut parts,
        "xl/worksheets/sheet2.xml",
        &xlsx::sheet("<sheetData><row r=\"100\"><c r=\"A100\"><v>1</v></c></row></sheetData>"),
    );
    let bytes = archive(&parts)?;
    let row_limits = ParseLimits {
        max_sheet_rows: 50,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes), row_limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::SheetRows,
            limit: 50,
            actual: 100,
        }))
    ));

    let mut parts = xlsx::parts();
    replace(
        &mut parts,
        "xl/worksheets/sheet2.xml",
        &xlsx::sheet("<sheetData><row r=\"1\"><c r=\"AA1\"><v>1</v></c></row></sheetData>"),
    );
    let bytes = archive(&parts)?;
    let column_limits = ParseLimits {
        max_sheet_columns: 10,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes), column_limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::SheetColumns,
            limit: 10,
            actual: 27,
        }))
    ));
    Ok(())
}

/// 把支撑 PNG 的 IHDR 尺寸改写为 4000×3000（核心不解码像素，文件头即计量依据）
fn png_with_dimensions(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = PNG.to_vec();
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}

#[test]
fn image_pixels_limit_counts_declared_dimensions() -> TestResult {
    let mut parts = docx::parts();
    upsert(
        &mut parts,
        "word/media/pixel.png",
        png_with_dimensions(4000, 3000),
    );
    let bytes = archive(&parts)?;
    // 默认上限（2 亿像素）下正常解析
    parse_reader(Cursor::new(bytes.clone()))?;
    // 收紧到 100 万像素后，1200 万像素的图片使解析以类型化错误干净失败
    let limits = ParseLimits {
        max_image_pixels: 1_000_000,
        ..ParseLimits::default()
    };
    let result = parse_reader_with_limits(Cursor::new(bytes), limits);
    assert!(matches!(
        result,
        Err(Error::LimitExceeded(LimitError {
            kind: LimitKind::ImagePixels,
            limit: 1_000_000,
            actual: 12_000_000,
        }))
    ));
    Ok(())
}

struct TempCsv {
    directory: std::path::PathBuf,
    path: std::path::PathBuf,
}

impl TempCsv {
    fn new(name: &str, content: &str) -> TestResult<Self> {
        let directory =
            std::env::temp_dir().join(format!("jz-office-limits-{}-{}", std::process::id(), name));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join(name);
        std::fs::write(&path, content)?;
        Ok(Self { directory, path })
    }
}

impl Drop for TempCsv {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn csv_limits_tighten_truncation_without_erroring() -> TestResult {
    let csv = TempCsv::new("rows.csv", "a,b\n1,2\n3,4\n5,6\n7,8\n")?;
    let limits = ParseLimits {
        max_sheet_rows: 2,
        ..ParseLimits::default()
    };
    // CSV 保持截断语义：不报错，行数被收紧到上限内并给出截断警告
    let document = parse_path_with_limits(&csv.path, limits)?;
    let sheet = &document.sheets[0];
    let max_row = sheet.cells.iter().map(|cell| cell.row).max().unwrap_or(0);
    assert!(
        max_row <= 2,
        "expected rows truncated to <= 2, got {max_row}"
    );
    assert!(
        document
            .warnings
            .iter()
            .any(|warning| warning.contains("truncated")),
        "expected a truncation warning, got {:?}",
        document.warnings
    );
    Ok(())
}

#[test]
fn search_json_carries_docx_region_anchor() -> TestResult {
    let csv = TempCsv::new("anchor.docx", "")?;
    let bytes = archive(&docx::parts())?;
    std::fs::write(&csv.path, &bytes)?;
    // 页眉文本命中应携带 region=HEADER 与区域内块序号
    let json = search_path_with_options_to_json(&csv.path, "示例文档", SearchOptions::default())?;
    let parsed: serde_json::Value = serde_json::from_str(&json)?;
    let first = &parsed[0];
    assert_eq!(first["region"], "HEADER");
    assert_eq!(first["blockIndex"], 0);
    // 大小写敏感选项对路径检索同样生效
    let sensitive = SearchOptions {
        case_sensitive: true,
        whole_word: false,
    };
    let matches = search_path_with_options(&csv.path, "jz office", sensitive)?;
    assert!(matches.is_empty());
    let insensitive = search_path_with_options(&csv.path, "jz office", SearchOptions::default())?;
    assert!(!insensitive.is_empty());
    Ok(())
}

/// 性能基线（普通测试兼回归守卫）：百页级 DOCX 与万行级 XLSX 的解析 + 搜索
/// 必须在宽松时限内完成；实测耗时打印到测试输出供人工核对。
#[test]
fn large_documents_parse_and_search_within_budget() -> TestResult {
    // DOCX：3000 段（约百页），每段带可检索词
    let paragraphs = (0..3000)
        .map(|i| {
            format!(
                "<w:p><w:r><w:t>Paragraph {i} with searchable needle text inside.</w:t></w:r></w:p>"
            )
        })
        .collect::<String>();
    let parts = vec![
        xml(
            "[Content_Types].xml",
            &content_types(&[("word/document.xml", "wordprocessingml.document.main")]),
        ),
        xml(
            "_rels/.rels",
            &relationships(&[("rOffice", "officeDocument", "word/document.xml")]),
        ),
        xml(
            "word/document.xml",
            &format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{paragraphs}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body>
</w:document>"#
            ),
        ),
    ];
    let docx_bytes = archive(&parts)?;
    let started = Instant::now();
    let document = parse_reader(Cursor::new(docx_bytes))?;
    let docx_parse = started.elapsed();
    let started = Instant::now();
    let matches = document.search("needle");
    let docx_search = started.elapsed();
    assert_eq!(matches.len(), 1000, "命中数应被 MAX_SEARCH_MATCHES 截断");
    eprintln!("large docx: parse={docx_parse:?} search={docx_search:?}");
    assert!(
        docx_parse.as_secs() < 20,
        "docx parse too slow: {docx_parse:?}"
    );
    assert!(
        docx_search.as_secs() < 20,
        "docx search too slow: {docx_search:?}"
    );

    // XLSX：10,000 行 × 1 列（单部件 XML 节点数受既有内部上限约束，
    // 宽表在节点上限处以 Xml 错误干净失败，不会挂死，见 xml.rs nodes_limit）
    let rows = (1..=10_000_u32)
        .map(|row| format!("<row r=\"{row}\"><c r=\"A{row}\"><v>{row}</v></c></row>"))
        .collect::<String>();
    let mut parts = xlsx::parts();
    replace(
        &mut parts,
        "xl/worksheets/sheet2.xml",
        &xlsx::sheet(&format!("<sheetData>{rows}</sheetData>")),
    );
    let xlsx_bytes = archive(&parts)?;
    let started = Instant::now();
    let document = parse_reader(Cursor::new(xlsx_bytes))?;
    let xlsx_parse = started.elapsed();
    let started = Instant::now();
    let matches = document.search("9999");
    let xlsx_search = started.elapsed();
    assert!(!matches.is_empty());
    eprintln!("large xlsx: parse={xlsx_parse:?} search={xlsx_search:?}");
    assert!(
        xlsx_parse.as_secs() < 20,
        "xlsx parse too slow: {xlsx_parse:?}"
    );
    assert!(
        xlsx_search.as_secs() < 20,
        "xlsx search too slow: {xlsx_search:?}"
    );
    Ok(())
}
