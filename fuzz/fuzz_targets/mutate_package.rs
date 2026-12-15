#![no_main]

//! 结构化变异：原始字节变异大多死在 ZIP CRC/中央目录校验，进不了 XML 解析层。
//! 本 target 以综合样例为种子，解开部件后按输入字节驱动变异（改字节、截断、
//! 插入、删除、复制片段、改部件名），再以 STORED 方式重打包（CRC 正确），
//! 使变异真正到达各格式解析器与限额组合面。

use libfuzzer_sys::fuzz_target;
use std::io::{Cursor, Read, Write};

const SAMPLES: [&[u8]; 3] = [
    include_bytes!("../../demo/src/main/assets/samples/sample.docx"),
    include_bytes!("../../demo/src/main/assets/samples/sample.pptx"),
    include_bytes!("../../demo/src/main/assets/samples/sample.xlsx"),
];

/// xorshift64*：以输入内容播种，同一输入恒产生同一变异包，便于复现。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: usize) -> usize {
        if bound == 0 {
            0
        } else {
            (self.next() % bound as u64) as usize
        }
    }
}

fuzz_target!(|data: &[u8]| {
    if data.is_empty() || data.len() > 64 * 1024 {
        return;
    }
    let sample = SAMPLES[data[0] as usize % SAMPLES.len()];
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    for &byte in data {
        seed = (seed ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3);
    }
    let mut rng = Rng(seed | 1);

    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(sample)) else {
        return;
    };
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(index) else {
            return;
        };
        let mut content = Vec::new();
        if entry.read_to_end(&mut content).is_err() {
            return;
        }
        entries.push((entry.name().to_owned(), content));
    }
    if entries.is_empty() {
        return;
    }

    let mutations = 1 + rng.below(32);
    for _ in 0..mutations {
        let entry_index = rng.below(entries.len());
        let (name, content) = &mut entries[entry_index];
        match rng.below(7) {
            0 if !content.is_empty() => {
                // 随机字节翻转
                let pos = rng.below(content.len());
                content[pos] ^= (rng.next() as u8) | 1;
            }
            1 if !content.is_empty() => {
                // 截断
                let keep = rng.below(content.len());
                content.truncate(keep);
            }
            2 => {
                // 插入随机字节串
                let pos = rng.below(content.len() + 1);
                let insert: Vec<u8> = (0..1 + rng.below(64)).map(|_| rng.next() as u8).collect();
                content.splice(pos..pos, insert);
            }
            3 if content.len() > 1 => {
                // 删除片段
                let start = rng.below(content.len());
                let end = (start + 1 + rng.below(256)).min(content.len());
                content.drain(start..end);
            }
            4 if !content.is_empty() => {
                // 复制片段到另一位置（放大重复结构，压限额组合面）
                let start = rng.below(content.len());
                let end = (start + 1 + rng.below(1024)).min(content.len());
                let chunk = content[start..end].to_vec();
                let pos = rng.below(content.len() + 1);
                content.splice(pos..pos, chunk);
            }
            5 if !content.is_empty() => {
                // 数字串改写：把一处 ASCII 数字换成极端值，压尺寸/计数解析
                let digits: Vec<usize> = content
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.is_ascii_digit())
                    .map(|(i, _)| i)
                    .collect();
                if !digits.is_empty() {
                    let pos = digits[rng.below(digits.len())];
                    let replacement: &[u8] = match rng.below(4) {
                        0 => b"99999999999999999999",
                        1 => b"-1",
                        2 => b"1e999",
                        _ => b"0",
                    };
                    content.splice(pos..pos + 1, replacement.iter().copied());
                }
            }
            _ if !name.is_empty() => {
                // 部件名变异：关系解析与路径归一化
                let mut bytes = name.clone().into_bytes();
                let pos = rng.below(bytes.len());
                bytes[pos] = b'a' + (rng.next() % 26) as u8;
                *name = String::from_utf8_lossy(&bytes).into_owned();
            }
            _ => {}
        }
    }

    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, content) in &entries {
            if writer.start_file(name, options).is_err() || writer.write_all(content).is_err() {
                return;
            }
        }
        if writer.finish().is_err() {
            return;
        }
    }
    jz_office_fuzz::parse_package_bytes(&buffer.into_inner());
});
