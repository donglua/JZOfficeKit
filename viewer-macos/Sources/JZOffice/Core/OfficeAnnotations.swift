import Foundation
import CJZOffice

/// 批注类型：高亮或文字批注。
public enum OfficeAnnotationKind: String, Codable, Equatable, Sendable {
    case highlight
    case comment
}

/// 批注处理状态。
public enum OfficeAnnotationStatus: String, Codable, Equatable, Sendable {
    case open
    case resolved
}

/// DOCX 文本区域。
public enum OfficeAnchorRegion: String, Codable, Equatable, Sendable {
    case header
    case body
    case footer
}

/// 批注锚点重定位结果状态。
public enum OfficeRelocationStatus: String, Codable, Equatable, Sendable {
    case located
    case orphaned
}

/// 与 core `StructuredLocator` 对齐的语义定位。
public struct OfficeStructuredLocator: Codable, Equatable, Sendable {
    public var pageIndex: Int
    public var elementIndex: Int
    public var region: OfficeAnchorRegion?
    public var blockIndex: Int?
    public var paragraphIndex: Int
    public var row: Int?
    public var column: Int?

    enum CodingKeys: String, CodingKey {
        case pageIndex = "page_index"
        case elementIndex = "element_index"
        case region
        case blockIndex = "block_index"
        case paragraphIndex = "paragraph_index"
        case row
        case column
    }

    public init(
        pageIndex: Int,
        elementIndex: Int,
        region: OfficeAnchorRegion? = nil,
        blockIndex: Int? = nil,
        paragraphIndex: Int,
        row: Int? = nil,
        column: Int? = nil
    ) {
        self.pageIndex = pageIndex
        self.elementIndex = elementIndex
        self.region = region
        self.blockIndex = blockIndex
        self.paragraphIndex = paragraphIndex
        self.row = row
        self.column = column
    }

    /// 由全文检索命中构造结构化定位（DOCX 自动映射 `HEADER` / `BODY` / `FOOTER`）。
    public init(match: OfficeSearchMatch) {
        let mappedRegion: OfficeAnchorRegion?
        switch match.region {
        case "HEADER": mappedRegion = .header
        case "BODY": mappedRegion = .body
        case "FOOTER": mappedRegion = .footer
        default: mappedRegion = nil
        }
        self.init(
            pageIndex: match.pageIndex,
            elementIndex: match.elementIndex,
            region: mappedRegion,
            blockIndex: match.blockIndex,
            paragraphIndex: match.paragraphIndex,
            row: match.row,
            column: match.column
        )
    }
}

/// PDF 几何矩形（JSON 形状固定为 4 元素数组 `[x, y, width, height]`）。
public struct OfficePdfRect: Codable, Equatable, Sendable {
    public var x: Float
    public var y: Float
    public var width: Float
    public var height: Float

    public init(x: Float, y: Float, width: Float, height: Float) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }

    public init(from decoder: Decoder) throws {
        var container = try decoder.unkeyedContainer()
        let x = try container.decode(Float.self)
        let y = try container.decode(Float.self)
        let width = try container.decode(Float.self)
        let height = try container.decode(Float.self)
        guard container.isAtEnd else {
            throw DecodingError.dataCorruptedError(in: container, debugDescription: "PDF rect must have exactly 4 elements")
        }
        self.init(x: x, y: y, width: width, height: height)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.unkeyedContainer()
        try container.encode(x)
        try container.encode(y)
        try container.encode(width)
        try container.encode(height)
    }
}

/// 结构化定位扩展字段。
public struct OfficeLocatorExtension: Codable, Equatable, Sendable {
    public var partUri: String?
    public var sheetName: String?
    public var pageIndex: Int?
    public var rect: OfficePdfRect?
    public var rects: [OfficePdfRect]?

    enum CodingKeys: String, CodingKey {
        case partUri = "part_uri"
        case sheetName = "sheet_name"
        case pageIndex = "page_index"
        case rect
        case rects
    }

