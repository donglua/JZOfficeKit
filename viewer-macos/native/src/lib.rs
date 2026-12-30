use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

/// C-ABI 字符串返回结果：成功时 `data` 非空、`error` 为空；失败时 `data` 为空、`error` 非空
#[repr(C)]
pub struct JZStringResult {
    pub data: *mut c_char,
    pub error: *mut c_char,
}

/// C-ABI 字节数组返回结果：成功时 `data` 非空（或空切片）、`error` 为空；失败时 `error` 非空
#[repr(C)]
pub struct JZBytesResult {
    pub data: *mut u8,
    pub len: usize,
    pub error: *mut c_char,
}

fn into_c_string_ptr(text: String) -> *mut c_char {
    let sanitized = if text.as_bytes().contains(&0) {
        text.replace('\0', " ")
    } else {
        text
    };
    match CString::new(sanitized) {
        Ok(cstr) => cstr.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// `ptr` 必须为有效的以 `\0` 结尾的 UTF-8 C 字符串指针，或为空指针。
unsafe fn c_str_to_string(ptr: *const c_char) -> Result<String, String> {
    if ptr.is_null() {
        return Err("Null string pointer".to_owned());
    }
    // SAFETY: 调用方保证 ptr 指向有效的以 '\0' 结尾的 C 字符串内存。
    let cstr = unsafe { CStr::from_ptr(ptr) };
    cstr.to_str()
        .map(str::to_owned)
        .map_err(|e| format!("Invalid UTF-8 string: {e}"))
}

/// 解析指定路径的 Office 文档（DOCX / PPTX / XLSX），返回 `schemaVersion: 9` 的 JSON 字符串。
///
/// # Safety
/// `path_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针；返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_parse_path(path_utf8: *const c_char) -> JZStringResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<String, String> {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(path_utf8)? };
        jz_office_core::parse_path_to_json(Path::new(&path_str)).map_err(|e| e.to_string())
    }));

    match outcome {
        Ok(Ok(json)) => JZStringResult {
            data: into_c_string_ptr(json),
            error: std::ptr::null_mut(),
        },
        Ok(Err(err)) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr(err),
        },
        Err(_) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr("Document parser panicked".to_owned()),
        },
    }
}

/// 首屏解析指定路径的 Office 文档：PPTX 只渲染首张幻灯片，XLSX 只解析首个工作表，
/// DOCX 只解析首屏正文块，用于封面缩略图。
///
/// # Safety
/// `path_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针；返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_parse_first_viewport(
    path_utf8: *const c_char,
) -> JZStringResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<String, String> {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(path_utf8)? };
        jz_office_core::parse_path_scoped_to_json(
            Path::new(&path_str),
            jz_office_core::Scope::FirstViewport,
        )
        .map_err(|e| e.to_string())
    }));

    match outcome {
        Ok(Ok(json)) => JZStringResult {
            data: into_c_string_ptr(json),
            error: std::ptr::null_mut(),
        },
        Ok(Err(err)) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr(err),
        },
        Err(_) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr("Document parser panicked".to_owned()),
        },
    }
}

/// 轻量元数据速读：只读取判定格式与页数所需的部件，返回与完整解析同形的 JSON 模型。
///
/// # Safety
/// `path_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针；返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_metadata_path(path_utf8: *const c_char) -> JZStringResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<String, String> {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(path_utf8)? };
        jz_office_core::metadata_path_to_json(Path::new(&path_str)).map_err(|e| e.to_string())
    }));

    match outcome {
        Ok(Ok(json)) => JZStringResult {
            data: into_c_string_ptr(json),
            error: std::ptr::null_mut(),
        },
        Ok(Err(err)) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr(err),
        },
        Err(_) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr("Document metadata reader panicked".to_owned()),
        },
    }
}

/// 显式预热指定路径的全文检索索引。默认解析不会调用；仅应由确认即将搜索的调用方使用。
///
/// # Safety
/// `path_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针；返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_prewarm_search_index(
    path_utf8: *const c_char,
) -> JZStringResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<String, String> {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(path_utf8)? };
        #[cfg(feature = "search")]
        {
            jz_office_core::prewarm_search_index(Path::new(&path_str))
                .map(|()| "true".to_owned())
                .map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "search"))]
        {
            let _ = path_str;
            Err("Document search is disabled in this build".to_owned())
        }
    }));

    match outcome {
        Ok(Ok(json)) => JZStringResult {
            data: into_c_string_ptr(json),
            error: std::ptr::null_mut(),
        },
        Ok(Err(err)) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr(err),
        },
        Err(_) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr("Document search index prewarm panicked".to_owned()),
        },
    }
}

