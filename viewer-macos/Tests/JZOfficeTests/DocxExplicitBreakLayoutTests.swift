import Testing
import Foundation
import CoreGraphics
import CoreText
import AppKit
@testable import JZOffice

/// `<w:br/>` 显式换行段落的排版回归测试。
///
/// core 会把段内 `<w:br/>` 转成独立的 `"\n"` Run：带灰色底纹、等宽 9pt、
/// 混排中文注释行的代码块段落正是这种形态（一个段落 = 多行代码）。
/// 这类段落必须逐行断行、逐行按本行字体度量取行高，且以显式换行结尾的行
/// 不得被两端对齐（alignment == 3）拉伸——否则注释会被推到行尾、
/// 短行字形飞到行首行尾两端，相邻行字形互相侵入。
struct DocxExplicitBreakLayoutTests {

    // MARK: - 合成夹具（内容为虚构示例，不对应任何真实文档）

    private static let codeLineTexts: [String] = [
        "// 示例注释文本",
        "DemoCenter.setReadyCallback(flag -> {",
        "    if (flag) { // 行尾注释",
        "        doWork();",
        "    }",
        "});",
        "DemoCenter.config(appContext);",
    ]

    /// 构造与真实代码块同构的段落：底纹 + 两端对齐 + Consolas 9pt，
    /// 行间以独立的 "\n" Run 分隔，注释行为 ASCII 与中文混排 Run。
    private func makeCodeParagraph() -> OfficeParagraph {
        let mono = "Consolas"
        let cjk = "Calibri"
        let color: UInt32 = 0xff202124
        func run(_ text: String, _ face: String) -> OfficeRun {
            OfficeRun(text: text, fontFace: face, size: 9, color: color)
        }
        let br = run("\n", mono)
        let runs: [OfficeRun] = [
            run("// ", mono), run("示例注释文本", cjk), br,
            run("DemoCenter.setReadyCallback(flag -> {", mono), br,
            run("    if (flag) { // ", mono), run("行尾注释", cjk), br,
            run("        doWork();", mono), br,
            run("    }", mono), br,
            run("});", mono), br,
            run("DemoCenter.config(appContext);", mono),
        ]
        return OfficeParagraph(
            runs: runs,
            alignment: 3,
            after: 6,
            lineSpacingRule: .auto,
            lineSpacing: 1.0,
            background: 0xfff5f5f5
        )
    }

    private func fullText(of para: OfficeParagraph) -> NSString {
        (para.bullet + para.runs.map(\.text).joined()) as NSString
    }

    private func lineText(of para: OfficeParagraph, line: CGElementDrawer.LaidOutLine) -> String {
        let raw = fullText(of: para).substring(with: line.localCharRange)
        return raw.hasSuffix("\n") ? String(raw.dropLast()) : raw
    }

    // MARK: - 断行与行高

    @Test("br 分隔的段落逐行断行且每行按本行度量取行高")
    func explicitBreakLinesAreSplitAndMeasured() throws {
        let para = makeCodeParagraph()
        let lines = CGElementDrawer.layoutParagraphs([para], availableWidth: 500, wrap: true)
        #expect(lines.count == Self.codeLineTexts.count)
        for (line, expected) in zip(lines, Self.codeLineTexts) {
            #expect(lineText(of: para, line: line) == expected)
            // 9pt 文本的单行高度不得小于字体的 ascent+descent 量级（约 10pt），
            // 更不能被压成远小于字号的高度导致相邻行重叠。
            #expect(line.height >= 9.0)
        }
        // 字符范围必须首尾相接、无缝覆盖整段（'\n' 计入其终止行），不得丢字或重叠
        var cursor = 0
        for line in lines {
            #expect(line.localCharRange.location == cursor)
            cursor += line.localCharRange.length
        }
        #expect(cursor == fullText(of: para).length)
        // 段落总高 = 各行高之和 + 段后距
        let measured = CGElementDrawer.measureParagraphsHeight([para], availableWidth: 500, wrap: true)
        #expect(measured >= CGFloat(Self.codeLineTexts.count) * 10.0)
    }

