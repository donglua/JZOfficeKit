// 豁免 #[napi] 宏自动展开代码中的内部 unsafe 块注释检查，确保 workspace clippy 门禁通过
#![allow(clippy::undocumented_unsafe_blocks)]

use napi_derive_ohos::napi;
use napi_ohos::bindgen_prelude::*;
use napi_ohos::{Env, Error, Result, Task};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

fn parse_path_to_json(path: &str) -> Result<String> {
    let result = catch_unwind(AssertUnwindSafe(
        || -> std::result::Result<String, String> {
            jz_office_core::parse_path_to_json(Path::new(path)).map_err(|e| e.to_string())
        },
    ));

    match result {
        Ok(Ok(json)) => Ok(json),
        Ok(Err(error)) => Err(Error::from_reason(error)),
        Err(_) => Err(Error::from_reason("Document parser failed".to_owned())),
    }
}

fn parse_first_viewport_to_json(path: &str) -> Result<String> {
    let result = catch_unwind(AssertUnwindSafe(
        || -> std::result::Result<String, String> {
            jz_office_core::parse_path_scoped_to_json(
                Path::new(path),
                jz_office_core::Scope::FirstViewport,
            )
            .map_err(|e| e.to_string())
        },
    ));

    match result {
        Ok(Ok(json)) => Ok(json),
        Ok(Err(error)) => Err(Error::from_reason(error)),
        Err(_) => Err(Error::from_reason("Document parser failed".to_owned())),
    }
}

fn metadata_to_json(path: &str) -> Result<String> {
    let result = catch_unwind(AssertUnwindSafe(
        || -> std::result::Result<String, String> {
            jz_office_core::metadata_path_to_json(Path::new(path)).map_err(|e| e.to_string())
        },
    ));

    match result {
        Ok(Ok(json)) => Ok(json),
        Ok(Err(error)) => Err(Error::from_reason(error)),
        Err(_) => Err(Error::from_reason(
            "Document metadata reader failed".to_owned(),
        )),
    }
}

fn search_path_to_json(path: &str, query: &str) -> Result<String> {
    let result = catch_unwind(AssertUnwindSafe(
        || -> std::result::Result<String, String> {
            #[cfg(feature = "search")]
            {
                jz_office_core::search_path_to_json(Path::new(path), query)
                    .map_err(|e| e.to_string())
            }
            #[cfg(not(feature = "search"))]
            {
                let _ = (path, query);
                Err("Document search is disabled in this build".to_owned())
            }
        },
    ));

    match result {
        Ok(Ok(json)) => Ok(json),
        Ok(Err(error)) => Err(Error::from_reason(error)),
        Err(_) => Err(Error::from_reason("Document search failed".to_owned())),
    }
}

fn create_arraybuffer_from_vec(env: &Env, data: Vec<u8>) -> Result<ArrayBuffer<'static>> {
    let mut raw_value = std::ptr::null_mut();
    let mut data_ptr = std::ptr::null_mut();
    let len = data.len();
    let status = unsafe {
        napi_ohos::sys::napi_create_arraybuffer(env.raw(), len, &mut data_ptr, &mut raw_value)
    };
    if status != napi_ohos::sys::Status::napi_ok {
        return Err(Error::from_status(Status::from(status)));
    }
    if !data_ptr.is_null() && len > 0 {
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), data_ptr.cast(), len);
        }
    }
    unsafe { ArrayBuffer::from_napi_value(env.raw(), raw_value) }
}

fn read_zip_part_bytes(path: &str, part: &str) -> Result<Vec<u8>> {
    let result = catch_unwind(AssertUnwindSafe(
        || -> std::result::Result<Vec<u8>, String> {
            jz_office_core::read_part(Path::new(path), part).map_err(|e| e.to_string())
        },
    ));

    match result {
        Ok(Ok(data)) => Ok(data),
        Ok(Err(error)) => Err(Error::from_reason(error)),
        Err(_) => Err(Error::from_reason(
            "Failed to read document part".to_owned(),
        )),
    }
}

