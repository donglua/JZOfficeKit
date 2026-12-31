use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

fn into_jni_string_or_throw(
    mut env: JNIEnv<'_>,
    result: std::thread::Result<Result<jstring, String>>,
    panic_message: &str,
) -> jstring {
    let message = match result {
        Ok(Ok(value)) => return value,
        Ok(Err(error)) => error,
        Err(_) => panic_message.to_owned(),
    };
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    if env.throw_new("java/io/IOException", message).is_err() {
        return std::ptr::null_mut();
    }
    std::ptr::null_mut()
}

#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_parse(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path: String = env.get_string(&path).map_err(|e| e.to_string())?.into();
        let json =
            jz_office_core::parse_path_to_json(Path::new(&path)).map_err(|e| e.to_string())?;
        env.new_string(json)
            .map(JString::into_raw)
            .map_err(|e| e.to_string())
    }));
    into_jni_string_or_throw(env, result, "Document parser failed")
}

#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_parseFirstViewport(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path: String = env.get_string(&path).map_err(|e| e.to_string())?.into();
        let json = jz_office_core::parse_path_scoped_to_json(
            Path::new(&path),
            jz_office_core::Scope::FirstViewport,
        )
        .map_err(|e| e.to_string())?;
        env.new_string(json)
            .map(JString::into_raw)
            .map_err(|e| e.to_string())
    }));
    into_jni_string_or_throw(env, result, "Document parser failed")
}

#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_metadata(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path: String = env.get_string(&path).map_err(|e| e.to_string())?.into();
        let json =
            jz_office_core::metadata_path_to_json(Path::new(&path)).map_err(|e| e.to_string())?;
        env.new_string(json)
            .map(JString::into_raw)
            .map_err(|e| e.to_string())
    }));
    into_jni_string_or_throw(env, result, "Document metadata reader failed")
}

#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_prewarmSearchIndex(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
) {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
        let path: String = env.get_string(&path).map_err(|e| e.to_string())?.into();
        #[cfg(feature = "search")]
        {
            jz_office_core::prewarm_search_index(Path::new(&path)).map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "search"))]
        {
            let _ = path;
            Err("Document search is disabled in this build".to_owned())
        }
    }));
    let message = match result {
        Ok(Ok(())) => return,
        Ok(Err(error)) => error,
        Err(_) => "Document search index prewarm failed".to_owned(),
    };
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    let _ = env.throw_new("java/io/IOException", message);
}

#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_search(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
    query: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path: String = env.get_string(&path).map_err(|e| e.to_string())?.into();
        let query: String = env.get_string(&query).map_err(|e| e.to_string())?.into();
        #[cfg(feature = "search")]
        {
            let json = jz_office_core::search_path_to_json(Path::new(&path), &query)
                .map_err(|e| e.to_string())?;
            env.new_string(json)
                .map(JString::into_raw)
                .map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "search"))]
        {
            let _ = (&path, &query);
            Err("Document search is disabled in this build".to_owned())
        }
    }));
    into_jni_string_or_throw(env, result, "Document search failed")
}