    @Test("连续 br 形成空行且不吞掉后续行")
    func consecutiveBreaksProduceEmptyLine() throws {
        let color: UInt32 = 0xff202124
        func run(_ text: String) -> OfficeRun {
            OfficeRun(text: text, fontFace: "Consolas", size: 9, color: color)
        }
        let para = OfficeParagraph(
            runs: [run("first();"), run("\n"), run("\n"), run("second();")],
            alignment: 0
        )
        let lines = CGElementDrawer.layoutParagraphs([para], availableWidth: 500, wrap: true)
        #expect(lines.count == 3)
        #expect(lines.map { lineText(of: para, line: $0) } == ["first();", "", "second();"])
        for line in lines {
            #expect(line.height >= 9.0)
        }
    }

    // MARK: - 离屏渲染（像素级）

    /// 把单个 TEXT 块离屏渲染为 RGBA 字节阵（带与正式渲染一致的左上角坐标翻转）。
    private func renderBlock(
        paragraphs: [OfficeParagraph],
        width: CGFloat,
        height: CGFloat,
        scale: CGFloat
    ) -> (bytes: [UInt8], pixelWidth: Int, pixelHeight: Int) {
        let element = OfficeElement(
            type: .text,
            x: 0,
            y: 0,
            width: width,
            height: height,
            padding: 0,
            paragraphs: paragraphs
        )
        let pixelWidth = Int((width * scale).rounded())
        let pixelHeight = Int((height * scale).rounded())
        var bytes = [UInt8](repeating: 255, count: pixelWidth * pixelHeight * 4)
        let colorSpace = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
        let ctx = CGContext(
            data: &bytes,
            width: pixelWidth,
            height: pixelHeight,
            bitsPerComponent: 8,
            bytesPerRow: pixelWidth * 4,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )!
        ctx.translateBy(x: 0, y: CGFloat(pixelHeight))
        ctx.scaleBy(x: scale, y: -scale)
        CGElementDrawer.drawElement(in: ctx, element: element, images: [:])
        ctx.flush()
        return (bytes, pixelWidth, pixelHeight)
    }

    /// 文本像素判据：正文色 0x202124 的红通道约 32；底纹 0xF5F5F5 约 245、白底 255 均不计。
    private func isTextPixel(_ bytes: [UInt8], pixelWidth: Int, x: Int, y: Int) -> Bool {
        bytes[(y * pixelWidth + x) * 4] < 150
    }

    @Test("br 结尾的行不被两端对齐拉伸到行尾")
    func explicitBreakLinesAreNotJustified() throws {
        let para = makeCodeParagraph()
        let totalH = CGElementDrawer.measureParagraphsHeight([para], availableWidth: 500, wrap: true)
        let (bytes, pixelWidth, pixelHeight) = renderBlock(
            paragraphs: [para], width: 500, height: ceil(totalH), scale: 2
        )
        // 夹具中最长的行约 200pt，远未及 500pt 宽的 80%（400pt）：
        // 渲染结果中 x >= 400pt 的区域不得出现任何文本像素。
        let stripStart = Int(400.0 * 2)
        var stripTextPixels = 0
        var leftTextPixels = 0
        for y in 0..<pixelHeight {
            for x in 0..<pixelWidth where isTextPixel(bytes, pixelWidth: pixelWidth, x: x, y: y) {
                if x >= stripStart { stripTextPixels += 1 } else { leftTextPixels += 1 }
            }
        }
        #expect(leftTextPixels > 0)
        #expect(stripTextPixels == 0)
    }

