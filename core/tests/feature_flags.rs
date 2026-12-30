//! 验证 Cargo feature 裁剪后的运行时行为：启用的格式正常解析，未启用的格式返回清晰错误且不 panic。

use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn minimal_package(main_part: &str, main_xml: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut buffer);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="{main_part}"/>
</Relationships>"#
        );
        writer.start_file("_rels/.rels", options)?;
        writer.write_all(rels.as_bytes())?;
        writer.start_file(main_part, options)?;
        writer.write_all(main_xml.as_bytes())?;
        writer.finish()?;
    }
    Ok(buffer.into_inner())
}

fn minimal_docx() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    minimal_package(
        "word/document.xml",
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>Hello feature flag</w:t></w:r></w:p>
  </w:body>
</w:document>"#,
    )
}

fn minimal_pptx() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    minimal_package(
        "ppt/presentation.xml",
        r#"<?xml version="1.0" encoding="UTF-8"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#,
    )
}

fn minimal_xlsx() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    minimal_package(
        "xl/workbook.xml",
        r#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>"#,
    )
}

#[test]
fn docx_feature_behavior() -> TestResult {
    let result = jz_office_core::parse_reader(Cursor::new(minimal_docx()?));
    #[cfg(feature = "docx")]
    {
        let doc = result?;
        assert!(matches!(doc.kind, jz_office_core::model::Kind::DOCX));
    }
    #[cfg(not(feature = "docx"))]
    {
        let Err(err) = result else {
            return Err("docx should fail when feature is disabled".into());
        };
        assert!(
            err.to_string().contains("DOCX support is disabled"),
            "unexpected error: {err}"
        );
    }
    Ok(())
}

#[test]
fn pptx_feature_behavior() -> TestResult {
    let result = jz_office_core::parse_reader(Cursor::new(minimal_pptx()?));
    let Err(err) = result else {
        return Err("minimal pptx without slides should fail".into());
    };
    #[cfg(not(feature = "pptx"))]
    assert!(
        err.to_string().contains("PPTX support is disabled"),
        "unexpected error: {err}"
    );
    #[cfg(feature = "pptx")]
    assert!(
        !err.to_string().contains("disabled"),
        "unexpected disabled error: {err}"
    );
    Ok(())
}

#[test]
fn xlsx_feature_behavior() -> TestResult {
    let result = jz_office_core::parse_reader(Cursor::new(minimal_xlsx()?));
    let Err(err) = result else {
        return Err("minimal xlsx without sheets should fail".into());
    };
    #[cfg(not(feature = "xlsx"))]
    assert!(
        err.to_string().contains("XLSX support is disabled"),
        "unexpected error: {err}"
    );
    #[cfg(feature = "xlsx")]
    assert!(
        !err.to_string().contains("disabled"),
        "unexpected disabled error: {err}"
    );
    Ok(())
}