/// 同步解析接口（对齐 Android NativeCore.parse）
#[napi]
pub fn parse(path: String) -> Result<String> {
    parse_path_to_json(&path)
}

pub struct ParseDocumentTask {
    path: String,
}

#[napi]
impl Task for ParseDocumentTask {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        parse_path_to_json(&self.path)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// 异步解析接口（使用鸿蒙底层 libuv Worker 线程池，不阻塞 ArkUI 主线程）
#[napi]
pub fn parse_async(
    path: String,
    abort_signal: Option<AbortSignal>,
) -> AsyncTask<ParseDocumentTask> {
    AsyncTask::with_optional_signal(ParseDocumentTask { path }, abort_signal)
}

pub struct ParseFirstViewportTask {
    path: String,
}

#[napi]
impl Task for ParseFirstViewportTask {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        parse_first_viewport_to_json(&self.path)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// 异步首屏解析接口：只排版首页/首张幻灯片/首个工作表，用于封面缩略图
#[napi]
pub fn parse_first_viewport_async(
    path: String,
    abort_signal: Option<AbortSignal>,
) -> AsyncTask<ParseFirstViewportTask> {
    AsyncTask::with_optional_signal(ParseFirstViewportTask { path }, abort_signal)
}

/// 同步首屏解析接口（对齐 Android NativeCore.parseFirstViewport）
#[napi]
pub fn parse_first_viewport(path: String) -> Result<String> {
    parse_first_viewport_to_json(&path)
}

pub struct MetadataTask {
    path: String,
}

#[napi]
impl Task for MetadataTask {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        metadata_to_json(&self.path)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// 异步轻量元数据速读：只读取格式与页数所需的部件
#[napi]
pub fn read_metadata_async(
    path: String,
    abort_signal: Option<AbortSignal>,
) -> AsyncTask<MetadataTask> {
    AsyncTask::with_optional_signal(MetadataTask { path }, abort_signal)
}

/// 同步轻量元数据速读接口（对齐 Android NativeCore.metadata）
#[napi]
pub fn read_metadata(path: String) -> Result<String> {
    metadata_to_json(&path)
}

fn prewarm_search_index(path: &str) -> Result<()> {
    let result = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "search")]
        {
            jz_office_core::prewarm_search_index(Path::new(path)).map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "search"))]
        {
            let _ = path;
            Err("Document search is disabled in this build".to_owned())
        }
    }));
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(Error::from_reason(error)),
        Err(_) => Err(Error::from_reason(
            "Document search index prewarm failed".to_owned(),
        )),
    }
}

/// 同步预热全文检索索引。默认解析不会调用，调用方应仅在后台空闲时显式使用。
#[napi]
pub fn prewarm_search_index_for_path(path: String) -> Result<()> {
    prewarm_search_index(&path)
}

pub struct PrewarmSearchIndexTask {
    path: String,
}

#[napi]
impl Task for PrewarmSearchIndexTask {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> Result<Self::Output> {
        prewarm_search_index(&self.path)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// 异步预热全文检索索引，不阻塞 ArkUI 主线程。
#[napi]
pub fn prewarm_search_index_async(
    path: String,
    abort_signal: Option<AbortSignal>,
) -> AsyncTask<PrewarmSearchIndexTask> {
    AsyncTask::with_optional_signal(PrewarmSearchIndexTask { path }, abort_signal)
}

/// 同步全文检索接口（对齐 Android NativeCore.search）
#[napi]
pub fn search(path: String, query: String) -> Result<String> {
    search_path_to_json(&path, &query)
}

pub struct SearchDocumentTask {
    path: String,
    query: String,
}

#[napi]
impl Task for SearchDocumentTask {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        search_path_to_json(&self.path, &self.query)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// 异步全文检索接口（使用鸿蒙底层 libuv Worker 线程池，不阻塞 ArkUI 主线程）
#[napi]
pub fn search_async(
    path: String,
    query: String,
    abort_signal: Option<AbortSignal>,
) -> AsyncTask<SearchDocumentTask> {
    AsyncTask::with_optional_signal(SearchDocumentTask { path, query }, abort_signal)
}

pub struct ReadPartTask {
    path: String,
    part: String,
}

#[napi]
impl Task for ReadPartTask {
    type Output = Vec<u8>;
    type JsValue = ArrayBuffer<'static>;