/// 在指定路径的 Office 文档中执行全文检索（忽略大小写），返回 `SearchMatch` 数组的 JSON 字符串。
///
/// # Safety
/// `path_utf8` 与 `query_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_search_path(
    path_utf8: *const c_char,
    query_utf8: *const c_char,
) -> JZStringResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<String, String> {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(path_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let query_str = unsafe { c_str_to_string(query_utf8)? };
        #[cfg(feature = "search")]
        {
            jz_office_core::search_path_to_json(Path::new(&path_str), &query_str)
                .map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "search"))]
        {
            let _ = (&path_str, &query_str);
            Err("Document search is disabled in this build".to_owned())
        }
    }));

    match outcome {
        Ok(Ok(json)) => JZStringResult {
            data: into_c_string_ptr(json),
            error: std::ptr::null_mut(),
        },
        Ok(Err(err)) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr(err),
        },
        Err(_) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr("Document search panicked".to_owned()),
        },
    }
}

/// 批注 C 函数共用的结果包装：`catch_unwind` 兜底 + `JZStringResult` 二选一返回，
/// 与既有解析/搜索函数的返回约定一致。
fn annotation_string_result(
    panic_message: &str,
    f: impl FnOnce() -> Result<String, String>,
) -> JZStringResult {
    let outcome = catch_unwind(AssertUnwindSafe(f));
    match outcome {
        Ok(Ok(json)) => JZStringResult {
            data: into_c_string_ptr(json),
            error: std::ptr::null_mut(),
        },
        Ok(Err(err)) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr(err),
        },
        Err(_) => JZStringResult {
            data: std::ptr::null_mut(),
            error: into_c_string_ptr(panic_message.to_owned()),
        },
    }
}

#[cfg(not(feature = "annotations"))]
fn annotations_disabled<T>() -> Result<T, String> {
    Err("Annotations are disabled in this build".to_owned())
}

/// 从指定文档包中按需读取内嵌部件（如图片媒体资源），受 16 MiB 单部件与 256 MiB 累计解压预算保护。
///
/// # Safety
/// `path_utf8` 与 `part_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 必须通过 `jz_office_free_bytes(data, len)` 释放，`error` 必须通过 `jz_office_free_string(error)` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_read_part(
    path_utf8: *const c_char,
    part_utf8: *const c_char,
) -> JZBytesResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<Vec<u8>, String> {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(path_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let part_str = unsafe { c_str_to_string(part_utf8)? };
        jz_office_core::read_part(Path::new(&path_str), &part_str).map_err(|e| e.to_string())
    }));

    match outcome {
        Ok(Ok(bytes)) => {
            let boxed: Box<[u8]> = bytes.into_boxed_slice();
            let len = boxed.len();
            let raw_slice = Box::into_raw(boxed);
            JZBytesResult {
                data: raw_slice.cast::<u8>(),
                len,
                error: std::ptr::null_mut(),
            }
        }
        Ok(Err(err)) => JZBytesResult {
            data: std::ptr::null_mut(),
            len: 0,
            error: into_c_string_ptr(err),
        },
        Err(_) => JZBytesResult {
            data: std::ptr::null_mut(),
            len: 0,
            error: into_c_string_ptr("Failed to read document part".to_owned()),
        },
    }
}

/// 从底层文档包缓存中淘汰指定路径的 ZIP 句柄与索引。
///
/// # Safety
/// `path_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针。
#[no_mangle]
pub unsafe extern "C" fn jz_office_evict_cache(path_utf8: *const c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        if let Ok(path_str) = unsafe { c_str_to_string(path_utf8) } {
            jz_office_core::evict_package_cache(Path::new(&path_str));
        }
    }));
}

/// 清空底层所有已缓存的文档包句柄。
#[no_mangle]
pub extern "C" fn jz_office_clear_cache() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        jz_office_core::clear_package_cache();
    }));
}

/// 释放由 `jz_office_parse_path` 或 `jz_office_read_part` 分配的 C 字符串。
///
/// # Safety
/// `ptr` 必须是由本库通过 `CString::into_raw` 分配的指针，或为空指针。
#[no_mangle]
pub unsafe extern "C" fn jz_office_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        // SAFETY: ptr 由本库 CString::into_raw 创建且仅在此处释放一次。
        let _ = unsafe { CString::from_raw(ptr) };
    }
}

/// 释放由 `jz_office_read_part` 分配的字节缓冲区。
///
/// # Safety
/// `ptr` 与 `len` 必须是由本库 `Box<[u8]>` 导出的原始指针与长度，或 `ptr` 为空指针。
#[no_mangle]
pub unsafe extern "C" fn jz_office_free_bytes(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        // SAFETY: ptr 与 len 由本库 Box::<[u8]>::into_raw 创建且仅在此处释放一次。
        let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
        // SAFETY: slice_ptr 对应完整的 Box<[u8]> 内存块。
        let _ = unsafe { Box::from_raw(slice_ptr) };
    }
}