    public init(
        partUri: String? = nil,
        sheetName: String? = nil,
        pageIndex: Int? = nil,
        rect: OfficePdfRect? = nil,
        rects: [OfficePdfRect]? = nil
    ) {
        self.partUri = partUri
        self.sheetName = sheetName
        self.pageIndex = pageIndex
        self.rect = rect
        self.rects = rects
    }
}

/// DOCX 批注锚点。
public struct OfficeDocxAnchor: Codable, Equatable, Sendable {
    public var locator: OfficeStructuredLocator
    public var startChar: Int
    public var endChar: Int
    public var quotedText: String
    public var quoteHash: String
    public var prefix: String
    public var suffix: String
    public var ext: OfficeLocatorExtension?

    enum CodingKeys: String, CodingKey {
        case locator
        case startChar = "start_char"
        case endChar = "end_char"
        case quotedText = "quoted_text"
        case quoteHash = "quote_hash"
        case prefix
        case suffix
        case ext
    }
}

/// XLSX 批注锚点。
public struct OfficeXlsxAnchor: Codable, Equatable, Sendable {
    public var locator: OfficeStructuredLocator
    public var sheetName: String
    public var row: Int
    public var column: Int
    public var cellRef: String
    public var startChar: Int
    public var endChar: Int
    public var quotedText: String
    public var quoteHash: String
    public var prefix: String
    public var suffix: String
    public var ext: OfficeLocatorExtension?

    enum CodingKeys: String, CodingKey {
        case locator
        case sheetName = "sheet_name"
        case row
        case column
        case cellRef = "cell_ref"
        case startChar = "start_char"
        case endChar = "end_char"
        case quotedText = "quoted_text"
        case quoteHash = "quote_hash"
        case prefix
        case suffix
        case ext
    }
}

/// PPTX 批注锚点。
public struct OfficePptxAnchor: Codable, Equatable, Sendable {
    public var locator: OfficeStructuredLocator
    public var slideIndex: Int
    public var elementIndex: Int
    public var paragraphIndex: Int
    public var startChar: Int
    public var endChar: Int
    public var quotedText: String
    public var quoteHash: String
    public var prefix: String
    public var suffix: String
    public var ext: OfficeLocatorExtension?

    enum CodingKeys: String, CodingKey {
        case locator
        case slideIndex = "slide_index"
        case elementIndex = "element_index"
        case paragraphIndex = "paragraph_index"
        case startChar = "start_char"
        case endChar = "end_char"
        case quotedText = "quoted_text"
        case quoteHash = "quote_hash"
        case prefix
        case suffix
        case ext
    }
}

/// PDF 几何锚点。
public struct OfficePdfAnchor: Codable, Equatable, Sendable {
    public var pageIndex: Int
    public var rects: [OfficePdfRect]
    public var quote: String
    public var coordSpace: String
    public var origin: String
    public var unit: String
    public var baseBox: String?
    public var ext: OfficeLocatorExtension?

    enum CodingKeys: String, CodingKey {
        case pageIndex = "page_index"
        case rects
        case quote
        case coordSpace = "coord_space"
        case origin
        case unit
        case baseBox = "base_box"
        case ext
    }
}

/// 内部带 `"format"` 标签的批注锚点联合体。
public enum OfficeAnnotationAnchor: Codable, Equatable, Sendable {
    case docx(OfficeDocxAnchor)
    case xlsx(OfficeXlsxAnchor)
    case pptx(OfficePptxAnchor)
    case pdf(OfficePdfAnchor)

    private enum FormatKey: String, CodingKey {
        case format
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: FormatKey.self)
        let format = try container.decode(String.self, forKey: .format)
        let single = try decoder.singleValueContainer()
        switch format {
        case "docx": self = .docx(try single.decode(OfficeDocxAnchor.self))
        case "xlsx": self = .xlsx(try single.decode(OfficeXlsxAnchor.self))
        case "pptx": self = .pptx(try single.decode(OfficePptxAnchor.self))
        case "pdf": self = .pdf(try single.decode(OfficePdfAnchor.self))
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .format,
                in: container,
                debugDescription: "Unsupported annotation anchor format: \(format)"
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: FormatKey.self)
        switch self {
        case .docx(let anchor):
            try container.encode("docx", forKey: .format)
            try anchor.encode(to: encoder)
        case .xlsx(let anchor):
            try container.encode("xlsx", forKey: .format)
            try anchor.encode(to: encoder)
        case .pptx(let anchor):
            try container.encode("pptx", forKey: .format)
            try anchor.encode(to: encoder)
        case .pdf(let anchor):
            try container.encode("pdf", forKey: .format)
            try anchor.encode(to: encoder)
        }
    }
}

