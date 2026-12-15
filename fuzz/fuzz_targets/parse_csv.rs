#![no_main]

//! CSV/TSV 只经路径入口解析（扩展名决定分隔符种类），因此落临时文件后走
//! `parse_path` 与元数据速读。首字节奇偶切换 .csv/.tsv。

use libfuzzer_sys::fuzz_target;
use std::io::Write;

fuzz_target!(|data: &[u8]| {
    if data.is_empty() || data.len() > 1024 * 1024 {
        return;
    }
    let ext = if data[0] % 2 == 0 { "csv" } else { "tsv" };
    let path = std::env::temp_dir().join(format!("jz-office-fuzz-{}.{ext}", std::process::id()));
    if let Ok(mut file) = std::fs::File::create(&path) {
        if file.write_all(&data[1..]).is_ok() {
            drop(file);
            if let Ok(document) = jz_office_core::parse_path(&path) {
                let _ = serde_json::to_string(&document);
            }
            let _ = jz_office_core::metadata_path_to_json(&path);
            jz_office_core::evict_package_cache(&path);
        }
    }
});
