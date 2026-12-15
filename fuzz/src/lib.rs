//! fuzz target 共用入口：完整解析 + 首屏解析 + JSON 序列化。
//!
//! 解析不可信文档的契约是返回 `Err`，而不是 panic、挂死或无界分配；
//! libFuzzer 的 timeout / rss_limit 负责捕获后两类问题。

use std::io::Cursor;

pub fn parse_package_bytes(data: &[u8]) {
    if let Ok(document) =
        jz_office_core::parse_reader_scoped(Cursor::new(data.to_vec()), jz_office_core::Scope::Full)
    {
        let _ = serde_json::to_string(&document);
    }
    let _ = jz_office_core::parse_reader_scoped(
        Cursor::new(data.to_vec()),
        jz_office_core::Scope::FirstViewport,
    );
}