/// 批注回复。
public struct OfficeAnnotationReply: Codable, Equatable, Sendable {
    public var id: String
    public var author: String
    public var createdAt: String
    public var modifiedAt: String
    public var body: String
    public var deleted: Bool

    enum CodingKeys: String, CodingKey {
        case id
        case author
        case createdAt = "created_at"
        case modifiedAt = "modified_at"
        case body
        case deleted
    }

    public init(
        id: String,
        author: String,
        createdAt: String,
        modifiedAt: String,
        body: String,
        deleted: Bool = false
    ) {
        self.id = id
        self.author = author
        self.createdAt = createdAt
        self.modifiedAt = modifiedAt
        self.body = body
        self.deleted = deleted
    }
}

/// 单条批注。
public struct OfficeAnnotation: Codable, Equatable, Sendable {
    public var id: String
    public var author: String
    public var createdAt: String
    public var modifiedAt: String
    public var kind: OfficeAnnotationKind
    public var body: String
    public var status: OfficeAnnotationStatus
    public var deleted: Bool
    public var replies: [OfficeAnnotationReply]
    public var anchor: OfficeAnnotationAnchor?

    enum CodingKeys: String, CodingKey {
        case id
        case author
        case createdAt = "created_at"
        case modifiedAt = "modified_at"
        case kind
        case body
        case status
        case deleted
        case replies
        case anchor
    }

    public init(
        id: String,
        author: String,
        createdAt: String,
        modifiedAt: String,
        kind: OfficeAnnotationKind,
        body: String,
        status: OfficeAnnotationStatus = .open,
        deleted: Bool = false,
        replies: [OfficeAnnotationReply] = [],
        anchor: OfficeAnnotationAnchor? = nil
    ) {
        self.id = id
        self.author = author
        self.createdAt = createdAt
        self.modifiedAt = modifiedAt
        self.kind = kind
        self.body = body
        self.status = status
        self.deleted = deleted
        self.replies = replies
        self.anchor = anchor
    }

    /// 未被软删的有效回复。
    public var activeReplies: [OfficeAnnotationReply] {
        replies.filter { !$0.deleted }
    }
}

/// 批注 sidecar 文档根模型。
public struct OfficeAnnotationSidecar: Codable, Equatable, Sendable {
    public var schemaVersion: Int
    public var documentName: String?
    public var annotations: [OfficeAnnotation]

    enum CodingKeys: String, CodingKey {
        case schemaVersion = "schema_version"
        case documentName = "document_name"
        case annotations
    }

    public init(
        schemaVersion: Int = 1,
        documentName: String? = nil,
        annotations: [OfficeAnnotation] = []
    ) {
        self.schemaVersion = schemaVersion
        self.documentName = documentName
        self.annotations = annotations
    }

    /// 按状态、类型及是否包含软删记录筛选批注。
    public func activeAnnotations(
        status: OfficeAnnotationStatus? = nil,
        kind: OfficeAnnotationKind? = nil,
        includeDeleted: Bool = false
    ) -> [OfficeAnnotation] {
        annotations.filter { item in
            (includeDeleted || !item.deleted)
                && (status == nil || item.status == status)
                && (kind == nil || item.kind == kind)
        }
    }
}

/// 批量重定位逐条结果。
public struct OfficeAnnotationRelocation: Codable, Equatable, Sendable {
    public let id: String
    public let status: OfficeRelocationStatus
    public let anchor: OfficeAnnotationAnchor?
}

/// macOS 批注封装（底层全部经由 C-ABI 委托 `jz-office-core` 单一真源校验）。
public enum OfficeAnnotations {

    // MARK: - Sidecar 读写

