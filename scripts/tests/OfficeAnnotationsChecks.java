package cn.jingzhuan.lib.office;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

/**
 * 纯 JVM 批注薄封装检查（零 Android SDK 与 .so 依赖）：
 * <pre>
 * javac --release 11 -Xlint:all -Werror -d /tmp/jz-annotations-checks \
 *   viewer/src/main/java/cn/jingzhuan/lib/office/NativeCore.java \
 *   viewer/src/main/java/cn/jingzhuan/lib/office/OfficeAnnotations.java \
 *   scripts/tests/OfficeAnnotationsChecks.java
 * java -cp /tmp/jz-annotations-checks cn.jingzhuan.lib.office.OfficeAnnotationsChecks
 * </pre>
 */
public final class OfficeAnnotationsChecks {
    private static int checks = 0;

    private OfficeAnnotationsChecks() { }

    private static void check(boolean cond, String msg) {
        checks++;
        if (!cond) throw new AssertionError(msg);
    }

    private static void expectThrows(Class<? extends Throwable> expected, String contains, RunnableThrowing r) {
        try {
            r.run();
        } catch (Throwable t) {
            check(expected.isInstance(t), "expected " + expected.getSimpleName() + ", got " + t);
            if (contains != null) {
                check(t.getMessage() != null && t.getMessage().contains(contains),
                    "expected message containing '" + contains + "', got '" + t.getMessage() + "'");
            }
            return;
        }
        throw new AssertionError("expected " + expected.getSimpleName() + " to be thrown");
    }

    @FunctionalInterface
    private interface RunnableThrowing {
        void run() throws Exception;
    }

