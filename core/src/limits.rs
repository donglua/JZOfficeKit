//! 可配置解析限额（0.22 引入）。
//!
//! 0.22 之前，文件大小、解压总量、表格行列等安全上限是散落在各解析器中的硬编码
//! 常量，超限只能报一条静态字符串，调用方既无法按场景调整，也无法区分是哪一项
//! 超限。本模块把其中与资源耗尽直接相关的限额收敛为 [`ParseLimits`] 一处配置：
//! 默认值与此前硬编码常量逐项一致（不放宽既有安全边界），超限统一返回带
//! [`LimitKind`] 的类型化错误 [`LimitError`]，接入方可以按 kind 做提示与统计。
//!
//! 其余内部一致性上限（文本总字节、块数量、单元格总数、样式数等）不在本配置
//! 范围内，仍由各解析器自行守护。

use std::fmt;

/// 解析限额配置。所有字段均提供保守默认值（[`ParseLimits::default`]），
/// 与 0.21 及更早版本硬编码的安全边界一致；调大任何一项都会扩大单个文档
/// 可消耗的 CPU / 内存，接入方应只对可信来源文档放宽。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParseLimits {
    /// 输入文件（压缩包本体）字节上限。默认 128 MiB，沿用原 `Package` 硬编码值：
    /// 覆盖带高清图片的演示与报告类文档，同时挡住无意义的超大归档。
    pub max_input_bytes: u64,
    /// 解压后全部部件字节总量上限（含解析期累计读取预算）。默认 256 MiB，
    /// 沿用原硬编码值，是防 zip 炸弹的主边界：高压缩比归档解压后不得超过此值。
    pub max_expanded_bytes: u64,
    /// DOCX / PPTX 单个表格的行数上限。默认 500 行，沿用两处解析器原硬编码值。
    pub max_table_rows: u32,
    /// DOCX / PPTX 单个表格的列数上限。默认 32 列，沿用两处解析器原硬编码值。
    pub max_table_columns: u32,
    /// XLSX / CSV 单个工作表的行数上限。默认 10,000 行，沿用原硬编码值。
    pub max_sheet_rows: u32,
    /// XLSX / CSV 单个工作表的列数上限。默认 256 列，沿用原硬编码值。
    pub max_sheet_columns: u32,
    /// 全文档图片像素总量上限（按图片文件头声明的宽×高累计，同一部件只计一次）。
    /// 核心不解码图片，此限额是给平台层解码的防御纵深：挡住文件头声明
    /// 十亿级像素的异常图片。默认 200,000,000 像素（约 16 张 1200 万像素照片），
    /// 正常图文文档远低于此值。无法识别像素尺寸的格式（EMF / WMF / SVG 等）
    /// 按 0 像素计，不拦截。
    pub max_image_pixels: u64,
}

impl Default for ParseLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 128 * 1024 * 1024,
            max_expanded_bytes: 256 * 1024 * 1024,
            max_table_rows: 500,
            max_table_columns: 32,
            max_sheet_rows: 10_000,
            max_sheet_columns: 256,
            max_image_pixels: 200_000_000,
        }
    }
}

/// 超限类别，供接入方区分是哪一项限额被触发。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LimitKind {
    /// 输入文件字节数
    InputBytes,
    /// 解压后字节总量
    ExpandedBytes,
    /// DOCX / PPTX 表格行数
    TableRows,
    /// DOCX / PPTX 表格列数
    TableColumns,
    /// XLSX / CSV 工作表行数
    SheetRows,
    /// XLSX / CSV 工作表列数
    SheetColumns,
    /// 全文档图片像素总量
    ImagePixels,
}

impl LimitKind {
    fn label(self) -> &'static str {
        match self {
            Self::InputBytes => "Input size",
            Self::ExpandedBytes => "Expanded package size",
            Self::TableRows => "Table rows",
            Self::TableColumns => "Table columns",
            Self::SheetRows => "Sheet rows",
            Self::SheetColumns => "Sheet columns",
            Self::ImagePixels => "Total image pixels",
        }
    }
}

/// 类型化超限错误：携带类别、上限与实际值，接入方无需解析消息文本即可区分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitError {
    /// 被触发的限额类别
    pub kind: LimitKind,
    /// 配置的上限
    pub limit: u64,
    /// 实际观测值（字节数 / 行列数 / 像素数，语义随 `kind` 而定）
    pub actual: u64,
}

impl LimitError {
    pub(crate) fn new(kind: LimitKind, limit: u64, actual: u64) -> Self {
        Self {
            kind,
            limit,
            actual,
        }
    }
}

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} limit exceeded: {} > {}",
            self.kind.label(),
            self.actual,
            self.limit
        )
    }
}

impl std::error::Error for LimitError {}