    /// 同步加载 sidecar JSON 文件；文件不存在时返回空 sidecar。
    public static func loadSidecar(at path: String) throws -> OfficeAnnotationSidecar {
        guard !path.isEmpty else {
            throw OfficeError.invalidArguments("Sidecar path cannot be empty")
        }
        let json = try callC {
            path.withCString { jz_office_annotation_sidecar_load($0) }
        }
        return try decode(OfficeAnnotationSidecar.self, from: json, label: "sidecar")
    }

    /// 异步加载 sidecar JSON 文件。
    public static func loadSidecarAsync(at path: String) async throws -> OfficeAnnotationSidecar {
        try await Task.detached(priority: .userInitiated) {
            try loadSidecar(at: path)
        }.value
    }

    /// 同步保存 sidecar JSON 文件。
    public static func saveSidecar(_ sidecar: OfficeAnnotationSidecar, to path: String) throws {
        guard !path.isEmpty else {
            throw OfficeError.invalidArguments("Sidecar path cannot be empty")
        }
        let json = try encode(sidecar, label: "sidecar")
        _ = try callC {
            path.withCString { cPath in
                json.withCString { cJson in
                    jz_office_annotation_sidecar_save(cPath, cJson)
                }
            }
        }
    }

    /// 异步保存 sidecar JSON 文件。
    public static func saveSidecarAsync(_ sidecar: OfficeAnnotationSidecar, to path: String) async throws {
        try await Task.detached(priority: .userInitiated) {
            try saveSidecar(sidecar, to: path)
        }.value
    }

    // MARK: - 锚点捕获与构造

    /// 同步捕获 DOCX 文本选区锚点。
    public static func captureDocxAnchor(
        at path: String,
        locator: OfficeStructuredLocator,
        startChar: UInt32,
        endChar: UInt32
    ) throws -> OfficeAnnotationAnchor {
        try captureTextAnchor(at: path, locator: locator, startChar: startChar, endChar: endChar) {
            jz_office_annotation_capture_docx($0, $1, $2, $3)
        }
    }

    /// 异步捕获 DOCX 文本选区锚点。
    public static func captureDocxAnchorAsync(
        at path: String,
        locator: OfficeStructuredLocator,
        startChar: UInt32,
        endChar: UInt32
    ) async throws -> OfficeAnnotationAnchor {
        try await Task.detached(priority: .userInitiated) {
            try captureDocxAnchor(at: path, locator: locator, startChar: startChar, endChar: endChar)
        }.value
    }

    /// 同步捕获 XLSX 单元格文本选区锚点。
    public static func captureXlsxAnchor(
        at path: String,
        locator: OfficeStructuredLocator,
        startChar: UInt32,
        endChar: UInt32
    ) throws -> OfficeAnnotationAnchor {
        try captureTextAnchor(at: path, locator: locator, startChar: startChar, endChar: endChar) {
            jz_office_annotation_capture_xlsx($0, $1, $2, $3)
        }
    }

    /// 异步捕获 XLSX 单元格文本选区锚点。
    public static func captureXlsxAnchorAsync(
        at path: String,
        locator: OfficeStructuredLocator,
        startChar: UInt32,
        endChar: UInt32
    ) async throws -> OfficeAnnotationAnchor {
        try await Task.detached(priority: .userInitiated) {
            try captureXlsxAnchor(at: path, locator: locator, startChar: startChar, endChar: endChar)
        }.value
    }

    /// 同步捕获 PPTX 幻灯片文本选区锚点。
    public static func capturePptxAnchor(
        at path: String,
        locator: OfficeStructuredLocator,
        startChar: UInt32,
        endChar: UInt32
    ) throws -> OfficeAnnotationAnchor {
        try captureTextAnchor(at: path, locator: locator, startChar: startChar, endChar: endChar) {
            jz_office_annotation_capture_pptx($0, $1, $2, $3)
        }
    }

    /// 异步捕获 PPTX 幻灯片文本选区锚点。
    public static func capturePptxAnchorAsync(
        at path: String,
        locator: OfficeStructuredLocator,
        startChar: UInt32,
        endChar: UInt32
    ) async throws -> OfficeAnnotationAnchor {
        try await Task.detached(priority: .userInitiated) {
            try capturePptxAnchor(at: path, locator: locator, startChar: startChar, endChar: endChar)
        }.value
    }

