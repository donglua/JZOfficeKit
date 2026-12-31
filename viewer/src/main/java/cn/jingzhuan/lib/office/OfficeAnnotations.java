package cn.jingzhuan.lib.office;

import java.io.IOException;

/**
 * 批注 sidecar 与锚点操作的薄 JSON 桥接封装（纯 Java 11，零 Android 依赖）。
 *
 * <p>预编译 AAR 默认不启用 {@code annotations} 特性以控制产物体积；调用前可通过
 * {@link #isSupported()} 探测。未启用时全部操作抛出 {@link IOException} 并携带统一消息。
 */
public final class OfficeAnnotations {
    static final String DISABLED_MESSAGE = "Annotations are disabled in this build";

    interface Bridge {
        boolean annotationsSupported();
        String loadSidecar(String sidecarPath) throws IOException;
        String saveSidecar(String sidecarPath, String sidecarJson) throws IOException;
        String captureDocx(String docPath, String locatorJson, int startChar, int endChar) throws IOException;
        String captureXlsx(String docPath, String locatorJson, int startChar, int endChar) throws IOException;
        String capturePptx(String docPath, String locatorJson, int startChar, int endChar) throws IOException;
        String pdfAnchor(int pageIndex, String rectsJson, String quote) throws IOException;
        String insert(String sidecarJson, String annotationJson) throws IOException;
        String updateBody(String sidecarJson, String id, String body, String modifiedAt) throws IOException;
        String reply(String sidecarJson, String id, String replyJson) throws IOException;
        String setStatus(String sidecarJson, String id, String status, String modifiedAt) throws IOException;
        String softDelete(String sidecarJson, String id, String modifiedAt) throws IOException;
        String relocate(String docPath, String sidecarJson) throws IOException;
    }

    private static final Bridge NATIVE_BRIDGE = new Bridge() {
        @Override public boolean annotationsSupported() { return NativeCore.annotationsSupported(); }
        @Override public String loadSidecar(String sidecarPath) throws IOException { return NativeCore.annotationSidecarLoad(sidecarPath); }
        @Override public String saveSidecar(String sidecarPath, String sidecarJson) throws IOException { return NativeCore.annotationSidecarSave(sidecarPath, sidecarJson); }
        @Override public String captureDocx(String docPath, String locatorJson, int startChar, int endChar) throws IOException { return NativeCore.annotationCaptureDocx(docPath, locatorJson, startChar, endChar); }
        @Override public String captureXlsx(String docPath, String locatorJson, int startChar, int endChar) throws IOException { return NativeCore.annotationCaptureXlsx(docPath, locatorJson, startChar, endChar); }
        @Override public String capturePptx(String docPath, String locatorJson, int startChar, int endChar) throws IOException { return NativeCore.annotationCapturePptx(docPath, locatorJson, startChar, endChar); }
        @Override public String pdfAnchor(int pageIndex, String rectsJson, String quote) throws IOException { return NativeCore.annotationPdfAnchor(pageIndex, rectsJson, quote); }
        @Override public String insert(String sidecarJson, String annotationJson) throws IOException { return NativeCore.annotationInsert(sidecarJson, annotationJson); }
        @Override public String updateBody(String sidecarJson, String id, String body, String modifiedAt) throws IOException { return NativeCore.annotationUpdateBody(sidecarJson, id, body, modifiedAt); }
        @Override public String reply(String sidecarJson, String id, String replyJson) throws IOException { return NativeCore.annotationReply(sidecarJson, id, replyJson); }
        @Override public String setStatus(String sidecarJson, String id, String status, String modifiedAt) throws IOException { return NativeCore.annotationSetStatus(sidecarJson, id, status, modifiedAt); }
        @Override public String softDelete(String sidecarJson, String id, String modifiedAt) throws IOException { return NativeCore.annotationSoftDelete(sidecarJson, id, modifiedAt); }
        @Override public String relocate(String docPath, String sidecarJson) throws IOException { return NativeCore.annotationsRelocate(docPath, sidecarJson); }
    };

    private static volatile Bridge bridge = NATIVE_BRIDGE;

    private OfficeAnnotations() { }

    static void setBridgeForTests(Bridge testBridge) {
        bridge = testBridge == null ? NATIVE_BRIDGE : testBridge;
    }

    static void resetBridgeForTests() {
        bridge = NATIVE_BRIDGE;
    }

    public static boolean isSupported() {
        return bridge.annotationsSupported();
    }

    private static void requireSupported() throws IOException {
        if (!bridge.annotationsSupported()) {
            throw new IOException(DISABLED_MESSAGE);
        }
    }

