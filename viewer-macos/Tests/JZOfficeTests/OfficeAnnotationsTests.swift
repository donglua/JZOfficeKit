import Testing
import Foundation
@testable import JZOffice

@Suite("OfficeAnnotations Swift 封装")
struct OfficeAnnotationsTests {

    private func sampleURL(_ name: String) -> URL {
        URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("demo/src/main/assets/samples/\(name)")
    }

    private func makeTempDir() throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("jz-office-swift-ann-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func firstNonEmptyDocxTarget(at path: String) throws -> (OfficeStructuredLocator, UInt32, UInt32, String) {
        let doc = try NativeCore.parseDocument(at: path)
        for (blockIndex, block) in doc.blocks.enumerated() {
            for (paragraphIndex, paragraph) in block.paragraphs.enumerated() {
                let text = paragraph.runs.map(\.text).joined()
                let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
                if trimmed.utf16.count >= 4 {
                    let hits = try NativeCore.searchDocument(at: path, query: trimmed)
                    if let hit = hits.first(where: { $0.region != nil && $0.blockIndex != nil }) {
                        return (OfficeStructuredLocator(match: hit), UInt32(hit.startChar), UInt32(hit.endChar), trimmed)
                    }
                    let locator = OfficeStructuredLocator(
                        pageIndex: 0,
                        elementIndex: blockIndex,
                        region: .body,
                        blockIndex: blockIndex,
                        paragraphIndex: paragraphIndex
                    )
                    return (locator, 0, UInt32(min(4, text.utf16.count)), String(text.prefix(4)))
                }
            }
        }
        throw OfficeError.annotationFailed("未在 sample.docx 中找到可用段落")
    }

    private func firstXlsxHit(at path: String) throws -> OfficeSearchMatch {
        let doc = try NativeCore.parseDocument(at: path)
        for sheet in doc.sheets {
            for cell in sheet.cells {
                let trimmed = cell.text.trimmingCharacters(in: .whitespacesAndNewlines)
                if trimmed.utf16.count >= 2,
                   let hit = try NativeCore.searchDocument(at: path, query: trimmed).first(where: { $0.row != nil && $0.column != nil }) {
                    return hit
                }
            }
        }
        throw OfficeError.annotationFailed("未在 sample.xlsx 中找到可用单元格")
    }

    private func firstPptxHit(at path: String) throws -> OfficeSearchMatch {
        let doc = try NativeCore.parseDocument(at: path)
        for page in doc.pages {
            for element in page.elements {
                for paragraph in element.paragraphs {
                    let trimmed = paragraph.runs.map(\.text).joined().trimmingCharacters(in: .whitespacesAndNewlines)
                    if trimmed.utf16.count >= 2,
                       let hit = try NativeCore.searchDocument(at: path, query: trimmed).first {
                        return hit
                    }
                }
            }
        }
        throw OfficeError.annotationFailed("未在 sample.pptx 中找到可用段落")
    }

    @Test("loadSidecar 在文件不存在时返回空 sidecar 并支持保存往返")
    func loadMissingAndSaveRoundTrip() throws {
        let dir = try makeTempDir()
        defer { try? FileManager.default.removeItem(at: dir) }
        let sidecarPath = dir.appendingPathComponent("missing.jzann.json").path

        let empty = try OfficeAnnotations.loadSidecar(at: sidecarPath)
        #expect(empty.schemaVersion == 1)
        #expect(empty.annotations.isEmpty)

        try OfficeAnnotations.saveSidecar(empty, to: sidecarPath)
        let loaded = try OfficeAnnotations.loadSidecar(at: sidecarPath)
        #expect(loaded == empty)
    }

    @Test("高版本与损坏 sidecar JSON 映射为 OfficeError.annotationFailed")
    func invalidAndFutureSidecarErrors() throws {
        let dir = try makeTempDir()
        defer { try? FileManager.default.removeItem(at: dir) }

        let future = dir.appendingPathComponent("future.jzann.json")
        try #"{"schema_version":999,"annotations":[]}"#.write(to: future, atomically: true, encoding: .utf8)
        #expect(throws: OfficeError.self) {
            _ = try OfficeAnnotations.loadSidecar(at: future.path)
        }