/// 返回当前原生库是否启用了批注特性（默认构建为 false）。
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationsSupported(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jni::sys::jboolean {
    jni::sys::jboolean::from(cfg!(feature = "annotations"))
}

#[cfg(feature = "annotations")]
fn non_negative_jint_to_u32(value: jni::sys::jint, name: &str) -> Result<u32, String> {
    u32::try_from(value).map_err(|_| format!("{name} must be non-negative: {value}"))
}

#[cfg(feature = "annotations")]
fn jni_string(env: &mut JNIEnv<'_>, value: &JString<'_>) -> Result<String, String> {
    env.get_string(value).map(Into::into).map_err(|e| e.to_string())
}

#[cfg(feature = "annotations")]
fn new_jni_string(env: &JNIEnv<'_>, text: String) -> Result<jstring, String> {
    env.new_string(text)
        .map(JString::into_raw)
        .map_err(|e| e.to_string())
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationSidecarLoad(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sidecar_path: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path = jni_string(&mut env, &sidecar_path)?;
        let json = jz_office_core::annotation_sidecar_load_to_json(Path::new(&path))
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation sidecar load failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationSidecarSave(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sidecar_path: JString<'_>,
    sidecar_json: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path = jni_string(&mut env, &sidecar_path)?;
        let json = jni_string(&mut env, &sidecar_json)?;
        jz_office_core::annotation_sidecar_save_from_json(Path::new(&path), &json)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, "true".to_owned())
    }));
    into_jni_string_or_throw(env, result, "Annotation sidecar save failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationCaptureDocx(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    doc_path: JString<'_>,
    locator_json: JString<'_>,
    start_char: jni::sys::jint,
    end_char: jni::sys::jint,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path = jni_string(&mut env, &doc_path)?;
        let locator = jni_string(&mut env, &locator_json)?;
        let start = non_negative_jint_to_u32(start_char, "startChar")?;
        let end = non_negative_jint_to_u32(end_char, "endChar")?;
        let json = jz_office_core::annotation_capture_docx_to_json(
            Path::new(&path),
            &locator,
            start,
            end,
        )
        .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation DOCX capture failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationCaptureXlsx(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    doc_path: JString<'_>,
    locator_json: JString<'_>,
    start_char: jni::sys::jint,
    end_char: jni::sys::jint,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path = jni_string(&mut env, &doc_path)?;
        let locator = jni_string(&mut env, &locator_json)?;
        let start = non_negative_jint_to_u32(start_char, "startChar")?;
        let end = non_negative_jint_to_u32(end_char, "endChar")?;
        let json = jz_office_core::annotation_capture_xlsx_to_json(
            Path::new(&path),
            &locator,
            start,
            end,
        )
        .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation XLSX capture failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationCapturePptx(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    doc_path: JString<'_>,
    locator_json: JString<'_>,
    start_char: jni::sys::jint,
    end_char: jni::sys::jint,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path = jni_string(&mut env, &doc_path)?;
        let locator = jni_string(&mut env, &locator_json)?;
        let start = non_negative_jint_to_u32(start_char, "startChar")?;
        let end = non_negative_jint_to_u32(end_char, "endChar")?;
        let json = jz_office_core::annotation_capture_pptx_to_json(
            Path::new(&path),
            &locator,
            start,
            end,
        )
        .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation PPTX capture failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationPdfAnchor(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    page_index: jni::sys::jint,
    rects_json: JString<'_>,
    quote: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let page = non_negative_jint_to_u32(page_index, "pageIndex")?;
        let rects = jni_string(&mut env, &rects_json)?;
        let quote = jni_string(&mut env, &quote)?;
        let json = jz_office_core::annotation_pdf_anchor_to_json(page, &rects, &quote)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation PDF anchor failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationInsert(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sidecar_json: JString<'_>,
    annotation_json: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let sidecar = jni_string(&mut env, &sidecar_json)?;
        let annotation = jni_string(&mut env, &annotation_json)?;
        let json = jz_office_core::annotation_insert_json(&sidecar, &annotation)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation insert failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationUpdateBody(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sidecar_json: JString<'_>,
    id: JString<'_>,
    body: JString<'_>,
    modified_at: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let sidecar = jni_string(&mut env, &sidecar_json)?;
        let id = jni_string(&mut env, &id)?;
        let body = jni_string(&mut env, &body)?;
        let modified = jni_string(&mut env, &modified_at)?;
        let json = jz_office_core::annotation_update_body_json(&sidecar, &id, &body, &modified)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation update_body failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationReply(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sidecar_json: JString<'_>,
    id: JString<'_>,
    reply_json: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let sidecar = jni_string(&mut env, &sidecar_json)?;
        let id = jni_string(&mut env, &id)?;
        let reply = jni_string(&mut env, &reply_json)?;
        let json = jz_office_core::annotation_reply_json(&sidecar, &id, &reply)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation reply failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationSetStatus(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sidecar_json: JString<'_>,
    id: JString<'_>,
    status: JString<'_>,
    modified_at: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let sidecar = jni_string(&mut env, &sidecar_json)?;
        let id = jni_string(&mut env, &id)?;
        let status = jni_string(&mut env, &status)?;
        let modified = jni_string(&mut env, &modified_at)?;
        let json = jz_office_core::annotation_set_status_json(&sidecar, &id, &status, &modified)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation set_status failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationSoftDelete(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sidecar_json: JString<'_>,
    id: JString<'_>,
    modified_at: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let sidecar = jni_string(&mut env, &sidecar_json)?;
        let id = jni_string(&mut env, &id)?;
        let modified = jni_string(&mut env, &modified_at)?;
        let json = jz_office_core::annotation_soft_delete_json(&sidecar, &id, &modified)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotation soft_delete failed")
}

#[cfg(feature = "annotations")]
#[no_mangle]
pub extern "system" fn Java_cn_jingzhuan_lib_office_NativeCore_annotationsRelocate(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    doc_path: JString<'_>,
    sidecar_json: JString<'_>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<jstring, String> {
        let path = jni_string(&mut env, &doc_path)?;
        let sidecar = jni_string(&mut env, &sidecar_json)?;
        let json = jz_office_core::annotations_relocate_to_json(Path::new(&path), &sidecar)
            .map_err(|e| e.to_string())?;
        new_jni_string(&env, json)
    }));
    into_jni_string_or_throw(env, result, "Annotations relocate failed")
}