#[cfg(feature = "annotations")]
fn parse_sidecar(sidecar_json: &str) -> Result<jz_office_core::AnnotationSidecar, String> {
    jz_office_core::AnnotationSidecar::from_json(sidecar_json).map_err(|e| e.to_string())
}

#[cfg(feature = "annotations")]
fn sidecar_to_json(sidecar: &jz_office_core::AnnotationSidecar) -> Result<String, String> {
    sidecar.to_json().map_err(|e| e.to_string())
}

#[cfg(feature = "annotations")]
fn capture_anchor_json(
    doc_path: &str,
    locator_json: &str,
    start_char: u32,
    end_char: u32,
    format: &str,
) -> Result<String, String> {
    use jz_office_core::{Anchor, DocxAnchor, PptxAnchor, StructuredLocator, XlsxAnchor};
    let locator: StructuredLocator =
        serde_json::from_str(locator_json).map_err(|e| e.to_string())?;
    let document = jz_office_core::parse_path(Path::new(doc_path)).map_err(|e| e.to_string())?;
    let anchor = match format {
        "docx" => Anchor::Docx(
            DocxAnchor::capture(&document, &locator, start_char, end_char)
                .map_err(|e| e.to_string())?,
        ),
        "xlsx" => Anchor::Xlsx(
            XlsxAnchor::capture(&document, &locator, start_char, end_char)
                .map_err(|e| e.to_string())?,
        ),
        _ => Anchor::Pptx(
            PptxAnchor::capture(&document, &locator, start_char, end_char)
                .map_err(|e| e.to_string())?,
        ),
    };
    serde_json::to_string(&anchor).map_err(|e| e.to_string())
}

/// 读取批注 sidecar 文件并返回其 JSON；文件不存在时返回一份空 sidecar 的
/// JSON（首次打开尚无批注的文档是常态，不报错）。既有文件内容损坏或
/// 版本过高时按 core 校验结果返回错误。
///
/// # Safety
/// `sidecar_path_utf8` 必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_sidecar_load(
    sidecar_path_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation sidecar load panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(sidecar_path_utf8)? };
        #[cfg(feature = "annotations")]
        {
            use std::io::ErrorKind;
            match jz_office_core::AnnotationSidecar::load_path(Path::new(&path_str)) {
                Ok(sidecar) => sidecar_to_json(&sidecar),
                Err(jz_office_core::Error::Io(err)) if err.kind() == ErrorKind::NotFound => {
                    sidecar_to_json(&jz_office_core::AnnotationSidecar::new(None))
                }
                Err(err) => Err(err.to_string()),
            }
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = path_str;
            annotations_disabled()
        }
    })
}

/// 校验 sidecar JSON 后原子写回指定路径，成功返回 `"true"`。
///
/// # Safety
/// 两个参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_sidecar_save(
    sidecar_path_utf8: *const c_char,
    sidecar_json_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation sidecar save panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(sidecar_path_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let json_str = unsafe { c_str_to_string(sidecar_json_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let sidecar = parse_sidecar(&json_str)?;
            sidecar
                .save_path(Path::new(&path_str))
                .map_err(|e| e.to_string())?;
            Ok("true".to_owned())
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (path_str, json_str);
            annotations_disabled()
        }
    })
}

/// 在 DOCX 文档上按结构化定位捕获批注锚点，返回锚点 JSON。
///
/// # Safety
/// 两个字符串参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_capture_docx(
    doc_path_utf8: *const c_char,
    locator_json_utf8: *const c_char,
    start_char: u32,
    end_char: u32,
) -> JZStringResult {
    annotation_string_result("Annotation DOCX capture panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(doc_path_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let locator_str = unsafe { c_str_to_string(locator_json_utf8)? };
        #[cfg(feature = "annotations")]
        {
            capture_anchor_json(&path_str, &locator_str, start_char, end_char, "docx")
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (path_str, locator_str, start_char, end_char);
            annotations_disabled()
        }
    })
}

/// 在 XLSX 文档上按结构化定位捕获批注锚点，返回锚点 JSON。
///
/// # Safety
/// 两个字符串参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_capture_xlsx(
    doc_path_utf8: *const c_char,
    locator_json_utf8: *const c_char,
    start_char: u32,
    end_char: u32,
) -> JZStringResult {
    annotation_string_result("Annotation XLSX capture panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(doc_path_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let locator_str = unsafe { c_str_to_string(locator_json_utf8)? };
        #[cfg(feature = "annotations")]
        {
            capture_anchor_json(&path_str, &locator_str, start_char, end_char, "xlsx")
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (path_str, locator_str, start_char, end_char);
            annotations_disabled()
        }
    })
}