        let corrupt = dir.appendingPathComponent("corrupt.jzann.json")
        try "{not-json".write(to: corrupt, atomically: true, encoding: .utf8)
        #expect(throws: OfficeError.self) {
            _ = try OfficeAnnotations.loadSidecar(at: corrupt.path)
        }

        #expect(throws: OfficeError.self) {
            _ = try OfficeAnnotations.loadSidecar(at: "")
        }
    }

    @Test("四种锚点捕获/构造、管理操作、筛选与重定位全链路")
    func fullLifecycleAllFormats() async throws {
        let docxPath = sampleURL("sample.docx").path
        let xlsxPath = sampleURL("sample.xlsx").path
        let pptxPath = sampleURL("sample.pptx").path

        let (docxLoc, docxStart, docxEnd, _) = try firstNonEmptyDocxTarget(at: docxPath)
        let docxAnchor = try await OfficeAnnotations.captureDocxAnchorAsync(
            at: docxPath,
            locator: docxLoc,
            startChar: docxStart,
            endChar: docxEnd
        )
        guard case .docx = docxAnchor else {
            Issue.record("预期 DOCX 锚点")
            return
        }

        let xlsxHit = try firstXlsxHit(at: xlsxPath)
        let xlsxAnchor = try await OfficeAnnotations.captureXlsxAnchorAsync(
            at: xlsxPath,
            locator: OfficeStructuredLocator(match: xlsxHit),
            startChar: UInt32(xlsxHit.startChar),
            endChar: UInt32(xlsxHit.endChar)
        )
        guard case .xlsx = xlsxAnchor else {
            Issue.record("预期 XLSX 锚点")
            return
        }

        let pptxHit = try firstPptxHit(at: pptxPath)
        let pptxAnchor = try await OfficeAnnotations.capturePptxAnchorAsync(
            at: pptxPath,
            locator: OfficeStructuredLocator(match: pptxHit),
            startChar: UInt32(pptxHit.startChar),
            endChar: UInt32(pptxHit.endChar)
        )
        guard case .pptx = pptxAnchor else {
            Issue.record("预期 PPTX 锚点")
            return
        }

        let pdfAnchor = try OfficeAnnotations.makePdfAnchor(
            pageIndex: 0,
            rects: [OfficePdfRect(x: 10, y: 20, width: 120, height: 14)],
            quote: "PDF 片段"
        )
        guard case .pdf(let pdfValue) = pdfAnchor else {
            Issue.record("预期 PDF 锚点")
            return
        }
        #expect(pdfValue.coordSpace == "pdf_user_space_unrotated")
        #expect(pdfValue.rects.count == 1)

        // Codable 往返
        let encoder = JSONEncoder()
        let decoder = JSONDecoder()
        for anchor in [docxAnchor, xlsxAnchor, pptxAnchor, pdfAnchor] {
            let roundTripped = try decoder.decode(OfficeAnnotationAnchor.self, from: encoder.encode(anchor))
            #expect(roundTripped == anchor)
        }

        // insert / updateBody / reply / setStatus / activeAnnotations / softDelete
        var sidecar = OfficeAnnotationSidecar(schemaVersion: 1, documentName: "sample.docx", annotations: [])
        let ann = OfficeAnnotation(
            id: "a1",
            author: "tester",
            createdAt: "2026-12-31T10:00:00+08:00",
            modifiedAt: "2026-12-31T10:00:00+08:00",
            kind: .comment,
            body: "初始正文",
            status: .open,
            deleted: false,
            replies: [],
            anchor: docxAnchor
        )
        sidecar = try OfficeAnnotations.insert(ann, into: sidecar)
        sidecar = try OfficeAnnotations.updateBody(in: sidecar, id: "a1", body: "更新正文", modifiedAt: "2026-12-31T10:01:00+08:00")
        let reply = OfficeAnnotationReply(
            id: "r1",
            author: "reviewer",
            createdAt: "2026-12-31T10:02:00+08:00",
            modifiedAt: "2026-12-31T10:02:00+08:00",
            body: "回复内容",
            deleted: false
        )
        sidecar = try OfficeAnnotations.reply(to: "a1", in: sidecar, reply: reply)
        sidecar = try OfficeAnnotations.setStatus(in: sidecar, id: "a1", status: .resolved, modifiedAt: "2026-12-31T10:03:00+08:00")
        #expect(sidecar.activeAnnotations(status: .resolved).count == 1)
        #expect(sidecar.activeAnnotations(status: .open).isEmpty)
        #expect(sidecar.annotations[0].body == "更新正文")
        #expect(sidecar.annotations[0].activeReplies.count == 1)

        // 重定位：匹配格式为 located，跨格式为 orphaned
        let located = try await OfficeAnnotations.relocateAsync(sidecar, against: docxPath)
        #expect(located.count == 1)
        #expect(located[0].status == .located)
        #expect(located[0].anchor != nil)

        let orphaned = try OfficeAnnotations.relocate(sidecar, against: xlsxPath)
        #expect(orphaned.count == 1)
        #expect(orphaned[0].status == .orphaned)
        #expect(orphaned[0].anchor == nil)

        sidecar = try OfficeAnnotations.softDelete(in: sidecar, id: "a1", modifiedAt: "2026-12-31T10:04:00+08:00")
        #expect(sidecar.activeAnnotations().isEmpty)
        #expect(sidecar.activeAnnotations(includeDeleted: true).count == 1)

        // 异步保存与加载
        let dir = try makeTempDir()
        defer { try? FileManager.default.removeItem(at: dir) }
        let savePath = dir.appendingPathComponent("out.jzann.json").path
        try await OfficeAnnotations.saveSidecarAsync(sidecar, to: savePath)
        let reloaded = try await OfficeAnnotations.loadSidecarAsync(at: savePath)
        #expect(reloaded == sidecar)
    }
}