    fn compute(&mut self) -> Result<Self::Output> {
        read_zip_part_bytes(&self.path, &self.part)
    }

    fn resolve(&mut self, env: Env, output: Self::Output) -> Result<Self::JsValue> {
        create_arraybuffer_from_vec(&env, output)
    }
}

/// 异步读取文档 ZIP 包内指定部件字节流（用于按需加载内嵌图片）
#[napi]
pub fn read_part_async(
    path: String,
    part: String,
    abort_signal: Option<AbortSignal>,
) -> AsyncTask<ReadPartTask> {
    AsyncTask::with_optional_signal(ReadPartTask { path, part }, abort_signal)
}

/// 同步读取文档 ZIP 包内指定部件字节流
#[napi]
pub fn read_part(env: Env, path: String, part: String) -> Result<ArrayBuffer<'static>> {
    let bytes = read_zip_part_bytes(&path, &part)?;
    create_arraybuffer_from_vec(&env, bytes)
}

/// 清除当前缓存的所有文档包及 ZIP 索引句柄
#[napi]
pub fn clear_cache() -> Result<()> {
    jz_office_core::clear_package_cache();
    Ok(())
}

/// 精准清除指定文档路径在底层缓存的包句柄与 ZIP 索引
#[napi]
pub fn evict_cache(path: String) -> Result<()> {
    let result = catch_unwind(AssertUnwindSafe(|| {
        jz_office_core::evict_package_cache(Path::new(&path));
    }));
    match result {
        Ok(()) => Ok(()),
        Err(_) => Err(Error::from_reason(
            "Failed to evict package cache".to_owned(),
        )),
    }
}

#[cfg(not(feature = "annotations"))]
const ANNOTATIONS_DISABLED: &str = "Annotations are disabled in this build";

#[cfg(feature = "annotations")]
fn parse_u32_arg(raw: &str, name: &str) -> std::result::Result<u32, String> {
    raw.parse::<u32>()
        .map_err(|_| format!("invalid unsigned integer for {name}: {raw}"))
}

#[cfg(feature = "annotations")]
fn expect_args<'a>(
    args: &'a [String],
    expected: usize,
    op: &str,
) -> std::result::Result<&'a [String], String> {
    if args.len() != expected {
        return Err(format!(
            "annotation op '{op}' expects {expected} args, got {}",
            args.len()
        ));
    }
    Ok(args)
}

#[cfg(feature = "annotations")]
fn run_capture<E, F>(args: &[String], op: &str, f: F) -> std::result::Result<String, String>
where
    E: std::fmt::Display,
    F: FnOnce(&Path, &str, u32, u32) -> std::result::Result<String, E>,
{
    let a = expect_args(args, 4, op)?;
    let start = parse_u32_arg(&a[2], "startChar")?;
    let end = parse_u32_arg(&a[3], "endChar")?;
    f(Path::new(&a[0]), &a[1], start, end).map_err(|e| e.to_string())
}