/// 在 PPTX 文档上按结构化定位捕获批注锚点，返回锚点 JSON。
///
/// # Safety
/// 两个字符串参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_capture_pptx(
    doc_path_utf8: *const c_char,
    locator_json_utf8: *const c_char,
    start_char: u32,
    end_char: u32,
) -> JZStringResult {
    annotation_string_result("Annotation PPTX capture panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(doc_path_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let locator_str = unsafe { c_str_to_string(locator_json_utf8)? };
        #[cfg(feature = "annotations")]
        {
            capture_anchor_json(&path_str, &locator_str, start_char, end_char, "pptx")
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (path_str, locator_str, start_char, end_char);
            annotations_disabled()
        }
    })
}

/// 构造并校验 PDF 几何锚点，返回锚点 JSON。矩形数组以 JSON 传入
/// （`[[x, y, width, height], ...]`，PDF 规范用户空间：未旋转、左下
/// 原点、单位 pt，多行选区逐行一项），`quote_utf8` 为选区原文片段
/// （core 内截断，只作校验指纹）；矩形至少一项、每项数值有限且宽高
/// 为正，否则返回错误。本函数不解析任何文档。
///
/// # Safety
/// 两个字符串参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_pdf_anchor(
    page_index: u32,
    rects_json_utf8: *const c_char,
    quote_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation PDF anchor panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let rects_str = unsafe { c_str_to_string(rects_json_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let quote_str = unsafe { c_str_to_string(quote_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let rects: Vec<[f32; 4]> =
                serde_json::from_str(&rects_str).map_err(|e| e.to_string())?;
            let anchor = jz_office_core::PdfAnchor::new(page_index, rects, &quote_str)
                .map_err(|e| e.to_string())?;
            serde_json::to_string(&jz_office_core::Anchor::Pdf(anchor)).map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (page_index, rects_str, quote_str);
            annotations_disabled()
        }
    })
}

/// 向 sidecar 插入一条批注（id 唯一与锚点校验在 core 内完成），
/// 返回变更后的完整 sidecar JSON。
///
/// # Safety
/// 两个参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_insert(
    sidecar_json_utf8: *const c_char,
    annotation_json_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation insert panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let sidecar_str = unsafe { c_str_to_string(sidecar_json_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let annotation_str = unsafe { c_str_to_string(annotation_json_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let mut sidecar = parse_sidecar(&sidecar_str)?;
            let annotation: jz_office_core::Annotation =
                serde_json::from_str(&annotation_str).map_err(|e| e.to_string())?;
            sidecar.insert(annotation).map_err(|e| e.to_string())?;
            sidecar_to_json(&sidecar)
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (sidecar_str, annotation_str);
            annotations_disabled()
        }
    })
}