    @Test("br 分隔的各行字形带互不重叠")
    func explicitBreakGlyphBandsDoNotOverlap() throws {
        let para = makeCodeParagraph()
        let totalH = CGElementDrawer.measureParagraphsHeight([para], availableWidth: 500, wrap: true)
        let (bytes, pixelWidth, pixelHeight) = renderBlock(
            paragraphs: [para], width: 500, height: ceil(totalH), scale: 2
        )

        // ===== DIAG BEGIN（临时诊断，定位字形带合并原因后删除；run 52029542887 的 macOS job 已跑起来并复现失败，但 GitHub 每 step 只记录前 10 条 workflow command 注解，后段的带明细/行剖面被截断；本次改为先攒齐、按优先级冲刷，并新增逐行有无文本像素的位图串） =====
        func f2(_ v: CGFloat) -> String { String(format: "%.2f", Double(v)) }
        // 诊断先攒进缓冲区（print 照常打日志），扫描出带后由 diagFlush 按优先级以 workflow command 形式冲刷进 check-run annotations（日志下载需管理员权限，annotations 可公开读取）
        var diagBuffer: [String] = []
        func diag(_ msg: String) {
            print("DIAG \(msg)")
            diagBuffer.append(msg)
        }
        func diagFlush() {
            let priority: (String) -> Int = { msg in
                if msg.hasPrefix("band[") { return 0 }
                if msg.hasPrefix("rowHasText") { return 1 }
                if msg.hasPrefix("line[5]") || msg.hasPrefix("line[6]") { return 2 }
                if msg.hasPrefix("inkgap") { return 3 }
                return 4
            }
            let ordered = diagBuffer.enumerated()
                .sorted { (priority($0.element), $0.offset) < (priority($1.element), $1.offset) }
                .map(\.element)
            for msg in ordered.prefix(10) { print("::notice::DIAG \(msg)") }
        }
        diag("os=\(ProcessInfo.processInfo.operatingSystemVersionString)")
        let families = NSFontManager.shared.availableFontFamilies
        diag("families: Consolas installed=\(families.contains("Consolas")) Calibri installed=\(families.contains("Calibri")) total=\(families.count)")
        for face in ["Consolas", "Calibri"] {
            let font = CGElementDrawer.resolveNSFont(face: face, size: 9, bold: false, italic: false)
            diag("font face=\(face) -> name=\(font.fontName) family=\(font.familyName ?? "?") asc=\(f2(font.ascender)) desc=\(f2(font.descender)) leading=\(f2(font.leading)) capH=\(f2(font.capHeight)) xH=\(f2(font.xHeight))")
        }
        let diagLines = CGElementDrawer.layoutParagraphs([para], availableWidth: 500, wrap: true)
        diag("totalH=\(f2(totalH)) pixelW=\(pixelWidth) pixelH=\(pixelHeight) lines=\(diagLines.count)")
        // 按 drawLaidOutLines 的推进方式复现每行理论行框与字形墨迹框（pt，元素左上原点）
        var curY: CGFloat = 0
        var inkBoxes: [(top: CGFloat, bottom: CGFloat)] = []
        for (i, line) in diagLines.enumerated() {
            curY += line.before
            let lineTop = curY
            let pad = max(0, (line.height - (line.ascent + line.descent)) / 2.0)
            let baseline = lineTop + line.ascent + pad
            let gb = CTLineGetBoundsWithOptions(line.ctLine, CTLineBoundsOptions.useGlyphPathBounds)
            let inkTop = baseline - gb.maxY
            let inkBottom = baseline - gb.minY
            inkBoxes.append((inkTop, inkBottom))
            diag("line[\(i)] text=\(lineText(of: para, line: line)) range=\(line.localCharRange.location)+\(line.localCharRange.length) asc=\(f2(line.ascent)) desc=\(f2(line.descent)) h=\(f2(line.height)) before=\(f2(line.before)) after=\(f2(line.after)) lineTop=\(f2(lineTop)) baseline=\(f2(baseline)) glyphBounds(y=\(f2(gb.origin.y)),h=\(f2(gb.height))) inkTop=\(f2(inkTop))pt/\(f2(inkTop * 2))px inkBottom=\(f2(inkBottom))pt/\(f2(inkBottom * 2))px inkH=\(f2(inkBottom - inkTop))pt")
            curY += line.height + line.after
        }
        for i in 0..<(inkBoxes.count - 1) {
            let gap = inkBoxes[i + 1].top - inkBoxes[i].bottom
            diag("inkgap[\(i)->\(i + 1)] = \(f2(gap))pt / \(f2(gap * 2))px")
        }
        // 逐像素行文本像素计数（完整行剖面）
        var rowCounts: [Int] = []
        for y in 0..<pixelHeight {
            var c = 0
            for x in 0..<pixelWidth where isTextPixel(bytes, pixelWidth: pixelWidth, x: x, y: y) { c += 1 }
            rowCounts.append(c)
        }
        var rowProfile: [String] = []
        for (y, c) in rowCounts.enumerated() { rowProfile.append("\(y):\(c)") }
        for chunkStart in stride(from: 0, to: rowProfile.count, by: 40) {
            let chunk = rowProfile[chunkStart..<min(chunkStart + 40, rowProfile.count)]
            diag("rowTextPixelCounts[\(chunkStart)...] \(chunk.joined(separator: " "))")
        }
        // 逐行有无文本像素的位图串（1=有文本像素）：一条消息看清全部带与空行间隙
        diag("rowHasText \(rowCounts.map { $0 > 0 ? "1" : "0" }.joined())")
        // ===== DIAG END =====

        // 逐行扫描含文本像素的行带；相隔 <= 2 个空行视为同一带（抗锯齿桥接）
        var bands: [(top: Int, bottom: Int)] = []
        var y = 0
        while y < pixelHeight {
            let rowHasText = (0..<pixelWidth).contains { isTextPixel(bytes, pixelWidth: pixelWidth, x: $0, y: y) }
            if rowHasText {
                var bottom = y
                var gap = 0
                var probe = y + 1
                while probe < pixelHeight {
                    let has = (0..<pixelWidth).contains { isTextPixel(bytes, pixelWidth: pixelWidth, x: $0, y: probe) }
                    if has {
                        bottom = probe
                        gap = 0
                    } else {
                        gap += 1
                        if gap > 2 { break }
                    }
                    probe += 1
                }
                bands.append((y, bottom))
                y = bottom + 1
            } else {
                y += 1
            }
        }
        // DIAG：检出带明细（px 与 pt）
        for (i, band) in bands.enumerated() {
            let hPx = band.bottom - band.top + 1
            diag("band[\(i)] top=\(band.top)px/\(f2(CGFloat(band.top) / 2))pt bottom=\(band.bottom)px height=\(hPx)px/\(f2(CGFloat(hPx) / 2))pt")
            if i + 1 < bands.count {
                diag("bandgap[\(i)->\(i + 1)] emptyRows=\(bands[i + 1].top - band.bottom - 1)px")
            }
        }
        diagFlush()
        #expect(bands.count == Self.codeLineTexts.count)
        // 2x 缩放下单行字形带约 20~24px；两行字形叠进同一带会接近翻倍
        for band in bands {
            #expect(band.bottom - band.top + 1 <= 34)
        }
    }

