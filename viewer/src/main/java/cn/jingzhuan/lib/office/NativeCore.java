package cn.jingzhuan.lib.office;

import java.io.IOException;

final class NativeCore {
    static { System.loadLibrary("jz_office"); }
    static native String parse(String cachedPath) throws IOException;
    /** 首屏范围解析：只排版首页/首张幻灯片/首个工作表，用于封面缩略图 */
    static native String parseFirstViewport(String cachedPath) throws IOException;
    /** 轻量元数据速读：只读取格式与页数所需的部件 */
    static native String metadata(String cachedPath) throws IOException;
    /**
     * 可选地预热全文检索索引；默认解析不调用此方法，首次搜索会按需构建。
     * 调用方应仅在确认即将搜索且位于后台线程时调用。
     */
    static native void prewarmSearchIndex(String cachedPath) throws IOException;
    static native String search(String cachedPath, String query) throws IOException;

    /** 当前原生库是否包含批注特性（默认构建为 false）。 */
    static native boolean annotationsSupported();
    static native String annotationSidecarLoad(String sidecarPath) throws IOException;
    static native String annotationSidecarSave(String sidecarPath, String sidecarJson) throws IOException;
    static native String annotationCaptureDocx(String docPath, String locatorJson, int startChar, int endChar) throws IOException;
    static native String annotationCaptureXlsx(String docPath, String locatorJson, int startChar, int endChar) throws IOException;
    static native String annotationCapturePptx(String docPath, String locatorJson, int startChar, int endChar) throws IOException;
    static native String annotationPdfAnchor(int pageIndex, String rectsJson, String quote) throws IOException;
    static native String annotationInsert(String sidecarJson, String annotationJson) throws IOException;
    static native String annotationUpdateBody(String sidecarJson, String id, String body, String modifiedAt) throws IOException;
    static native String annotationReply(String sidecarJson, String id, String replyJson) throws IOException;
    static native String annotationSetStatus(String sidecarJson, String id, String status, String modifiedAt) throws IOException;
    static native String annotationSoftDelete(String sidecarJson, String id, String modifiedAt) throws IOException;
    static native String annotationsRelocate(String docPath, String sidecarJson) throws IOException;
}