/// 修改指定批注的正文并同步修改时间，返回变更后的完整 sidecar JSON。
/// 批注不存在或已软删时返回错误。
///
/// # Safety
/// 四个参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_update_body(
    sidecar_json_utf8: *const c_char,
    id_utf8: *const c_char,
    body_utf8: *const c_char,
    modified_at_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation update_body panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let sidecar_str = unsafe { c_str_to_string(sidecar_json_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let id_str = unsafe { c_str_to_string(id_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let body_str = unsafe { c_str_to_string(body_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let modified_str = unsafe { c_str_to_string(modified_at_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let mut sidecar = parse_sidecar(&sidecar_str)?;
            sidecar
                .update_body(&id_str, &body_str, &modified_str)
                .map_err(|e| e.to_string())?;
            sidecar_to_json(&sidecar)
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (sidecar_str, id_str, body_str, modified_str);
            annotations_disabled()
        }
    })
}

/// 给指定批注追加一条回复，返回变更后的完整 sidecar JSON。
///
/// # Safety
/// 三个参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_reply(
    sidecar_json_utf8: *const c_char,
    id_utf8: *const c_char,
    reply_json_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation reply panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let sidecar_str = unsafe { c_str_to_string(sidecar_json_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let id_str = unsafe { c_str_to_string(id_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let reply_str = unsafe { c_str_to_string(reply_json_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let mut sidecar = parse_sidecar(&sidecar_str)?;
            let reply: jz_office_core::Reply =
                serde_json::from_str(&reply_str).map_err(|e| e.to_string())?;
            sidecar
                .reply_to(&id_str, reply)
                .map_err(|e| e.to_string())?;
            sidecar_to_json(&sidecar)
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (sidecar_str, id_str, reply_str);
            annotations_disabled()
        }
    })
}

/// 设置批注状态：`status_utf8` 为 `"resolved"` 时置为已解决，为 `"open"`
/// 时重新打开，其它值返回错误。返回变更后的完整 sidecar JSON。
///
/// # Safety
/// 四个参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_set_status(
    sidecar_json_utf8: *const c_char,
    id_utf8: *const c_char,
    status_utf8: *const c_char,
    modified_at_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation set_status panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let sidecar_str = unsafe { c_str_to_string(sidecar_json_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let id_str = unsafe { c_str_to_string(id_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let status_str = unsafe { c_str_to_string(status_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let modified_str = unsafe { c_str_to_string(modified_at_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let mut sidecar = parse_sidecar(&sidecar_str)?;
            match status_str.as_str() {
                "resolved" => sidecar.resolve(&id_str, &modified_str),
                "open" => sidecar.reopen(&id_str, &modified_str),
                other => {
                    return Err(format!("unknown annotation status: {other}"));
                }
            }
            .map_err(|e| e.to_string())?;
            sidecar_to_json(&sidecar)
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (sidecar_str, id_str, status_str, modified_str);
            annotations_disabled()
        }
    })
}

/// 软删指定批注，返回变更后的完整 sidecar JSON。重复软删为无操作。
///
/// # Safety
/// 三个参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotation_soft_delete(
    sidecar_json_utf8: *const c_char,
    id_utf8: *const c_char,
    modified_at_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotation soft_delete panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let sidecar_str = unsafe { c_str_to_string(sidecar_json_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let id_str = unsafe { c_str_to_string(id_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let modified_str = unsafe { c_str_to_string(modified_at_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let mut sidecar = parse_sidecar(&sidecar_str)?;
            sidecar
                .soft_delete(&id_str, &modified_str)
                .map_err(|e| e.to_string())?;
            sidecar_to_json(&sidecar)
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (sidecar_str, id_str, modified_str);
            annotations_disabled()
        }
    })
}

/// 对 sidecar 内全部批注做批量重定位：文档只解析一次，逐条返回
/// `[{"id": ..., "status": "located" | "orphaned", "anchor": ...}]`，
/// 孤立条目不带 `anchor` 字段；PDF 几何锚点跳过重定位、恒为 located。
///
/// # Safety
/// 两个参数必须为有效的以 `\0` 结尾的 C 字符串指针；
/// 返回值中的 `data` 或 `error` 必须通过 `jz_office_free_string` 释放。
#[no_mangle]
pub unsafe extern "C" fn jz_office_annotations_relocate(
    doc_path_utf8: *const c_char,
    sidecar_json_utf8: *const c_char,
) -> JZStringResult {
    annotation_string_result("Annotations relocate panicked", || {
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let path_str = unsafe { c_str_to_string(doc_path_utf8)? };
        // SAFETY: 委托 c_str_to_string 检查空指针并按 C 字符串解析。
        let sidecar_str = unsafe { c_str_to_string(sidecar_json_utf8)? };
        #[cfg(feature = "annotations")]
        {
            let document =
                jz_office_core::parse_path(Path::new(&path_str)).map_err(|e| e.to_string())?;
            let sidecar = parse_sidecar(&sidecar_str)?;
            let results = jz_office_core::relocate_sidecar_annotations(&sidecar, &document);
            serde_json::to_string(&results).map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "annotations"))]
        {
            let _ = (path_str, sidecar_str);
            annotations_disabled()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// 取走 `JZStringResult`：成功返回 data 文本，失败返回 error 文本，两者都按约定释放。
    fn take_string_result(res: JZStringResult) -> Result<String, String> {
        if !res.error.is_null() {
            // SAFETY: error 由本库 CString::into_raw 分配，按 C 字符串读取。
            let text = unsafe { CStr::from_ptr(res.error) }
                .to_str()
                .map_or_else(|_| "invalid error text".to_owned(), str::to_owned);
            // SAFETY: 释放本库分配的 error 字符串。
            unsafe { jz_office_free_string(res.error) };
            return Err(text);
        }
        if res.data.is_null() {
            return Err("missing data in JZStringResult".to_owned());
        }
        // SAFETY: data 由本库 CString::into_raw 分配，按 C 字符串读取。
        let text = unsafe { CStr::from_ptr(res.data) }
            .to_str()
            .map_or_else(|_| "invalid data text".to_owned(), str::to_owned);
        // SAFETY: 释放本库分配的 data 字符串。
        unsafe { jz_office_free_string(res.data) };
        Ok(text)
    }

    fn expect_error(res: JZStringResult) -> Result<String, Box<dyn std::error::Error>> {
        match take_string_result(res) {
            Ok(text) => Err(format!("expected error, got success: {text}").into()),
            Err(text) => Ok(text),
        }
    }

    fn c_string(text: &str) -> Result<CString, Box<dyn std::error::Error>> {
        Ok(CString::new(text)?)
    }

    #[test]
    fn null_path_returns_clean_error_without_panic() {
        // SAFETY: 测试空指针防护逻辑。
        let res = unsafe { jz_office_parse_path(std::ptr::null()) };
        assert!(res.data.is_null());
        assert!(!res.error.is_null());
        // SAFETY: 释放返回的错误字符串。
        unsafe { jz_office_free_string(res.error) };
    }

    #[test]
    fn missing_file_returns_error_and_frees_cleanly() {
        let path = CString::new("/nonexistent/jz-office-missing.docx").unwrap_or_default();
        // SAFETY: path 为合法 CString，结果通过 jz_office_free_string 释放。
        let res = unsafe { jz_office_parse_path(path.as_ptr()) };
        assert!(res.data.is_null());
        assert!(!res.error.is_null());
        // SAFETY: 释放错误字符串。
        unsafe { jz_office_free_string(res.error) };
    }

    #[test]
    fn search_null_or_missing_file_returns_error_without_panic() {
        // SAFETY: 测试空指针防护逻辑。
        let res = unsafe { jz_office_search_path(std::ptr::null(), std::ptr::null()) };
        assert!(res.data.is_null());
        assert!(!res.error.is_null());
        // SAFETY: 释放返回的错误字符串。
        unsafe { jz_office_free_string(res.error) };

        let path = CString::new("/nonexistent/jz-office-missing.docx").unwrap_or_default();
        let query = CString::new("test").unwrap_or_default();
        // SAFETY: path 与 query 为合法 CString，结果通过 jz_office_free_string 释放。
        let res = unsafe { jz_office_search_path(path.as_ptr(), query.as_ptr()) };
        assert!(res.data.is_null());
        assert!(!res.error.is_null());
        // SAFETY: 释放返回的错误字符串。
        unsafe { jz_office_free_string(res.error) };
    }
    #[test]
    fn annotation_null_pointers_return_error_without_panic() -> TestResult {
        // SAFETY: 测试空指针防护逻辑。
        let err = expect_error(unsafe { jz_office_annotation_sidecar_load(std::ptr::null()) })?;
        assert!(
            err.contains("Null string pointer"),
            "unexpected error: {err}"
        );
        // SAFETY: 测试空指针防护逻辑。
        let err = expect_error(unsafe {
            jz_office_annotation_insert(std::ptr::null(), std::ptr::null())
        })?;
        assert!(
            err.contains("Null string pointer"),
            "unexpected error: {err}"
        );
        // SAFETY: 测试空指针防护逻辑。
        let err = expect_error(unsafe {
            jz_office_annotations_relocate(std::ptr::null(), std::ptr::null())
        })?;
        assert!(
            err.contains("Null string pointer"),
            "unexpected error: {err}"
        );
        Ok(())
    }

    #[cfg(feature = "annotations")]
    #[test]
    fn annotation_load_missing_file_returns_empty_sidecar() -> TestResult {
        let path = c_string("/nonexistent/jz-office-missing.annotations.json")?;
        // SAFETY: path 为合法 CString，结果通过 take_string_result 释放。
        let json = take_string_result(unsafe { jz_office_annotation_sidecar_load(path.as_ptr()) })
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(json.contains("\"schema_version\": 1"), "json: {json}");
        assert!(json.contains("\"annotations\": []"), "json: {json}");
        Ok(())
    }

    #[cfg(feature = "annotations")]
    #[test]
    fn annotation_bad_json_returns_error_without_panic() -> TestResult {
        let bad = c_string("not json")?;
        let empty = c_string(r#"{"schema_version":1,"annotations":[]}"#)?;
        // SAFETY: 两个参数均为合法 CString，结果通过 expect_error 释放。
        expect_error(unsafe { jz_office_annotation_insert(bad.as_ptr(), empty.as_ptr()) })?;
        // SAFETY: 两个参数均为合法 CString，结果通过 expect_error 释放。
        expect_error(unsafe { jz_office_annotation_insert(empty.as_ptr(), bad.as_ptr()) })?;
        Ok(())
    }

    #[cfg(feature = "annotations")]
    #[test]
    fn annotation_mutation_chain_and_save_load_round_trip() -> TestResult {
        let empty = c_string(r#"{"schema_version":1,"annotations":[]}"#)?;
        let annotation = c_string(
            r#"{"id":"ann-1","author":"reviewer","created_at":"2026-12-30T10:00:00+08:00","modified_at":"2026-12-30T10:00:00+08:00","kind":"comment","body":"初始正文","status":"open","deleted":false,"replies":[]}"#,
        )?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let inserted = take_string_result(unsafe {
            jz_office_annotation_insert(empty.as_ptr(), annotation.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(inserted.contains("\"id\": \"ann-1\""), "json: {inserted}");
        assert!(inserted.contains("初始正文"), "json: {inserted}");

        // 重复 id 被 core 校验拦下。
        let inserted_c = c_string(&inserted)?;
        // SAFETY: 参数均为合法 CString，结果通过 expect_error 释放。
        expect_error(unsafe {
            jz_office_annotation_insert(inserted_c.as_ptr(), annotation.as_ptr())
        })?;

        let id = c_string("ann-1")?;
        let body = c_string("更新后的正文")?;
        let modified = c_string("2026-12-30T11:00:00+08:00")?;
        let sidecar_c = c_string(&inserted)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let updated = take_string_result(unsafe {
            jz_office_annotation_update_body(
                sidecar_c.as_ptr(),
                id.as_ptr(),
                body.as_ptr(),
                modified.as_ptr(),
            )
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(updated.contains("更新后的正文"), "json: {updated}");
        assert!(
            updated.contains("\"modified_at\": \"2026-12-30T11:00:00+08:00\""),
            "json: {updated}"
        );

        let reply = c_string(
            r#"{"id":"r1","author":"author","created_at":"2026-12-30T11:05:00+08:00","modified_at":"2026-12-30T11:05:00+08:00","body":"回复内容","deleted":false}"#,
        )?;
        let sidecar_c = c_string(&updated)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let replied = take_string_result(unsafe {
            jz_office_annotation_reply(sidecar_c.as_ptr(), id.as_ptr(), reply.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(replied.contains("回复内容"), "json: {replied}");

        let resolved = c_string("resolved")?;
        let sidecar_c = c_string(&replied)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let resolved_json = take_string_result(unsafe {
            jz_office_annotation_set_status(
                sidecar_c.as_ptr(),
                id.as_ptr(),
                resolved.as_ptr(),
                modified.as_ptr(),
            )
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(
            resolved_json.contains("\"status\": \"resolved\""),
            "json: {resolved_json}"
        );

        // 未知状态值报错，不静默映射。
        let closed = c_string("closed")?;
        let sidecar_c = c_string(&resolved_json)?;
        // SAFETY: 参数均为合法 CString，结果通过 expect_error 释放。
        let err = expect_error(unsafe {
            jz_office_annotation_set_status(
                sidecar_c.as_ptr(),
                id.as_ptr(),
                closed.as_ptr(),
                modified.as_ptr(),
            )
        })?;
        assert!(err.contains("unknown annotation status"), "error: {err}");

        let sidecar_c = c_string(&resolved_json)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let deleted_json = take_string_result(unsafe {
            jz_office_annotation_soft_delete(sidecar_c.as_ptr(), id.as_ptr(), modified.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(
            deleted_json.contains("\"deleted\": true"),
            "json: {deleted_json}"
        );

        // save -> load 往返：落盘后读回与变更后的 sidecar JSON 一致。
        let dir = std::env::temp_dir().join(format!(
            "jz-office-macos-annotations-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("round-trip.annotations.json");
        let path_c = c_string(&path.to_string_lossy())?;
        let sidecar_c = c_string(&deleted_json)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let saved = take_string_result(unsafe {
            jz_office_annotation_sidecar_save(path_c.as_ptr(), sidecar_c.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert_eq!(saved, "true");
        // SAFETY: path 为合法 CString，结果通过 take_string_result 释放。
        let loaded =
            take_string_result(unsafe { jz_office_annotation_sidecar_load(path_c.as_ptr()) })
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert_eq!(loaded, deleted_json);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[cfg(feature = "annotations")]
    #[test]
    fn annotation_pdf_anchor_validates_geometry() -> TestResult {
        let rects = c_string("[[10.0,20.0,100.0,50.0],[10.0,80.0,60.0,50.0]]")?;
        let quote = c_string("选区原文")?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let json = take_string_result(unsafe {
            jz_office_annotation_pdf_anchor(2, rects.as_ptr(), quote.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(json.contains("\"format\":\"pdf\""), "json: {json}");
        assert!(json.contains("\"page_index\":2"), "json: {json}");
        assert!(
            json.contains("\"rects\":[[10.0,20.0,100.0,50.0],[10.0,80.0,60.0,50.0]]"),
            "json: {json}"
        );
        assert!(json.contains("\"quote\":\"选区原文\""), "json: {json}");
        assert!(
            json.contains("\"coord_space\":\"pdf_user_space_unrotated\""),
            "json: {json}"
        );
        // 宽为 0、空数组、坏 JSON 都被拦下。
        for bad_rects in ["[[0.0,0.0,0.0,10.0]]", "[]", "not json"] {
            let bad = c_string(bad_rects)?;
            // SAFETY: 参数均为合法 CString，结果通过 expect_error 释放。
            expect_error(unsafe {
                jz_office_annotation_pdf_anchor(0, bad.as_ptr(), quote.as_ptr())
            })?;
        }
        // SAFETY: 测试空指针防护逻辑。
        expect_error(unsafe {
            jz_office_annotation_pdf_anchor(0, std::ptr::null(), quote.as_ptr())
        })?;
        Ok(())
    }

    #[cfg(all(
        feature = "annotations",
        feature = "docx",
        feature = "xlsx",
        feature = "search"
    ))]
    #[test]
    fn annotation_capture_docx_and_relocate_with_sample_fixture() -> TestResult {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let docx_path = root.join("demo/src/main/assets/samples/sample.docx");
        let xlsx_path = root.join("demo/src/main/assets/samples/sample.xlsx");
        let document = jz_office_core::parse_path(&docx_path)?;
        let hits = document.search("综合样例");
        let hit = hits
            .first()
            .ok_or("sample docx must contain the search hit")?;
        let locator = jz_office_core::StructuredLocator::from(hit);
        let locator_json = serde_json::to_string(&locator)?;

        let docx_c = c_string(&docx_path.to_string_lossy())?;
        let locator_c = c_string(&locator_json)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let anchor_json = take_string_result(unsafe {
            jz_office_annotation_capture_docx(
                docx_c.as_ptr(),
                locator_c.as_ptr(),
                hit.start_char,
                hit.end_char,
            )
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(
            anchor_json.contains("\"format\":\"docx\""),
            "json: {anchor_json}"
        );
        assert!(anchor_json.contains("综合样例"), "json: {anchor_json}");

        let annotation_json = format!(
            r#"{{"id":"ann-docx","author":"reviewer","created_at":"2026-12-30T10:00:00+08:00","modified_at":"2026-12-30T10:00:00+08:00","kind":"comment","body":"样例批注","status":"open","deleted":false,"replies":[],"anchor":{anchor_json}}}"#
        );
        let empty = c_string(r#"{"schema_version":1,"annotations":[]}"#)?;
        let annotation_c = c_string(&annotation_json)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let sidecar_json = take_string_result(unsafe {
            jz_office_annotation_insert(empty.as_ptr(), annotation_c.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

        let sidecar_c = c_string(&sidecar_json)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let located = take_string_result(unsafe {
            jz_office_annotations_relocate(docx_c.as_ptr(), sidecar_c.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(located.contains("\"id\":\"ann-docx\""), "json: {located}");
        assert!(
            located.contains("\"status\":\"located\""),
            "json: {located}"
        );
        assert!(located.contains("\"anchor\""), "json: {located}");

        // 同一 DOCX 锚点对着 XLSX 文档重定位：格式不符判孤立且不带 anchor。
        let xlsx_c = c_string(&xlsx_path.to_string_lossy())?;
        let sidecar_c = c_string(&sidecar_json)?;
        // SAFETY: 参数均为合法 CString，结果通过 take_string_result 释放。
        let orphaned = take_string_result(unsafe {
            jz_office_annotations_relocate(xlsx_c.as_ptr(), sidecar_c.as_ptr())
        })
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        assert!(
            orphaned.contains("\"status\":\"orphaned\""),
            "json: {orphaned}"
        );
        assert!(!orphaned.contains("\"anchor\""), "json: {orphaned}");
        Ok(())
    }

    #[test]
    fn header_and_build_script_match_exported_symbols() -> TestResult {
        use std::collections::BTreeSet;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let lib_source =
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"))?;
        let header = std::fs::read_to_string(root.join("viewer-macos/Headers/jz_office.h"))?;
        let build_script = std::fs::read_to_string(root.join("scripts/build-macos.sh"))?;

        // 本库导出的 C 函数集合：从 lib.rs 的 extern 函数定义行提取。
        let pattern = ["extern ", "\"C\" fn jz_office_"].concat();
        let mut exported = BTreeSet::new();
        for line in lib_source.lines() {
            if line.contains(&pattern) {
                if let Some(name) = line
                    .split("fn ")
                    .nth(1)
                    .and_then(|rest| rest.split('(').next())
                {
                    exported.insert(name.trim().to_owned());
                }
            }
        }

        // 头文件声明集合：声明行以返回类型开头、包含函数名。
        let mut declared = BTreeSet::new();
        for line in header.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("JZStringResult")
                || trimmed.starts_with("JZBytesResult")
                || trimmed.starts_with("void")
            {
                if let Some(start) = trimmed.find("jz_office_") {
                    let name: String = trimmed[start..]
                        .chars()
                        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                        .collect();
                    declared.insert(name);
                }
            }
        }

        // 构建脚本导出符号白名单集合（符号名带下划线前缀）。
        let mut whitelisted = BTreeSet::new();
        for token in build_script.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')) {
            if let Some(name) = token.strip_prefix("_jz_office_") {
                whitelisted.insert(format!("jz_office_{name}"));
            }
        }

        assert_eq!(exported.len(), 22, "exported set: {exported:?}");
        assert_eq!(
            declared, exported,
            "header declarations diverge from exports"
        );
        assert_eq!(
            whitelisted, exported,
            "build-macos.sh exported_symbol whitelist diverges from exports"
        );
        Ok(())
    }
}