    // MARK: - 普通折行路径回归护栏

    @Test("两端对齐段落中由宽度折出的行仍被拉伸至行宽")
    func wrappedLinesRemainJustified() throws {
        let text = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega"
        let para = OfficeParagraph(
            runs: [OfficeRun(text: text, fontFace: "Calibri", size: 12, color: 0xff202124)],
            alignment: 3
        )
        let lines = CGElementDrawer.layoutParagraphs([para], availableWidth: 200, wrap: true)
        #expect(lines.count >= 3)
        let totalH = CGElementDrawer.measureParagraphsHeight([para], availableWidth: 200, wrap: true)
        let (bytes, pixelWidth, pixelHeight) = renderBlock(
            paragraphs: [para], width: 200, height: ceil(totalH), scale: 1
        )
        // 被宽度折出且两端对齐的首行应被拉伸至接近行宽：右缘 175~200pt 区间应有文本像素
        var rightEdgePixels = 0
        for y in 0..<pixelHeight {
            for x in 175..<pixelWidth where isTextPixel(bytes, pixelWidth: pixelWidth, x: x, y: y) {
                rightEdgePixels += 1
            }
        }
        #expect(rightEdgePixels > 0)
    }

    @Test("混排字号的折行段落逐行取本行最大字号行高")
    func wrappedMixedSizeLinesUsePerLineMetrics() throws {
        let small = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor "
        let para = OfficeParagraph(
            runs: [
                OfficeRun(text: small, fontFace: "Calibri", size: 9, color: 0xff202124),
                OfficeRun(text: "BIGWORD ", fontFace: "Calibri", size: 18, color: 0xff202124),
                OfficeRun(text: small, fontFace: "Calibri", size: 9, color: 0xff202124),
            ],
            alignment: 0
        )
        let lines = CGElementDrawer.layoutParagraphs([para], availableWidth: 220, wrap: true)
        #expect(lines.count >= 3)
        for line in lines {
            #expect(line.height >= 9.0)
        }
        // 含 18pt 文本的行必须按 18pt 的度量取高（约 20pt 以上），不得按首个 Run 的 9pt 计算
        #expect(lines.map(\.height).max() ?? 0 >= 19.0)
    }
}
