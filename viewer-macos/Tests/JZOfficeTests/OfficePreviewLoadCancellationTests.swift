import Testing
import Foundation
@testable import JZOffice

/// 手动控制解析何时返回，避免依赖真实文档解析速度的竞态。
private final class LoadGate: @unchecked Sendable {
    private let lock = NSLock()
    private var continuation: CheckedContinuation<OfficeDocument, Error>?
    private var pendingResult: Result<OfficeDocument, Error>?

    func wait() async throws -> OfficeDocument {
        try await withCheckedThrowingContinuation { continuation in
            lock.lock()
            if let result = pendingResult {
                pendingResult = nil
                lock.unlock()
                continuation.resume(with: result)
            } else {
                self.continuation = continuation
                lock.unlock()
            }
        }
    }

    func resume(with document: OfficeDocument) {
        let result = Result<OfficeDocument, Error>.success(document)
        lock.lock()
        if let continuation {
            self.continuation = nil
            lock.unlock()
            continuation.resume(with: result)
        } else {
            pendingResult = result
            lock.unlock()
        }
    }
}

@Suite("OfficePreviewView 加载取消与过期结果")
@MainActor
struct OfficePreviewLoadCancellationTests {

    private func samplePath(_ name: String) -> URL {
        let testFile = URL(fileURLWithPath: #filePath)
        let repoRoot = testFile
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        return repoRoot.appendingPathComponent("demo/src/main/assets/samples/\(name)")
    }

    private func waitUntil(
        timeout: Duration = .seconds(3),
        _ condition: @escaping @MainActor () -> Bool
    ) async -> Bool {
        let deadline = ContinuousClock.now + timeout
        while ContinuousClock.now < deadline {
            if condition() { return true }
            try? await Task.sleep(for: .milliseconds(2))
        }
        return condition()
    }

    @Test("取消加载后迟到的解析结果不会发布到 controller")
    func cancelledLoadDoesNotPublishParsedDocument() async throws {
        let url = samplePath("sample.docx")
        let parsed = try NativeCore.parseDocument(at: url.path)
        let controller = OfficePreviewController()
        let view = OfficePreviewView(fileURL: url, controller: controller)
        let gate = LoadGate()

        let loadTask = Task {
            await view.loadDocument(from: url) { _ in try await gate.wait() }
        }
        #expect(await waitUntil { controller.currentFilePath == url.path })
        loadTask.cancel()
        gate.resume(with: parsed)
        await loadTask.value

        #expect(controller.document == nil)
        #expect(controller.metadata == nil)
        #expect(controller.imageLoader == nil)
    }

    @Test("先后两个加载同时进行时，过期结果不会覆盖较新的文档")
    func staleLoadDoesNotOverwriteNewerDocument() async throws {
        let firstURL = samplePath("sample.docx")
        let secondURL = samplePath("sample.xlsx")
        let firstDocument = try NativeCore.parseDocument(at: firstURL.path)
        let secondDocument = try NativeCore.parseDocument(at: secondURL.path)
        let controller = OfficePreviewController()
        let firstView = OfficePreviewView(fileURL: firstURL, controller: controller)
        let secondView = OfficePreviewView(fileURL: secondURL, controller: controller)
        let firstGate = LoadGate()
        let secondGate = LoadGate()

        let firstLoad = Task {
            await firstView.loadDocument(from: firstURL) { _ in try await firstGate.wait() }
        }
        #expect(await waitUntil { controller.currentFilePath == firstURL.path })
        let secondLoad = Task {
            await secondView.loadDocument(from: secondURL) { _ in try await secondGate.wait() }
        }
        #expect(await waitUntil { controller.currentFilePath == secondURL.path })

        secondGate.resume(with: secondDocument)
        await secondLoad.value
        firstGate.resume(with: firstDocument)
        await firstLoad.value

        #expect(controller.currentFilePath == secondURL.path)
        #expect(controller.metadata?.format == .xlsx)
        #expect(controller.document?.kind == .xlsx)
    }
}