/// 按图片文件头识别像素总数（宽 × 高）。只读文件头声明值，不解码像素数据；
/// 无法识别的格式返回 `None`（按 0 像素处理，见 [`ParseLimits::max_image_pixels`]）。
#[cfg_attr(
    not(any(feature = "docx", feature = "xlsx", feature = "pptx")),
    allow(dead_code)
)]
pub(crate) fn image_pixel_count(bytes: &[u8]) -> Option<u64> {
    fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
        let slice = bytes.get(offset..offset + 4)?;
        Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }
    fn le_u32(bytes: &[u8], offset: usize) -> Option<u32> {
        let slice = bytes.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }
    fn le_u16(bytes: &[u8], offset: usize) -> Option<u16> {
        let slice = bytes.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([slice[0], slice[1]]))
    }
    fn pixels(width: u32, height: u32) -> Option<u64> {
        if width == 0 || height == 0 {
            return None;
        }
        Some(u64::from(width) * u64::from(height))
    }

    // PNG：签名 8 字节 + IHDR 长度/类型后即宽、高（大端）
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return pixels(be_u32(bytes, 16)?, be_u32(bytes, 20)?);
    }
    // GIF：逻辑屏幕宽、高为小端 u16
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return pixels(u32::from(le_u16(bytes, 6)?), u32::from(le_u16(bytes, 8)?));
    }
    // BMP：DIB 头中宽、高为小端 i32（高可为负，表示自上而下）
    if bytes.starts_with(b"BM") {
        let width = le_u32(bytes, 18)? as i32;
        let height = le_u32(bytes, 22)? as i32;
        if width <= 0 || height == 0 {
            return None;
        }
        return Some(u64::from(width as u32) * u64::from(height.unsigned_abs()));
    }
    // ICO：首个条目的宽、高各 1 字节，0 表示 256
    if bytes.starts_with(&[0, 0, 1, 0]) && bytes.len() >= 8 {
        let width = match bytes[6] {
            0 => 256,
            value => u32::from(value),
        };
        let height = match bytes[7] {
            0 => 256,
            value => u32::from(value),
        };
        return pixels(width, height);
    }
    // WebP：按 VP8 / VP8L / VP8X 三种块头分别解析
    if bytes.len() >= 16 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        match &bytes[12..16] {
            b"VP8 " => {
                let width = u32::from(le_u16(bytes, 26)? & 0x3fff);
                let height = u32::from(le_u16(bytes, 28)? & 0x3fff);
                return pixels(width, height);
            }
            b"VP8L" => {
                let packed = le_u32(bytes, 21)?;
                let width = (packed & 0x3fff) + 1;
                let height = ((packed >> 14) & 0x3fff) + 1;
                return pixels(width, height);
            }
            b"VP8X" => {
                let width = le_u32(bytes, 24).map(|v| (v & 0x00ff_ffff) + 1)?;
                let height = le_u32(bytes, 27).map(|v| (v & 0x00ff_ffff) + 1)?;
                return pixels(width, height);
            }
            _ => return None,
        }
    }
    // JPEG：跳过各标记段，找到 SOF0/1/2（0xC0..=0xC2）读高、宽（大端 u16）
    if bytes.starts_with(&[0xff, 0xd8]) {
        let mut offset = 2_usize;
        while offset + 4 <= bytes.len() {
            if bytes[offset] != 0xff {
                return None;
            }
            let marker = bytes[offset + 1];
            if (0xc0..=0xc2).contains(&marker) {
                let height = bytes.get(offset + 5..offset + 7)?;
                let width = bytes.get(offset + 7..offset + 9)?;
                return pixels(
                    u32::from(u16::from_be_bytes([width[0], width[1]])),
                    u32::from(u16::from_be_bytes([height[0], height[1]])),
                );
            }
            // 无长度字段的独立标记（SOI/EOI/RST/TEM）直接跳过
            if marker == 0xd8 || marker == 0xd9 || (0xd0..=0xd7).contains(&marker) || marker == 0x01
            {
                offset += 2;
                continue;
            }
            let segment_len = bytes.get(offset + 2..offset + 4)?;
            let segment_len = usize::from(u16::from_be_bytes([segment_len[0], segment_len[1]]));
            if segment_len < 2 {
                return None;
            }
            offset += 2 + segment_len;
        }
        return None;
    }
    // TIFF：解析字节序与首个 IFD，取 256（宽）/ 257（高）标签
    let little_endian = if bytes.starts_with(b"II*\0") {
        true
    } else if bytes.starts_with(b"MM\0*") {
        false
    } else {
        return None;
    };
    let read_u16 = |offset: usize| -> Option<u16> {
        let slice = bytes.get(offset..offset + 2)?;
        Some(if little_endian {
            u16::from_le_bytes([slice[0], slice[1]])
        } else {
            u16::from_be_bytes([slice[0], slice[1]])
        })
    };
    let read_u32 = |offset: usize| -> Option<u32> {
        let slice = bytes.get(offset..offset + 4)?;
        Some(if little_endian {
            u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]])
        } else {
            u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]])
        })
    };
    let ifd_offset = usize::try_from(read_u32(4)?).ok()?;
    let entry_count = usize::from(read_u16(ifd_offset)?);
    let mut width = None;
    let mut height = None;
    for index in 0..entry_count {
        let entry = ifd_offset + 2 + index * 12;
        let tag = read_u16(entry)?;
        if tag != 256 && tag != 257 {
            continue;
        }
        let field_type = read_u16(entry + 2)?;
        // SHORT(3) 时值在字段低 2 字节，LONG(4) 时值占满 4 字节
        let value = match field_type {
            3 => u32::from(read_u16(entry + 8)?),
            4 => read_u32(entry + 8)?,
            _ => continue,
        };
        if tag == 256 {
            width = Some(value);
        } else {
            height = Some(value);
        }
    }
    pixels(width?, height?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_limits_match_legacy_hardcoded_bounds() {
        let limits = ParseLimits::default();
        assert_eq!(limits.max_input_bytes, 128 * 1024 * 1024);
        assert_eq!(limits.max_expanded_bytes, 256 * 1024 * 1024);
        assert_eq!(limits.max_table_rows, 500);
        assert_eq!(limits.max_table_columns, 32);
        assert_eq!(limits.max_sheet_rows, 10_000);
        assert_eq!(limits.max_sheet_columns, 256);
        assert_eq!(limits.max_image_pixels, 200_000_000);
    }

    #[test]
    fn limit_error_display_names_kind_limit_and_actual() {
        let error = LimitError::new(LimitKind::TableRows, 500, 501);
        assert_eq!(error.to_string(), "Table rows limit exceeded: 501 > 500");
    }

    #[test]
    fn png_dimensions_come_from_ihdr() {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13_u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&4000_u32.to_be_bytes());
        bytes.extend_from_slice(&3000_u32.to_be_bytes());
        assert_eq!(image_pixel_count(&bytes), Some(12_000_000));
    }

    #[test]
    fn gif_and_bmp_dimensions_are_recognized() {
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&800_u16.to_le_bytes());
        gif.extend_from_slice(&600_u16.to_le_bytes());
        assert_eq!(image_pixel_count(&gif), Some(480_000));

        let mut bmp = vec![0_u8; 26];
        bmp[0] = b'B';
        bmp[1] = b'M';
        bmp[18..22].copy_from_slice(&1024_u32.to_le_bytes());
        bmp[22..26].copy_from_slice(&768_u32.to_le_bytes());
        assert_eq!(image_pixel_count(&bmp), Some(786_432));
    }

    #[test]
    fn jpeg_dimensions_come_from_sof_segment() {
        let mut bytes = vec![0xff, 0xd8];
        // APP0 段：长度 4（含长度字段自身 2 字节）
        bytes.extend_from_slice(&[0xff, 0xe0, 0x00, 0x04, 0xaa, 0xbb]);
        // SOF0：长度 17，精度 8，高 1080，宽 1920
        bytes.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08]);
        bytes.extend_from_slice(&1080_u16.to_be_bytes());
        bytes.extend_from_slice(&1920_u16.to_be_bytes());
        assert_eq!(image_pixel_count(&bytes), Some(2_073_600));
    }

    #[test]
    fn webp_lossless_dimensions_are_recognized() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&[0; 4]);
        bytes.extend_from_slice(b"WEBP");
        bytes.extend_from_slice(b"VP8L");
        bytes.extend_from_slice(&[0; 4]);
        bytes.push(0x2f);
        // 宽 300-1 与 高 200-1 打包在 28 位里
        let packed = (299_u32) | ((199_u32) << 14);
        bytes.extend_from_slice(&packed.to_le_bytes());
        assert_eq!(image_pixel_count(&bytes), Some(60_000));
    }

    #[test]
    fn tiff_dimensions_come_from_ifd_tags() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"II*\0");
        bytes.extend_from_slice(&8_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        // 标签 256，类型 LONG，计数 1，值 4000
        bytes.extend_from_slice(&256_u16.to_le_bytes());
        bytes.extend_from_slice(&4_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&4000_u32.to_le_bytes());
        // 标签 257，类型 LONG，计数 1，值 3000
        bytes.extend_from_slice(&257_u16.to_le_bytes());
        bytes.extend_from_slice(&4_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&3000_u32.to_le_bytes());
        assert_eq!(image_pixel_count(&bytes), Some(12_000_000));
    }

    #[test]
    fn unknown_or_truncated_headers_yield_none() {
        assert_eq!(image_pixel_count(b"not an image at all"), None);
        assert_eq!(image_pixel_count(b"\x89PNG"), None);
        assert_eq!(image_pixel_count(&[0xff, 0xd8, 0xff, 0xd9]), None);
        assert_eq!(image_pixel_count(&[]), None);
    }
}