    /// 构造 PDF 几何选区锚点。
    public static func makePdfAnchor(
        pageIndex: UInt32,
        rects: [OfficePdfRect],
        quote: String
    ) throws -> OfficeAnnotationAnchor {
        let rectsJson = try encode(rects, label: "PDF rects")
        let json = try callC {
            rectsJson.withCString { cRects in
                quote.withCString { cQuote in
                    jz_office_annotation_pdf_anchor(pageIndex, cRects, cQuote)
                }
            }
        }
        return try decode(OfficeAnnotationAnchor.self, from: json, label: "PDF anchor")
    }

    // MARK: - 批注管理（经 core 校验并返回新 sidecar）

    /// 插入新批注并返回更新后的 sidecar。
    public static func insert(
        _ annotation: OfficeAnnotation,
        into sidecar: OfficeAnnotationSidecar
    ) throws -> OfficeAnnotationSidecar {
        let sidecarJson = try encode(sidecar, label: "sidecar")
        let annotationJson = try encode(annotation, label: "annotation")
        let resultJson = try callC {
            sidecarJson.withCString { cSidecar in
                annotationJson.withCString { cAnnotation in
                    jz_office_annotation_insert(cSidecar, cAnnotation)
                }
            }
        }
        return try decode(OfficeAnnotationSidecar.self, from: resultJson, label: "sidecar")
    }

    /// 更新指定批注的正文与修改时间并返回更新后的 sidecar。
    public static func updateBody(
        in sidecar: OfficeAnnotationSidecar,
        id: String,
        body: String,
        modifiedAt: String
    ) throws -> OfficeAnnotationSidecar {
        guard !id.isEmpty else {
            throw OfficeError.invalidArguments("Annotation id cannot be empty")
        }
        let sidecarJson = try encode(sidecar, label: "sidecar")
        let resultJson = try callC {
            sidecarJson.withCString { cSidecar in
                id.withCString { cId in
                    body.withCString { cBody in
                        modifiedAt.withCString { cModified in
                            jz_office_annotation_update_body(cSidecar, cId, cBody, cModified)
                        }
                    }
                }
            }
        }
        return try decode(OfficeAnnotationSidecar.self, from: resultJson, label: "sidecar")
    }

    /// 向指定批注追加回复并返回更新后的 sidecar。
    public static func reply(
        to id: String,
        in sidecar: OfficeAnnotationSidecar,
        reply: OfficeAnnotationReply
    ) throws -> OfficeAnnotationSidecar {
        guard !id.isEmpty else {
            throw OfficeError.invalidArguments("Annotation id cannot be empty")
        }
        let sidecarJson = try encode(sidecar, label: "sidecar")
        let replyJson = try encode(reply, label: "reply")
        let resultJson = try callC {
            sidecarJson.withCString { cSidecar in
                id.withCString { cId in
                    replyJson.withCString { cReply in
                        jz_office_annotation_reply(cSidecar, cId, cReply)
                    }
                }
            }
        }
        return try decode(OfficeAnnotationSidecar.self, from: resultJson, label: "sidecar")
    }

    /// 更新指定批注的处理状态并返回更新后的 sidecar。
    public static func setStatus(
        in sidecar: OfficeAnnotationSidecar,
        id: String,
        status: OfficeAnnotationStatus,
        modifiedAt: String
    ) throws -> OfficeAnnotationSidecar {
        guard !id.isEmpty else {
            throw OfficeError.invalidArguments("Annotation id cannot be empty")
        }
        let sidecarJson = try encode(sidecar, label: "sidecar")
        let resultJson = try callC {
            sidecarJson.withCString { cSidecar in
                id.withCString { cId in
                    status.rawValue.withCString { cStatus in
                        modifiedAt.withCString { cModified in
                            jz_office_annotation_set_status(cSidecar, cId, cStatus, cModified)
                        }
                    }
                }
            }
        }
        return try decode(OfficeAnnotationSidecar.self, from: resultJson, label: "sidecar")
    }