    private static String requireNonEmpty(String value, String name) {
        if (value == null || value.isEmpty()) {
            throw new IllegalArgumentException(name + " cannot be empty");
        }
        return value;
    }

    private static String requireNonNull(String value, String name) {
        if (value == null) {
            throw new IllegalArgumentException(name + " cannot be null");
        }
        return value;
    }

    private static int requireNonNegative(int value, String name) {
        if (value < 0) {
            throw new IllegalArgumentException(name + " must be non-negative: " + value);
        }
        return value;
    }

    public static String loadSidecarJson(String sidecarPath) throws IOException {
        requireSupported();
        return bridge.loadSidecar(requireNonEmpty(sidecarPath, "sidecarPath"));
    }

    public static String saveSidecarJson(String sidecarPath, String sidecarJson) throws IOException {
        requireSupported();
        return bridge.saveSidecar(
            requireNonEmpty(sidecarPath, "sidecarPath"),
            requireNonEmpty(sidecarJson, "sidecarJson")
        );
    }

    public static String captureDocxAnchorJson(String docPath, String locatorJson, int startChar, int endChar) throws IOException {
        requireSupported();
        return bridge.captureDocx(
            requireNonEmpty(docPath, "docPath"),
            requireNonEmpty(locatorJson, "locatorJson"),
            requireNonNegative(startChar, "startChar"),
            requireNonNegative(endChar, "endChar")
        );
    }

    public static String captureXlsxAnchorJson(String docPath, String locatorJson, int startChar, int endChar) throws IOException {
        requireSupported();
        return bridge.captureXlsx(
            requireNonEmpty(docPath, "docPath"),
            requireNonEmpty(locatorJson, "locatorJson"),
            requireNonNegative(startChar, "startChar"),
            requireNonNegative(endChar, "endChar")
        );
    }

    public static String capturePptxAnchorJson(String docPath, String locatorJson, int startChar, int endChar) throws IOException {
        requireSupported();
        return bridge.capturePptx(
            requireNonEmpty(docPath, "docPath"),
            requireNonEmpty(locatorJson, "locatorJson"),
            requireNonNegative(startChar, "startChar"),
            requireNonNegative(endChar, "endChar")
        );
    }

    public static String createPdfAnchorJson(int pageIndex, String rectsJson, String quote) throws IOException {
        requireSupported();
        return bridge.pdfAnchor(
            requireNonNegative(pageIndex, "pageIndex"),
            requireNonEmpty(rectsJson, "rectsJson"),
            requireNonNull(quote, "quote")
        );
    }

    public static String insertAnnotationJson(String sidecarJson, String annotationJson) throws IOException {
        requireSupported();
        return bridge.insert(
            requireNonEmpty(sidecarJson, "sidecarJson"),
            requireNonEmpty(annotationJson, "annotationJson")
        );
    }

    public static String updateAnnotationBodyJson(String sidecarJson, String id, String body, String modifiedAt) throws IOException {
        requireSupported();
        return bridge.updateBody(
            requireNonEmpty(sidecarJson, "sidecarJson"),
            requireNonEmpty(id, "id"),
            requireNonNull(body, "body"),
            requireNonEmpty(modifiedAt, "modifiedAt")
        );
    }

    public static String replyToAnnotationJson(String sidecarJson, String id, String replyJson) throws IOException {
        requireSupported();
        return bridge.reply(
            requireNonEmpty(sidecarJson, "sidecarJson"),
            requireNonEmpty(id, "id"),
            requireNonEmpty(replyJson, "replyJson")
        );
    }

    public static String setAnnotationStatusJson(String sidecarJson, String id, String status, String modifiedAt) throws IOException {
        requireSupported();
        return bridge.setStatus(
            requireNonEmpty(sidecarJson, "sidecarJson"),
            requireNonEmpty(id, "id"),
            requireNonEmpty(status, "status"),
            requireNonEmpty(modifiedAt, "modifiedAt")
        );
    }

    public static String softDeleteAnnotationJson(String sidecarJson, String id, String modifiedAt) throws IOException {
        requireSupported();
        return bridge.softDelete(
            requireNonEmpty(sidecarJson, "sidecarJson"),
            requireNonEmpty(id, "id"),
            requireNonEmpty(modifiedAt, "modifiedAt")
        );
    }

    public static String relocateAnnotationsJson(String docPath, String sidecarJson) throws IOException {
        requireSupported();
        return bridge.relocate(
            requireNonEmpty(docPath, "docPath"),
            requireNonEmpty(sidecarJson, "sidecarJson")
        );
    }
}