    public static void main(String[] args) throws Exception {
        final List<String> calls = new ArrayList<>();
        try {
            // 关闭态：isSupported() 为 false，12 个入口全部抛出统一禁用错误。
            OfficeAnnotations.setBridgeForTests(new OfficeAnnotations.Bridge() {
                @Override public boolean annotationsSupported() { return false; }
                @Override public String loadSidecar(String p) { calls.add("load"); return "{}"; }
                @Override public String saveSidecar(String p, String j) { calls.add("save"); return "true"; }
                @Override public String captureDocx(String p, String l, int s, int e) { calls.add("docx"); return "{}"; }
                @Override public String captureXlsx(String p, String l, int s, int e) { calls.add("xlsx"); return "{}"; }
                @Override public String capturePptx(String p, String l, int s, int e) { calls.add("pptx"); return "{}"; }
                @Override public String pdfAnchor(int page, String r, String q) { calls.add("pdf"); return "{}"; }
                @Override public String insert(String sc, String a) { calls.add("insert"); return sc; }
                @Override public String updateBody(String sc, String id, String b, String m) { calls.add("update"); return sc; }
                @Override public String reply(String sc, String id, String r) { calls.add("reply"); return sc; }
                @Override public String setStatus(String sc, String id, String st, String m) { calls.add("status"); return sc; }
                @Override public String softDelete(String sc, String id, String m) { calls.add("delete"); return sc; }
                @Override public String relocate(String p, String sc) { calls.add("relocate"); return "[]"; }
            });
            check(!OfficeAnnotations.isSupported(), "disabled bridge reports false");
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.loadSidecarJson("/a"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.saveSidecarJson("/a", "{}"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.captureDocxAnchorJson("/a", "{}", 0, 1));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.captureXlsxAnchorJson("/a", "{}", 0, 1));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.capturePptxAnchorJson("/a", "{}", 0, 1));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.createPdfAnchorJson(0, "[]", "q"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.insertAnnotationJson("{}", "{}"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.updateAnnotationBodyJson("{}", "1", "b", "t"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.replyToAnnotationJson("{}", "1", "{}"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.setAnnotationStatusJson("{}", "1", "open", "t"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.softDeleteAnnotationJson("{}", "1", "t"));
            expectThrows(IOException.class, "Annotations are disabled in this build", () -> OfficeAnnotations.relocateAnnotationsJson("/a", "{}"));
            check(calls.isEmpty(), "disabled bridge must not invoke native methods");

            // 开启态：参数校验 + 12 个入口转发。
            OfficeAnnotations.setBridgeForTests(new OfficeAnnotations.Bridge() {
                @Override public boolean annotationsSupported() { return true; }
                @Override public String loadSidecar(String p) { calls.add("load:" + p); return "load_ok"; }
                @Override public String saveSidecar(String p, String j) { calls.add("save:" + p + ":" + j); return "true"; }
                @Override public String captureDocx(String p, String l, int s, int e) { calls.add("docx:" + s + ":" + e); return "docx_ok"; }
                @Override public String captureXlsx(String p, String l, int s, int e) { calls.add("xlsx:" + s + ":" + e); return "xlsx_ok"; }
                @Override public String capturePptx(String p, String l, int s, int e) { calls.add("pptx:" + s + ":" + e); return "pptx_ok"; }
                @Override public String pdfAnchor(int page, String r, String q) { calls.add("pdf:" + page + ":" + q); return "pdf_ok"; }
                @Override public String insert(String sc, String a) { calls.add("insert"); return "insert_ok"; }
                @Override public String updateBody(String sc, String id, String b, String m) { calls.add("update:" + id + ":" + b); return "update_ok"; }
                @Override public String reply(String sc, String id, String r) { calls.add("reply:" + id); return "reply_ok"; }
                @Override public String setStatus(String sc, String id, String st, String m) { calls.add("status:" + st); return "status_ok"; }
                @Override public String softDelete(String sc, String id, String m) { calls.add("delete:" + id); return "delete_ok"; }
                @Override public String relocate(String p, String sc) { calls.add("relocate:" + p); return "relocate_ok"; }
            });
            check(OfficeAnnotations.isSupported(), "enabled bridge reports true");
            expectThrows(IllegalArgumentException.class, null, () -> OfficeAnnotations.loadSidecarJson(""));
            expectThrows(IllegalArgumentException.class, null, () -> OfficeAnnotations.captureDocxAnchorJson("/a", "{}", -1, 1));
            expectThrows(IllegalArgumentException.class, null, () -> OfficeAnnotations.createPdfAnchorJson(-1, "[]", ""));
            expectThrows(IllegalArgumentException.class, null, () -> OfficeAnnotations.updateAnnotationBodyJson("{}", "", "b", "t"));

            check("load_ok".equals(OfficeAnnotations.loadSidecarJson("/s")), "load");
            check("true".equals(OfficeAnnotations.saveSidecarJson("/s", "{}")), "save");
            check("docx_ok".equals(OfficeAnnotations.captureDocxAnchorJson("/d", "{}", 1, 5)), "docx");
            check("xlsx_ok".equals(OfficeAnnotations.captureXlsxAnchorJson("/x", "{}", 2, 6)), "xlsx");
            check("pptx_ok".equals(OfficeAnnotations.capturePptxAnchorJson("/p", "{}", 3, 7)), "pptx");
            check("pdf_ok".equals(OfficeAnnotations.createPdfAnchorJson(4, "[[1,2,3,4]]", "q")), "pdf");
            check("insert_ok".equals(OfficeAnnotations.insertAnnotationJson("{}", "{}")), "insert");
            check("update_ok".equals(OfficeAnnotations.updateAnnotationBodyJson("{}", "a1", "hi", "t")), "update");
            check("reply_ok".equals(OfficeAnnotations.replyToAnnotationJson("{}", "a1", "{}")), "reply");
            check("status_ok".equals(OfficeAnnotations.setAnnotationStatusJson("{}", "a1", "resolved", "t")), "status");
            check("delete_ok".equals(OfficeAnnotations.softDeleteAnnotationJson("{}", "a1", "t")), "delete");
            check("relocate_ok".equals(OfficeAnnotations.relocateAnnotationsJson("/d", "{}")), "relocate");
            check(calls.size() == 12, "all 12 bridge calls recorded, got " + calls.size());
        } finally {
            OfficeAnnotations.resetBridgeForTests();
        }
        System.out.println("OfficeAnnotationsChecks passed: " + checks);
    }
}