#[cfg(feature = "annotations")]
fn dispatch_annotation_op(op: &str, args: &[String]) -> Result<String> {
    let outcome = catch_unwind(AssertUnwindSafe(
        || -> std::result::Result<String, String> {
            match op {
                "sidecar_load" => {
                    let a = expect_args(args, 1, op)?;
                    jz_office_core::annotation_sidecar_load_to_json(Path::new(&a[0]))
                        .map_err(|e| e.to_string())
                }
                "sidecar_save" => {
                    let a = expect_args(args, 2, op)?;
                    jz_office_core::annotation_sidecar_save_from_json(Path::new(&a[0]), &a[1])
                        .map(|()| "true".to_owned())
                        .map_err(|e| e.to_string())
                }
                "capture_docx" => {
                    run_capture(args, op, jz_office_core::annotation_capture_docx_to_json)
                }
                "capture_xlsx" => {
                    run_capture(args, op, jz_office_core::annotation_capture_xlsx_to_json)
                }
                "capture_pptx" => {
                    run_capture(args, op, jz_office_core::annotation_capture_pptx_to_json)
                }
                "pdf_anchor" => {
                    let a = expect_args(args, 3, op)?;
                    let page = parse_u32_arg(&a[0], "pageIndex")?;
                    jz_office_core::annotation_pdf_anchor_to_json(page, &a[1], &a[2])
                        .map_err(|e| e.to_string())
                }
                "insert" => {
                    let a = expect_args(args, 2, op)?;
                    jz_office_core::annotation_insert_json(&a[0], &a[1]).map_err(|e| e.to_string())
                }
                "update_body" => {
                    let a = expect_args(args, 4, op)?;
                    jz_office_core::annotation_update_body_json(&a[0], &a[1], &a[2], &a[3])
                        .map_err(|e| e.to_string())
                }
                "reply" => {
                    let a = expect_args(args, 3, op)?;
                    jz_office_core::annotation_reply_json(&a[0], &a[1], &a[2])
                        .map_err(|e| e.to_string())
                }
                "set_status" => {
                    let a = expect_args(args, 4, op)?;
                    jz_office_core::annotation_set_status_json(&a[0], &a[1], &a[2], &a[3])
                        .map_err(|e| e.to_string())
                }
                "soft_delete" => {
                    let a = expect_args(args, 3, op)?;
                    jz_office_core::annotation_soft_delete_json(&a[0], &a[1], &a[2])
                        .map_err(|e| e.to_string())
                }
                "relocate" => {
                    let a = expect_args(args, 2, op)?;
                    jz_office_core::annotations_relocate_to_json(Path::new(&a[0]), &a[1])
                        .map_err(|e| e.to_string())
                }
                other => Err(format!("unknown annotation op: {other}")),
            }
        },
    ));
    match outcome {
        Ok(Ok(json)) => Ok(json),
        Ok(Err(error)) => Err(Error::from_reason(error)),
        Err(_) => Err(Error::from_reason("Annotation call failed".to_owned())),
    }
}

#[cfg(not(feature = "annotations"))]
fn dispatch_annotation_op(_op: &str, _args: &[String]) -> Result<String> {
    Err(Error::from_reason(ANNOTATIONS_DISABLED.to_owned()))
}

/// 当前原生库是否启用批注特性（默认构建为 false）。
#[napi]
pub fn annotations_supported() -> bool {
    cfg!(feature = "annotations")
}

/// 同步批注分发入口（未启用 annotations 时直接返回禁用错误）。
#[napi]
pub fn annotation_call(op: String, args: Vec<String>) -> Result<String> {
    dispatch_annotation_op(&op, &args)
}

pub struct AnnotationCallTask {
    op: String,
    args: Vec<String>,
}

#[napi]
impl Task for AnnotationCallTask {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        dispatch_annotation_op(&self.op, &self.args)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// 异步批注分发入口（通过 libuv Worker 线程池执行）。
#[napi]
pub fn annotation_call_async(
    op: String,
    args: Vec<String>,
    abort_signal: Option<AbortSignal>,
) -> AsyncTask<AnnotationCallTask> {
    AsyncTask::with_optional_signal(AnnotationCallTask { op, args }, abort_signal)
}