    /// 软删除指定批注并返回更新后的 sidecar。
    public static func softDelete(
        in sidecar: OfficeAnnotationSidecar,
        id: String,
        modifiedAt: String
    ) throws -> OfficeAnnotationSidecar {
        guard !id.isEmpty else {
            throw OfficeError.invalidArguments("Annotation id cannot be empty")
        }
        let sidecarJson = try encode(sidecar, label: "sidecar")
        let resultJson = try callC {
            sidecarJson.withCString { cSidecar in
                id.withCString { cId in
                    modifiedAt.withCString { cModified in
                        jz_office_annotation_soft_delete(cSidecar, cId, cModified)
                    }
                }
            }
        }
        return try decode(OfficeAnnotationSidecar.self, from: resultJson, label: "sidecar")
    }

    // MARK: - 批量重定位

    /// 同步针对目标文档执行批注锚点批量重定位。
    public static func relocate(
        _ sidecar: OfficeAnnotationSidecar,
        against path: String
    ) throws -> [OfficeAnnotationRelocation] {
        guard !path.isEmpty else {
            throw OfficeError.invalidArguments("Document path cannot be empty")
        }
        let sidecarJson = try encode(sidecar, label: "sidecar")
        let resultJson = try callC {
            path.withCString { cPath in
                sidecarJson.withCString { cSidecar in
                    jz_office_annotations_relocate(cPath, cSidecar)
                }
            }
        }
        return try decode([OfficeAnnotationRelocation].self, from: resultJson, label: "relocation results")
    }

    /// 异步针对目标文档执行批注锚点批量重定位。
    public static func relocateAsync(
        _ sidecar: OfficeAnnotationSidecar,
        against path: String
    ) async throws -> [OfficeAnnotationRelocation] {
        try await Task.detached(priority: .userInitiated) {
            try relocate(sidecar, against: path)
        }.value
    }

    // MARK: - 私有辅助

    private static func captureTextAnchor(
        at path: String,
        locator: OfficeStructuredLocator,
        startChar: UInt32,
        endChar: UInt32,
        _ call: (UnsafePointer<CChar>, UnsafePointer<CChar>, UInt32, UInt32) -> JZStringResult
    ) throws -> OfficeAnnotationAnchor {
        guard !path.isEmpty else {
            throw OfficeError.invalidArguments("Document path cannot be empty")
        }
        let locatorJson = try encode(locator, label: "locator")
        let resultJson = try callC {
            path.withCString { cPath in
                locatorJson.withCString { cLocator in
                    call(cPath, cLocator, startChar, endChar)
                }
            }
        }
        return try decode(OfficeAnnotationAnchor.self, from: resultJson, label: "anchor")
    }

    private static func callC(_ body: () -> JZStringResult) throws -> String {
        let result = body()
        defer {
            if let dataPtr = result.data {
                jz_office_free_string(dataPtr)
            }
            if let errPtr = result.error {
                jz_office_free_string(errPtr)
            }
        }
        if let errPtr = result.error {
            throw OfficeError.annotationFailed(String(cString: errPtr))
        }
        guard let dataPtr = result.data else {
            throw OfficeError.annotationFailed("Empty annotation output")
        }
        return String(cString: dataPtr)
    }

    private static func encode<T: Encodable>(_ value: T, label: String) throws -> String {
        do {
            let data = try JSONEncoder().encode(value)
            guard let text = String(data: data, encoding: .utf8) else {
                throw OfficeError.annotationFailed("Failed to encode \(label) as UTF-8")
            }
            return text
        } catch let error as OfficeError {
            throw error
        } catch {
            throw OfficeError.annotationFailed("Failed to encode \(label): \(error.localizedDescription)")
        }
    }

    private static func decode<T: Decodable>(_ type: T.Type, from json: String, label: String) throws -> T {
        guard let data = json.data(using: .utf8) else {
            throw OfficeError.annotationFailed("Invalid UTF-8 \(label) JSON")
        }
        do {
            return try JSONDecoder().decode(type, from: data)
        } catch {
            throw OfficeError.annotationFailed("Failed to decode \(label): \(error.localizedDescription)")
        }
    }
}
