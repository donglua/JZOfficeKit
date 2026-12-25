import Foundation
import CoreGraphics
import CoreText
import AppKit

/// CoreGraphics + CoreText 统一文档元素绘制器
/// 假定输入 `CGContext` 已转换为左上角原点（Y 轴向下，与 Android Canvas 和鸿蒙 Canvas 2D 坐标系严格一致）
public enum CGElementDrawer {

    public static func argbToCGColor(_ argb: UInt32) -> CGColor? {
        let a = CGFloat((argb >> 24) & 0xff) / 255.0
        guard a > 0.001 else { return nil }
        let r = CGFloat((argb >> 16) & 0xff) / 255.0
        let g = CGFloat((argb >> 8) & 0xff) / 255.0
        let b = CGFloat(argb & 0xff) / 255.0
        return CGColor(srgbRed: r, green: g, blue: b, alpha: a)
    }

    public static func argbToNSColor(_ argb: UInt32, fallback: NSColor = .textColor) -> NSColor {
        let a = CGFloat((argb >> 24) & 0xff) / 255.0
        guard a > 0.001 else { return fallback }
        let r = CGFloat((argb >> 16) & 0xff) / 255.0
        let g = CGFloat((argb >> 8) & 0xff) / 255.0
        let b = CGFloat(argb & 0xff) / 255.0
        return NSColor(srgbRed: r, green: g, blue: b, alpha: a)
    }

    public static func drawElement(
        in ctx: CGContext,
        element: OfficeElement,
        images: [String: CGImage]
    ) {
        ctx.saveGState()
        defer { ctx.restoreGState() }

        // 1. 应用 2D 仿射变换矩阵 [a, b, c, d, e, f]
        if element.transform.count >= 6 {
            let m = element.transform
            let affine = CGAffineTransform(a: m[0], b: m[1], c: m[2], d: m[3], tx: m[4], ty: m[5])
            ctx.concatenate(affine)
        } else if element.x != 0 || element.y != 0 {
            ctx.translateBy(x: element.x, y: element.y)
        }

        let w = element.width
        let h = element.height
        let rect = CGRect(x: 0, y: 0, width: max(0, w), height: max(0, h))
        let fillColor = argbToCGColor(element.fill)
        let strokeColor = argbToCGColor(element.stroke)

        let hasImageMask = element.type == .image && !element.paths.isEmpty

        // 2. 绘制 PATH 矢量路径
        if element.type == .path && !element.paths.isEmpty {
            for p in element.paths {
                guard !p.commands.isEmpty else { continue }
                let cgPath = buildCGPath(from: p.commands)
                if p.fill {
                    if let grad = element.fillGradient, grad.colors.count >= 2 {
                        ctx.saveGState()
                        ctx.addPath(cgPath)
                        ctx.clip()
                        drawLinearGradient(in: ctx, gradient: grad)
                        ctx.restoreGState()
                    } else if let fillColor {
                        ctx.setFillColor(fillColor)
                        ctx.addPath(cgPath)
                        ctx.fillPath()
                    }
                }
                if p.stroke, let strokeColor {
                    ctx.setStrokeColor(strokeColor)
                    ctx.setLineWidth(max(0.5, element.strokeWidth))
                    // 仅对描边应用虚线，绘制后立即恢复实线，避免影响后续子路径与元素
                    ctx.setLineDash(phase: 0, lengths: element.strokeDash)
                    ctx.addPath(cgPath)
                    ctx.strokePath()
                    ctx.setLineDash(phase: 0, lengths: [])
                }
            }
        } else {
            // 3. 基础几何图形 (RECT / ELLIPSE / LINE)
            if element.type != .line {
                if let grad = element.fillGradient, grad.colors.count >= 2 {
                    ctx.saveGState()
                    if element.type == .ellipse {
                        ctx.addEllipse(in: rect)
                    } else {
                        ctx.addRect(rect)
                    }
                    ctx.clip()
                    drawLinearGradient(in: ctx, gradient: grad)
                    ctx.restoreGState()
                } else if let fillColor {
                    ctx.setFillColor(fillColor)
                    if element.type == .ellipse {
                        ctx.fillEllipse(in: rect)
                    } else {
                        ctx.fill(rect)
                    }
                }
            }

            if !hasImageMask, let strokeColor {
                ctx.setStrokeColor(strokeColor)
                ctx.setLineWidth(max(0.5, element.strokeWidth))
                // 虚线描边：先应用元素级点线序列，绘制完成后立即恢复实线
                ctx.setLineDash(phase: 0, lengths: element.strokeDash)
                if element.type == .ellipse {
                    ctx.strokeEllipse(in: rect)
                } else if element.type == .line {
                    ctx.move(to: .zero)
                    ctx.addLine(to: CGPoint(x: w, y: h))
                    ctx.strokePath()
                } else if element.stroke != 0 {
                    ctx.stroke(rect)
                }
                ctx.setLineDash(phase: 0, lengths: [])
            }
        }

        // 4. 绘制内嵌图片 (IMAGE)
        if element.type == .image {
            ctx.saveGState()
            if hasImageMask {
                let maskPath = CGMutablePath()
                for p in element.paths where !p.commands.isEmpty {
                    maskPath.addPath(buildCGPath(from: p.commands))
                }
                if !maskPath.isEmpty {
                    ctx.addPath(maskPath)
                    ctx.clip()
                } else if w > 0 && h > 0 {
                    ctx.clip(to: rect)
                }
            } else if w > 0 && h > 0 {
                ctx.clip(to: rect)
            }
            if let part = element.image, let cgImage = images[part] {
                let targetRect: CGRect
                if let ib = element.imageBounds, ib.count >= 4 {
                    targetRect = CGRect(x: ib[0], y: ib[1], width: ib[2] - ib[0], height: ib[3] - ib[1])
                } else {
                    targetRect = rect
                }
                drawCGImageTopDown(in: ctx, image: cgImage, rect: targetRect)
            } else {
                if let placeholder = argbToCGColor(0xffe8eaed) {
                    ctx.setFillColor(placeholder)
                    ctx.fill(rect)
                }
            }
            ctx.restoreGState()

            if hasImageMask, let strokeColor, element.stroke != 0 {
                ctx.setStrokeColor(strokeColor)
                ctx.setLineWidth(max(0.5, element.strokeWidth))
                ctx.setLineDash(phase: 0, lengths: element.strokeDash)
                for p in element.paths where p.stroke && !p.commands.isEmpty {
                    ctx.addPath(buildCGPath(from: p.commands))
                    ctx.strokePath()
                }
                ctx.setLineDash(phase: 0, lengths: [])
            }
        }

        // 5. 绘制表格 (TABLE)
        if element.type == .table && !element.rows.isEmpty {
            drawTable(in: ctx, element: element, images: images, rowRange: nil)
        }

        // 6. 绘制段落文本 (TEXT 或形状内文字)
        if !element.paragraphs.isEmpty {
            drawParagraphs(in: ctx, element: element)
        }
    }

    private static func drawCGImageTopDown(in ctx: CGContext, image: CGImage, rect: CGRect) {
        guard rect.width > 0 && rect.height > 0 else { return }
        ctx.saveGState()
        ctx.translateBy(x: rect.minX, y: rect.maxY)
        ctx.scaleBy(x: 1.0, y: -1.0)
        ctx.draw(image, in: CGRect(x: 0, y: 0, width: rect.width, height: rect.height))
        ctx.restoreGState()
    }

    private static func buildCGPath(from commands: [OfficePathCommand]) -> CGPath {
        let path = CGMutablePath()
        for cmd in commands {
            let pts = cmd.points
            switch cmd.op {
            case .move:
                if pts.count >= 2 {
                    path.move(to: CGPoint(x: pts[0], y: pts[1]))
                }
            case .line:
                if pts.count >= 2 {
                    path.addLine(to: CGPoint(x: pts[0], y: pts[1]))
                }
            case .quad:
                if pts.count >= 4 {
                    path.addQuadCurve(
                        to: CGPoint(x: pts[2], y: pts[3]),
                        control: CGPoint(x: pts[0], y: pts[1])
                    )
                }
            case .cubic:
                if pts.count >= 6 {
                    path.addCurve(
                        to: CGPoint(x: pts[4], y: pts[5]),
                        control1: CGPoint(x: pts[0], y: pts[1]),
                        control2: CGPoint(x: pts[2], y: pts[3])
                    )
                }
            case .close:
                path.closeSubpath()
            }
        }
        return path
    }

    private static func drawLinearGradient(in ctx: CGContext, gradient g: OfficeGradientFill) {
        guard g.points.count >= 4, g.colors.count >= 2 else { return }
        var x0 = g.points[0]
        var y0 = g.points[1]
        var x1 = g.points[2]
        var y1 = g.points[3]
        if let m = g.transform, m.count >= 6 {
            let nx0 = m[0] * x0 + m[2] * y0 + m[4]
            let ny0 = m[1] * x0 + m[3] * y0 + m[5]
            let nx1 = m[0] * x1 + m[2] * y1 + m[4]
            let ny1 = m[1] * x1 + m[3] * y1 + m[5]
            x0 = nx0; y0 = ny0; x1 = nx1; y1 = ny1
        }
        let cgColors: [CGColor] = g.colors.map {
            argbToCGColor($0) ?? CGColor(srgbRed: 0, green: 0, blue: 0, alpha: 0)
        }
        var locations: [CGFloat] = g.positions.enumerated().map { idx, pos in
            min(1.0, max(0.0, pos))
        }
        while locations.count < cgColors.count {
            locations.append(1.0)
        }
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let cgGrad = CGGradient(
                  colorsSpace: space,
                  colors: cgColors as CFArray,
                  locations: locations
              ) else { return }
        ctx.drawLinearGradient(
            cgGrad,
            start: CGPoint(x: x0, y: y0),
            end: CGPoint(x: x1, y: y1),
            options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
        )
    }

    // MARK: - 表格测量与绘制

    public static func findMerge(_ merges: [OfficeCellRange], r: Int, c: Int) -> OfficeCellRange? {
        for m in merges {
            if r >= m.startRow && r <= m.endRow && c >= m.startColumn && c <= m.endColumn {
                return m
            }
        }
        return nil
    }

    public static func resolveColumnWidths(element: OfficeElement, cols: Int) -> [CGFloat] {
        let raw = element.columnWidths
        let totalWeight = raw.reduce(0) { $0 + max(1, $1) }
        let tableW = element.width > 0 ? element.width : 500
        return (0..<cols).map { c in
            if raw.count == cols && totalWeight > 0 {
                if abs(totalWeight - tableW) < 0.5 {
                    return max(1, raw[c])
                }
                return (tableW * max(1, raw[c])) / totalWeight
            }
            return tableW / CGFloat(cols)
        }
    }

    /// 查询单元格四边内边距，顺序为 [top, right, bottom, left]。
    ///
    /// `cellPaddings` 缺省、越界或该格边距不合法时一律回退 DrawingML 缺省前的平台统一值 `(5, 5, 5, 5)`，
    /// 从而保证旧版 schemaVersion = 9 JSON（不含该字段）的排版与既有行为完全一致。
    /// 正文绘制、检索高亮与文本选区三处必须共用本方法。
    public static func cellPadding(
        element: OfficeElement,
        row: Int,
        col: Int
    ) -> (top: CGFloat, right: CGFloat, bottom: CGFloat, left: CGFloat) {
        let fallback: (top: CGFloat, right: CGFloat, bottom: CGFloat, left: CGFloat) = (5, 5, 5, 5)
        guard row >= 0, row < element.cellPaddings.count else { return fallback }
        let rowPaddings = element.cellPaddings[row]
        guard col >= 0, col < rowPaddings.count else { return fallback }
        let edges = rowPaddings[col]
        guard edges.count == 4, edges.allSatisfy({ $0.isFinite && $0 >= 0 }) else { return fallback }
        return (edges[0], edges[1], edges[2], edges[3])
    }

    /// 测量单元格内容（含内嵌图片与段落）在给定可用宽度下的高度。
    ///
    /// `computeTableGeometry` 的行高结算与 `drawTable` 的垂直对齐都需要同一个内容高度，
    /// 统一收敛到本方法可避免两处测量口径漂移导致的文字裁切或错位。
    internal static func measureCellContentHeight(
        cellParas: [OfficeParagraph],
        availableWidth: CGFloat,
        wrap: Bool
    ) -> CGFloat {
        let availW = max(1, availableWidth)
        var contentHeight: CGFloat = 0
        for p in cellParas {
            if let _ = p.image, let w = p.imageWidth, let h = p.imageHeight, w > 0, h > 0 {
                let fitW = min(availW, w)
                let fitH = h * (fitW / w)
                contentHeight += fitH + max(0, p.before) + max(0, p.after)
            }
        }
        let textParas = cellParas.filter { $0.image == nil }
        if !textParas.isEmpty {
            contentHeight += measureParagraphsHeight(textParas, availableWidth: availW, wrap: wrap)
        }
        return contentHeight
    }

    public static func computeTableGeometry(
        element: OfficeElement
    ) -> (cols: Int, colWidths: [CGFloat], colX: [CGFloat], rowTops: [CGFloat]) {
        let rows = element.rows
        var cols = 0
        for r in rows { cols = max(cols, r.count) }
        guard cols > 0 else { return (0, [], [], []) }
        let numRows = rows.count
        let colWidths = resolveColumnWidths(element: element, cols: cols)
        var colX = [CGFloat](repeating: 0, count: cols + 1)
        for c in 0..<cols {
            colX[c + 1] = colX[c] + colWidths[c]
        }

        // 阶段 1：以 max(20, rowHeights[r]) 为下限，并只让非纵向跨越的单元格撑高本行
        var rowHeights = [CGFloat](repeating: 20, count: numRows)
        for r in 0..<numRows {
            if r < element.rowHeights.count {
                let explicit = element.rowHeights[r]
                if explicit.isFinite {
                    rowHeights[r] = max(20, explicit)
                }
            }
            let row = rows[r]
            for c in 0..<cols {
                let m = findMerge(element.merges, r: r, c: c)
                if let m, (m.startRow != r || m.startColumn != c) { continue }
                // 纵向合并单元格在阶段 2 统一按跨行总高结算，避免把高度全部压在首行
                if let m, m.endRow > m.startRow { continue }
                let x1 = colX[c]
                let x2 = m != nil ? colX[min(cols, m!.endColumn + 1)] : colX[c + 1]
                let cellW = max(1, x2 - x1)
                let pad = cellPadding(element: element, row: r, col: c)
                let availW = max(1, cellW - pad.left - pad.right)
                let cellParas = c < row.count ? row[c] : []
                if cellParas.isEmpty { continue }
                let contentH = measureCellContentHeight(cellParas: cellParas, availableWidth: availW, wrap: true)
                rowHeights[r] = max(rowHeights[r], contentH + pad.top + pad.bottom)
            }
        }

        // 阶段 2：纵向合并单元格仅在跨行总高不足时把差额补到 endRow，保持各行原始比例
        for m in element.merges {
            guard m.endRow > m.startRow,
                  m.startRow >= 0, m.endRow < numRows,
                  m.startColumn >= 0, m.startColumn < cols else { continue }
            let x1 = colX[m.startColumn]
            let x2 = colX[min(cols, m.endColumn + 1)]
            let cellW = max(1, x2 - x1)
            let pad = cellPadding(element: element, row: m.startRow, col: m.startColumn)
            let availW = max(1, cellW - pad.left - pad.right)
            let row = rows[m.startRow]
            let cellParas = m.startColumn < row.count ? row[m.startColumn] : []
            if cellParas.isEmpty { continue }
            let neededH = measureCellContentHeight(cellParas: cellParas, availableWidth: availW, wrap: true)
                + pad.top + pad.bottom
            var spanH: CGFloat = 0
            for rr in m.startRow...m.endRow {
                spanH += rowHeights[rr]
            }
            if neededH > spanH {
                rowHeights[m.endRow] += neededH - spanH
            }
        }

        var rowTops = [CGFloat](repeating: 0, count: numRows + 1)
        var y: CGFloat = 0
        for r in 0..<numRows {
            rowTops[r] = y
            y += rowHeights[r]
        }
        rowTops[numRows] = y
        return (cols, colWidths, colX, rowTops)
    }

    public static func measureTableHeight(element: OfficeElement) -> CGFloat {
        let geom = computeTableGeometry(element: element)
        return geom.rowTops.last ?? 0
    }

    /// 解析单元格文字起排的垂直偏移。
    ///
    /// 正文绘制、全文检索高亮与文本选区三处必须共用本方法，保证三套坐标完全一致：
    /// - 剩余空间不足以容纳上下内边距，或 0（顶部对齐）时恒返回 padTop；
    /// - 1（垂直居中，缺省行为）在剩余空间充足时按 padTop / padBottom 居中；
    /// - 2（底部对齐）剩余空间充足时贴近底部并预留 padBottom。
    /// 查询坐标必须传入合并区域的锚点 (row, col)，与文字实际存放的单元格保持一致。
    /// 当 padTop == padBottom == 5 时本方法与旧版固定 5pt 内边距公式数学等价。
    public static func resolveCellVerticalOffset(
        element: OfficeElement,
        row: Int,
        col: Int,
        cellHeight: CGFloat,
        contentHeight: CGFloat
    ) -> CGFloat {
        var valign: UInt8 = 1
        if row >= 0 && row < element.cellValigns.count {
            let rowValigns = element.cellValigns[row]
            if col >= 0 && col < rowValigns.count {
                valign = rowValigns[col]
            }
        }
        let pad = cellPadding(element: element, row: row, col: col)

        // 剩余空间不足以容纳上下内边距时任何对齐方式都退回 padTop，避免文字被贴边裁切
        let remaining = cellHeight - contentHeight
        if remaining <= pad.top + pad.bottom || valign == 0 {
            return pad.top
        }
        if valign == 2 {
            return max(pad.top, remaining - pad.bottom)
        }
        return max(pad.top, pad.top + (remaining - pad.top - pad.bottom) / 2)
    }

    /// 按单元格四边独立边框绘制线段。
    ///
    /// borders 顺序为 [top, right, bottom, left]；仅绘制线宽大于 0 且颜色 alpha 不为 0 的边，
    /// 因此边框全为 none 的无框表不会再被默认网格灰框覆盖。
    private static func drawCellBorderEdges(
        in ctx: CGContext,
        borders: [OfficeCellBorder],
        cellRect: CGRect
    ) {
        let left = cellRect.minX
        let top = cellRect.minY
        let right = cellRect.maxX
        let bottom = cellRect.maxY
        let segments: [(CGPoint, CGPoint)] = [
            (CGPoint(x: left, y: top), CGPoint(x: right, y: top)),
            (CGPoint(x: right, y: top), CGPoint(x: right, y: bottom)),
            (CGPoint(x: left, y: bottom), CGPoint(x: right, y: bottom)),
            (CGPoint(x: left, y: top), CGPoint(x: left, y: bottom))
        ]

        for index in 0..<min(4, borders.count) {
            let border = borders[index]
            guard border.width > 0, let color = argbToCGColor(border.color) else { continue }
            ctx.setStrokeColor(color)
            ctx.setLineWidth(border.width)
            ctx.beginPath()
            ctx.move(to: segments[index].0)
            ctx.addLine(to: segments[index].1)
            ctx.strokePath()
        }
    }

    private static func drawTable(
        in ctx: CGContext,
        element: OfficeElement,
        images: [String: CGImage],
        rowRange: Range<Int>?
    ) {
        let rows = element.rows
        let geom = computeTableGeometry(element: element)
        let cols = geom.cols
        let colX = geom.colX
        let rowTops = geom.rowTops
        let numRows = rows.count
        guard cols > 0 && numRows > 0 else { return }

        let startRow = max(0, rowRange?.lowerBound ?? 0)
        let endRow = min(numRows, rowRange?.upperBound ?? numRows)
        guard startRow < endRow else { return }
        let sliceY0 = rowTops[startRow]

        let borderColor = element.stroke != 0 ? (argbToCGColor(element.stroke) ?? argbToCGColor(0xffb7bec7)) : argbToCGColor(0xffb7bec7)
        let borderWidth = element.strokeWidth > 0 ? element.strokeWidth : 0.6

        for r in startRow..<endRow {
            let row = rows[r]
            for c in 0..<cols {
                let m = findMerge(element.merges, r: r, c: c)
                let x1: CGFloat
                let x2: CGFloat
                let y1: CGFloat
                let y2: CGFloat

                if let m {
                    // 非锚点合并单元格直接跳过，防止内部网格线横穿合并区域
                    guard m.startRow == r && m.startColumn == c else { continue }
                    x1 = colX[c]
                    x2 = colX[min(cols, m.endColumn + 1)]
                    y1 = rowTops[r] - sliceY0
                    y2 = rowTops[min(numRows, m.endRow + 1)] - sliceY0
                } else {
                    x1 = colX[c]
                    x2 = colX[c + 1]
                    y1 = rowTops[r] - sliceY0
                    y2 = rowTops[r + 1] - sliceY0
                }

                let cellRect = CGRect(x: x1, y: y1, width: max(1, x2 - x1), height: max(1, y2 - y1))

                if r < element.cellFills.count && c < element.cellFills[r].count {
                    if let fillCG = argbToCGColor(element.cellFills[r][c]) {
                        ctx.setFillColor(fillCG)
                        ctx.fill(cellRect)
                    }
                }
                // 存在单元格级四边边框时按边独立绘制，否则沿用表格级统一网格框
                var cellBorderEdges: [OfficeCellBorder]? = nil
                if r < element.cellBorders.count && c < element.cellBorders[r].count {
                    cellBorderEdges = element.cellBorders[r][c]
                }
                if let edges = cellBorderEdges, !edges.isEmpty {
                    drawCellBorderEdges(in: ctx, borders: edges, cellRect: cellRect)
                } else if let borderColor {
                    // 表格级统一网格框使用 element 级 stroke，按元素虚线绘制后恢复实线
                    ctx.setStrokeColor(borderColor)
                    ctx.setLineWidth(borderWidth)
                    ctx.setLineDash(phase: 0, lengths: element.strokeDash)
                    ctx.stroke(cellRect)
                    ctx.setLineDash(phase: 0, lengths: [])
                }

                let cellParas = c < row.count ? row[c] : []
                if !cellParas.isEmpty {
                    let pad = cellPadding(element: element, row: r, col: c)
                    let availW = max(1, cellRect.width - pad.left - pad.right)
                    let contentHeight = measureCellContentHeight(
                        cellParas: cellParas,
                        availableWidth: availW,
                        wrap: true
                    )
                    let textParas = cellParas.filter { $0.image == nil }
                    let lines = textParas.isEmpty ? [] : layoutParagraphs(textParas, availableWidth: availW, wrap: true)

                    // 合并单元格只在锚点绘制文字，(r, c) 本身即锚点坐标
                    let vOffset = resolveCellVerticalOffset(
                        element: element,
                        row: r,
                        col: c,
                        cellHeight: cellRect.height,
                        contentHeight: contentHeight
                    )

                    ctx.saveGState()
                    ctx.clip(to: cellRect)

                    var curCellY = y1 + vOffset
                    for p in cellParas {
                        if let part = p.image, let w = p.imageWidth, let h = p.imageHeight, w > 0, h > 0 {
                            curCellY += max(0, p.before)
                            let fitW = min(availW, w)
                            let fitH = h * (fitW / w)
                            var imgX = x1 + pad.left
                            if p.alignment == 1 {
                                imgX += (availW - fitW) / 2.0
                            } else if p.alignment == 2 {
                                imgX += availW - fitW
                            }
                            let imgRect = CGRect(x: imgX, y: curCellY, width: fitW, height: fitH)
                            if let cgImg = images[part] {
                                drawCGImageTopDown(in: ctx, image: cgImg, rect: imgRect)
                            } else {
                                if let placeholder = argbToCGColor(0xffe8eaed) {
                                    ctx.setFillColor(placeholder)
                                    ctx.fill(imgRect)
                                }
                            }
                            curCellY += fitH + max(0, p.after)
                        }
                    }

                    if !lines.isEmpty {
                        drawLaidOutLines(
                            in: ctx,
                            lines: lines,
                            originX: x1 + pad.left,
                            originY: curCellY,
                            availableWidth: availW
                        )
                    }
                    ctx.restoreGState()
                }
            }
        }
    }

    // MARK: - DOCX 浮动布局与文字环绕

    public enum DocxWrapSide: Int, Sendable, Equatable {
        case left = -1
        case right = 1
    }

    public struct DocxWrapObstacle: Sendable, Equatable {
        public var left: CGFloat
        public var right: CGFloat
        public var top: CGFloat
        public var bottom: CGFloat
        public var side: DocxWrapSide

        public init(left: CGFloat, right: CGFloat, top: CGFloat, bottom: CGFloat, side: DocxWrapSide) {
            self.left = left
            self.right = right
            self.top = top
            self.bottom = bottom
            self.side = side
        }
    }

    public struct DocxBlockPlacement: Sendable {
        public let elementIndex: Int
        public let element: OfficeElement
        public let frame: CGRect
        public let isFloating: Bool
        public let behindDoc: Bool
        public let obstacles: [DocxWrapObstacle]
    }

    public struct DocxTableSlice: Sendable, Equatable {
        public let rowRange: Range<Int>
        public let originY: CGFloat
        public let height: CGFloat
        public let isFirstSlice: Bool
        public let isLastSlice: Bool

        public init(rowRange: Range<Int>, originY: CGFloat, height: CGFloat, isFirstSlice: Bool, isLastSlice: Bool) {
            self.rowRange = rowRange
            self.originY = originY
            self.height = height
            self.isFirstSlice = isFirstSlice
            self.isLastSlice = isLastSlice
        }
    }

    public struct DocxPageFrame: Sendable {
        public let pageIndex: Int
        public let frame: CGRect
        public let headerPlacements: [DocxBlockPlacement]
        public let bodyIndices: [Int]
        public let footerPlacements: [DocxBlockPlacement]
        public let tableSlices: [Int: DocxTableSlice]

        public init(
            pageIndex: Int,
            frame: CGRect,
            headerPlacements: [DocxBlockPlacement],
            bodyIndices: [Int],
            footerPlacements: [DocxBlockPlacement],
            tableSlices: [Int: DocxTableSlice] = [:]
        ) {
            self.pageIndex = pageIndex
            self.frame = frame
            self.headerPlacements = headerPlacements
            self.bodyIndices = bodyIndices
            self.footerPlacements = footerPlacements
            self.tableSlices = tableSlices
        }
    }

    public struct DocxLayoutPlan: Sendable {
        public let placements: [DocxBlockPlacement]
        public let zOrder: [Int]
        public let yOffsets: [CGFloat]
        public let contentHeight: CGFloat
        public let pageHeight: CGFloat
        public let pages: [DocxPageFrame]
        public let tableSlicesByPlacement: [Int: [DocxTableSlice]]

        public init(
            placements: [DocxBlockPlacement],
            zOrder: [Int],
            yOffsets: [CGFloat],
            contentHeight: CGFloat,
            pageHeight: CGFloat,
            pages: [DocxPageFrame],
            tableSlicesByPlacement: [Int: [DocxTableSlice]] = [:]
        ) {
            self.placements = placements
            self.zOrder = zOrder
            self.yOffsets = yOffsets
            self.contentHeight = contentHeight
            self.pageHeight = pageHeight
            self.pages = pages
            self.tableSlicesByPlacement = tableSlicesByPlacement
        }

        /// 返回表格指定行在文档坐标中的顶部 Y 偏移（兼容跨页按行拆分表格）。
        public func tableRowYOffset(placementIndex: Int, row: Int, fullRowTops: [CGFloat]) -> CGFloat {
            guard row >= 0, row < fullRowTops.count else {
                return placements[placementIndex].frame.minY
            }
            if let slices = tableSlicesByPlacement[placementIndex] {
                for slice in slices where slice.rowRange.contains(row) {
                    return slice.originY + (fullRowTops[row] - fullRowTops[slice.rowRange.lowerBound])
                }
            }
            return placements[placementIndex].frame.minY + fullRowTops[row]
        }
    }

    public static let docxPageGap: CGFloat = 16

    // MARK: - CoreText 段落排版与绘制

    internal struct LaidOutLine {
        let paraIndex: Int
        let localCharRange: NSRange
        let ctLine: CTLine
        let width: CGFloat
        let ascent: CGFloat
        let descent: CGFloat
        let height: CGFloat
        let alignment: Int
        let leftIndent: CGFloat
        let rightIndent: CGFloat
        let before: CGFloat
        let after: CGFloat
        let isLast: Bool
        let paraBackground: UInt32
        let borderTop: UInt32
        let borderBottom: UInt32
        let borderLeft: UInt32
        let borderRight: UInt32
        let borderWidth: CGFloat
        let isParagraphStart: Bool
        let isParagraphEnd: Bool
        let paragraphHeight: CGFloat
        /// 该行由显式换行符 '\n'（源自 `<w:br/>`）终止，而非排版宽度折行。
        /// 这类行在两端对齐段落中不得被拉伸（与段落末行同等对待）。
        let endsWithExplicitBreak: Bool
    }

    internal static func resolveLineIndents(
        lineIndex: Int,
        firstIndent: CGFloat,
        baseIndent: CGFloat,
        rightIndent: CGFloat,
        lineTop: CGFloat,
        estLineH: CGFloat,
        availableWidth: CGFloat,
        wrap: Bool,
        obstacles: [DocxWrapObstacle]
    ) -> (left: CGFloat, right: CGFloat) {
        var left = lineIndex == 0 ? firstIndent : baseIndent
        var right = rightIndent
        if wrap && !obstacles.isEmpty {
            let lineBottom = lineTop + estLineH
            for obs in obstacles where obs.bottom > lineTop && obs.top < lineBottom {
                switch obs.side {
                case .left:
                    left = max(left, max(0, obs.right))
                case .right:
                    right = max(right, max(0, availableWidth - obs.left))
                }
            }
            let minLineW = max(1, min(availableWidth, 24))
            let maxSum = max(0, availableWidth - minLineW)
            if left + right > maxSum {
                left = min(left, maxSum)
                right = min(right, max(0, maxSum - left))
            }
        }
        return (left, right)
    }

    public static func measureParagraphsHeight(
        _ paragraphs: [OfficeParagraph],
        availableWidth: CGFloat,
        wrap: Bool,
        obstacles: [DocxWrapObstacle] = []
    ) -> CGFloat {
        let lines = layoutParagraphs(paragraphs, availableWidth: availableWidth, wrap: wrap, obstacles: obstacles)
        return lines.reduce(0) { $0 + $1.before + $1.height + $1.after }
    }

    /// 计算不折行段落组所需的最大行宽（用于 `spAutoFit + wrap="none"` 文本框自适配宽度）
    internal static func measureParagraphsMaxLineWidth(
        _ paragraphs: [OfficeParagraph],
        maxWidth: CGFloat
    ) -> CGFloat {
        let lines = layoutParagraphs(paragraphs, availableWidth: maxWidth, wrap: false)
        var maxLineW: CGFloat = 0
        for line in lines {
            maxLineW = max(maxLineW, line.width + line.leftIndent + line.rightIndent)
        }
        return ceil(maxLineW)
    }

    internal static func resolveDocxTextWrap(for element: OfficeElement, isFloating: Bool) -> Bool {
        (isFloating || element.width <= 0) ? element.textWrap : true
    }

    private static func drawParagraphs(
        in ctx: CGContext,
        element: OfficeElement,
        obstacles: [DocxWrapObstacle] = []
    ) {
        let padding = max(0, element.padding)
        let availW = max(1, element.width - padding * 2)
        let wrap = element.textWrap
        let lines = layoutParagraphs(element.paragraphs, availableWidth: availW, wrap: wrap, obstacles: obstacles)
        guard !lines.isEmpty else { return }

        let totalH = lines.reduce(0) { $0 + $1.before + $1.height + $1.after }
        var offsetY = padding
        let remaining = max(0, element.height - padding * 2 - totalH)
        switch element.verticalAlignment {
        case .center:
            offsetY += remaining / 2
        case .bottom:
            offsetY += remaining
        case .top:
            break
        }

        ctx.saveGState()
        // TEXT 元素（如 PPTX 文本框）默认按 OOXML overflow 语义不沿文本框高度硬裁剪，避免 spAutoFit 或字体替换导致字形底端被截断
        if element.type != .text && wrap && element.width > 0 && element.height > 0 {
            ctx.clip(to: CGRect(x: 0, y: 0, width: element.width, height: element.height))
        }
        drawLaidOutLines(in: ctx, lines: lines, originX: padding, originY: offsetY, availableWidth: availW)
        ctx.restoreGState()
    }

    private static func drawLaidOutLines(
        in ctx: CGContext,
        lines: [LaidOutLine],
        originX: CGFloat,
        originY: CGFloat,
        availableWidth: CGFloat
    ) {
        var curY = originY
        ctx.saveGState()
        // CoreText 在翻转后的左上角坐标系中需要将 textMatrix 的 Y 轴取反，否则字形会上下颠倒
        ctx.textMatrix = CGAffineTransform(scaleX: 1.0, y: -1.0)
        for line in lines {
            curY += line.before

            // 1. 段落底纹绘制
            if line.isParagraphStart && line.paraBackground != 0 {
                let bgColor = argbToNSColor(line.paraBackground).cgColor
                ctx.saveGState()
                ctx.setFillColor(bgColor)
                ctx.fill(CGRect(x: originX, y: curY, width: availableWidth, height: line.paragraphHeight))
                ctx.restoreGState()
            }

            // 2. 段落边框绘制
            if line.isParagraphStart && line.borderWidth > 0 {
                let bw = line.borderWidth
                let pHeight = line.paragraphHeight
                let halfBw = bw / 2.0
                ctx.saveGState()
                ctx.setLineWidth(bw)
                if line.borderTop != 0 {
                    ctx.setStrokeColor(argbToNSColor(line.borderTop).cgColor)
                    ctx.beginPath()
                    ctx.move(to: CGPoint(x: originX, y: curY + halfBw))
                    ctx.addLine(to: CGPoint(x: originX + availableWidth, y: curY + halfBw))
                    ctx.strokePath()
                }
                if line.borderBottom != 0 {
                    ctx.setStrokeColor(argbToNSColor(line.borderBottom).cgColor)
                    ctx.beginPath()
                    ctx.move(to: CGPoint(x: originX, y: curY + pHeight - halfBw))
                    ctx.addLine(to: CGPoint(x: originX + availableWidth, y: curY + pHeight - halfBw))
                    ctx.strokePath()
                }
                if line.borderLeft != 0 {
                    ctx.setStrokeColor(argbToNSColor(line.borderLeft).cgColor)
                    ctx.beginPath()
                    ctx.move(to: CGPoint(x: originX + halfBw, y: curY))
                    ctx.addLine(to: CGPoint(x: originX + halfBw, y: curY + pHeight))
                    ctx.strokePath()
                }
                if line.borderRight != 0 {
                    ctx.setStrokeColor(argbToNSColor(line.borderRight).cgColor)
                    ctx.beginPath()
                    ctx.move(to: CGPoint(x: originX + availableWidth - halfBw, y: curY))
                    ctx.addLine(to: CGPoint(x: originX + availableWidth - halfBw, y: curY + pHeight))
                    ctx.strokePath()
                }
                ctx.restoreGState()
            }

            let lineAvailW = max(1, availableWidth - line.leftIndent - line.rightIndent)
            var lineX = originX + line.leftIndent
            if line.alignment == 1 {
                lineX += (lineAvailW - line.width) / 2.0
            } else if line.alignment == 2 {
                lineX += lineAvailW - line.width
            }

            let drawLine: CTLine
            if line.alignment == 3 && !line.isLast && !line.endsWithExplicitBreak, let justified = CTLineCreateJustifiedLine(line.ctLine, 1.0, Double(lineAvailW)) {
                drawLine = justified
            } else {
                drawLine = line.ctLine
            }

            // 3. 绘制文本高亮背景
            let glyphRuns = (CTLineGetGlyphRuns(drawLine) as [AnyObject])
            for runObj in glyphRuns {
                let ctRun = runObj as! CTRun
                let runAttrs = CTRunGetAttributes(ctRun) as NSDictionary
                if let bgColor = (runAttrs[NSAttributedString.Key.backgroundColor] ?? runAttrs[NSAttributedString.Key.backgroundColor.rawValue as NSString]) as? NSColor {
                    let stringRange = CTRunGetStringRange(ctRun)
                    let xOffset = CTLineGetOffsetForStringIndex(drawLine, stringRange.location, nil)
                    let runWidth = CGFloat(CTRunGetTypographicBounds(ctRun, CFRange(location: 0, length: 0), nil, nil, nil))
                    if runWidth > 0 {
                        ctx.saveGState()
                        ctx.setFillColor(bgColor.cgColor)
                        ctx.fill(CGRect(x: lineX + CGFloat(xOffset), y: curY, width: CGFloat(runWidth), height: line.height))
                        ctx.restoreGState()
                    }
                }
            }

            let baselineY = curY + line.ascent + max(0, (line.height - (line.ascent + line.descent)) / 2.0)
            ctx.textPosition = CGPoint(x: lineX, y: baselineY)
            CTLineDraw(drawLine, ctx)
            curY += line.height + line.after
        }
        ctx.restoreGState()
    }

    internal static func layoutParagraphs(
        _ paragraphs: [OfficeParagraph],
        availableWidth: CGFloat,
        wrap: Bool,
        obstacles: [DocxWrapObstacle] = []
    ) -> [LaidOutLine] {
        var result: [LaidOutLine] = []
        var flowY: CGFloat = 0
        for (pIdx, para) in paragraphs.enumerated() {
            let baseIndent = max(0, para.indent)
            let firstIndent = max(0, baseIndent + para.firstLineIndent)
            let rightIndent = max(0, para.rightIndent)
            let paraBefore = max(0, para.before)
            let paraAfter = max(0, para.after)
            flowY += paraBefore

            let attrString = buildAttributedString(for: para)
            let defaultSize = para.runs.first?.size ?? 12
            let estLineH = computeLineHeight(para: para, naturalHeight: max(10, defaultSize * 1.2))
            guard attrString.length > 0 else {
                let emptyLine = CTLineCreateWithAttributedString(NSAttributedString(string: " "))
                let h = computeLineHeight(para: para, naturalHeight: defaultSize * 1.2)
                let (leftInd, rightInd) = resolveLineIndents(
                    lineIndex: 0,
                    firstIndent: firstIndent,
                    baseIndent: baseIndent,
                    rightIndent: rightIndent,
                    lineTop: flowY,
                    estLineH: h,
                    availableWidth: availableWidth,
                    wrap: wrap,
                    obstacles: obstacles
                )
                result.append(LaidOutLine(
                    paraIndex: pIdx,
                    localCharRange: NSRange(location: 0, length: 0),
                    ctLine: emptyLine,
                    width: 0,
                    ascent: defaultSize * 0.8,
                    descent: defaultSize * 0.2,
                    height: h,
                    alignment: para.alignment,
                    leftIndent: leftInd,
                    rightIndent: rightInd,
                    before: paraBefore,
                    after: paraAfter,
                    isLast: true,
                    paraBackground: para.background,
                    borderTop: para.borderTop,
                    borderBottom: para.borderBottom,
                    borderLeft: para.borderLeft,
                    borderRight: para.borderRight,
                    borderWidth: para.borderWidth,
                    isParagraphStart: true,
                    isParagraphEnd: true,
                    paragraphHeight: h,
                    endsWithExplicitBreak: false
                ))
                flowY += h + paraAfter
                continue
            }

            let typesetter = CTTypesetterCreateWithAttributedString(attrString as CFAttributedString)
            let totalLen = attrString.length
            var startIdx = 0
            var lineIndex = 0
            var paraLines: [LaidOutLine] = []

            while startIdx < totalLen {
                let (leftInd, rightInd) = resolveLineIndents(
                    lineIndex: lineIndex,
                    firstIndent: firstIndent,
                    baseIndent: baseIndent,
                    rightIndent: rightIndent,
                    lineTop: flowY,
                    estLineH: estLineH,
                    availableWidth: availableWidth,
                    wrap: wrap,
                    obstacles: obstacles
                )
                let limitW = wrap ? Double(max(min(availableWidth, 8), availableWidth - leftInd - rightInd)) : 1_000_000.0

                // 显式换行边界：core 把 `<w:br/>` 转成独立的 "\n" Run，断行必须以它为界。
                // CTTypesetterSuggestLineBreak 对 '\n' 并不保证断行（可能跨越换行把两行
                // 合并成一个 CTLine），因此先按 '\n' 切分行段，段内再按宽度折行；
                // 与鸿蒙端按 '\n' 切分行段的实现保持一致。
                let nsText = attrString.string as NSString
                let breakPos = nsText.range(
                    of: "\n",
                    range: NSRange(location: startIdx, length: totalLen - startIdx)
                ).location
                let segmentEnd = breakPos == NSNotFound ? totalLen : breakPos
                let isFirst = startIdx == 0

                if segmentEnd == startIdx {
                    // 空行段（连续 '\n'、段首或段尾 '\n'）：以 '\n' 所在位置的字体度量
                    // 生成空行，字符范围只含该 '\n' 本身，保证字符偏移映射连续。
                    let attrs = attrString.attributes(at: startIdx, effectiveRange: nil)
                    let spaceLine = CTLineCreateWithAttributedString(
                        NSAttributedString(string: " ", attributes: attrs)
                    )
                    var a: CGFloat = 0
                    var d: CGFloat = 0
                    var l: CGFloat = 0
                    _ = CTLineGetTypographicBounds(spaceLine, &a, &d, &l)
                    var extent = a + d
                    if let font = attrs[.font] as? NSFont {
                        extent = max(extent, font.ascender - font.descender)
                    }
                    let h = computeLineHeight(
                        para: para,
                        naturalHeight: max(10, max(a + d + max(0, l), extent))
                    )
                    let isLast = (startIdx + 1) >= totalLen
                    paraLines.append(LaidOutLine(
                        paraIndex: pIdx,
                        localCharRange: NSRange(location: startIdx, length: 1),
                        ctLine: spaceLine,
                        width: 0,
                        ascent: a,
                        descent: d,
                        height: h,
                        alignment: para.alignment,
                        leftIndent: leftInd,
                        rightIndent: rightInd,
                        before: isFirst ? paraBefore : 0,
                        after: isLast ? paraAfter : 0,
                        isLast: isLast,
                        paraBackground: para.background,
                        borderTop: para.borderTop,
                        borderBottom: para.borderBottom,
                        borderLeft: para.borderLeft,
                        borderRight: para.borderRight,
                        borderWidth: para.borderWidth,
                        isParagraphStart: isFirst,
                        isParagraphEnd: isLast,
                        paragraphHeight: 0,
                        endsWithExplicitBreak: true
                    ))
                    flowY += h
                    startIdx += 1
                    lineIndex += 1
                    continue
                }

                var count = max(1, CTTypesetterSuggestLineBreak(typesetter, startIdx, limitW))
                if startIdx + count > segmentEnd {
                    count = segmentEnd - startIdx
                }
                let ctLine = CTTypesetterCreateLine(typesetter, CFRange(location: startIdx, length: count))

                var ascent: CGFloat = 0
                var descent: CGFloat = 0
                var leading: CGFloat = 0
                let w = CGFloat(CTLineGetTypographicBounds(ctLine, &ascent, &descent, &leading))
                // 行高下限取行内各 Run 字体的 ascent+descent：行尾带 '\n' 或混排字体时
                // CTLine 的排版边界可能小于实际字形度量，直接采用会让相邻行字形侵入。
                var extent = ascent + descent
                attrString.enumerateAttribute(.font, in: NSRange(location: startIdx, length: count)) { value, _, _ in
                    if let font = value as? NSFont {
                        extent = max(extent, font.ascender - font.descender)
                    }
                }
                let natural = max(10, max(ascent + descent + max(0, leading), extent))
                let lineH = computeLineHeight(para: para, naturalHeight: natural)

                // 以显式换行结尾的行：'\n' 计入本行字符范围（保持偏移映射与旧行为一致），
                // 但 CTLine 本身不含 '\n'；这类行在两端对齐时不得被拉伸。
                let endsWithBreak = (startIdx + count == segmentEnd) && segmentEnd < totalLen
                let rangeLen = count + (endsWithBreak ? 1 : 0)
                let isLast = (startIdx + rangeLen) >= totalLen
                paraLines.append(LaidOutLine(
                    paraIndex: pIdx,
                    localCharRange: NSRange(location: startIdx, length: rangeLen),
                    ctLine: ctLine,
                    width: w,
                    ascent: ascent,
                    descent: descent,
                    height: lineH,
                    alignment: para.alignment,
                    leftIndent: leftInd,
                    rightIndent: rightInd,
                    before: isFirst ? paraBefore : 0,
                    after: isLast ? paraAfter : 0,
                    isLast: isLast,
                    paraBackground: para.background,
                    borderTop: para.borderTop,
                    borderBottom: para.borderBottom,
                    borderLeft: para.borderLeft,
                    borderRight: para.borderRight,
                    borderWidth: para.borderWidth,
                    isParagraphStart: isFirst,
                    isParagraphEnd: isLast,
                    paragraphHeight: 0,
                    endsWithExplicitBreak: endsWithBreak
                ))
                flowY += lineH
                startIdx += rangeLen
                lineIndex += 1
            }

            flowY += paraAfter
            let paraH = paraLines.reduce(0) { $0 + $1.height }
            for (i, pl) in paraLines.enumerated() {
                result.append(LaidOutLine(
                    paraIndex: pl.paraIndex,
                    localCharRange: pl.localCharRange,
                    ctLine: pl.ctLine,
                    width: pl.width,
                    ascent: pl.ascent,
                    descent: pl.descent,
                    height: pl.height,
                    alignment: pl.alignment,
                    leftIndent: pl.leftIndent,
                    rightIndent: pl.rightIndent,
                    before: pl.before,
                    after: pl.after,
                    isLast: pl.isLast,
                    paraBackground: pl.paraBackground,
                    borderTop: pl.borderTop,
                    borderBottom: pl.borderBottom,
                    borderLeft: pl.borderLeft,
                    borderRight: pl.borderRight,
                    borderWidth: pl.borderWidth,
                    isParagraphStart: i == 0,
                    isParagraphEnd: i == paraLines.count - 1,
                    paragraphHeight: paraH,
                    endsWithExplicitBreak: pl.endsWithExplicitBreak
                ))
            }
        }
        return result
    }

    /// 有容量上限的字体 LRU 缓存；数组保存从最早到最近使用的键。
    struct FontLRUCache {
        private let capacity: Int
        private var values: [String: NSFont] = [:]
        private var keys: [String] = []

        init(capacity: Int) {
            self.capacity = max(1, capacity)
        }

        var count: Int {
            values.count
        }

        mutating func value(forKey key: String) -> NSFont? {
            guard let font = values[key] else { return nil }
            markAsRecentlyUsed(key)
            return font
        }

        mutating func insert(_ font: NSFont, forKey key: String) -> NSFont {
            if let cached = values[key] {
                markAsRecentlyUsed(key)
                return cached
            }
            values[key] = font
            keys.append(key)
            if keys.count > capacity {
                let evicted = keys.removeFirst()
                values.removeValue(forKey: evicted)
            }
            return font
        }

        private mutating func markAsRecentlyUsed(_ key: String) {
            keys.removeAll { $0 == key }
            keys.append(key)
        }
    }

    private static var fontCache = FontLRUCache(capacity: 64)
    private static let fontCacheLock = NSLock()

    private static func mapFontWeight(weight: Int, bold: Bool, lowerFace: String) -> NSFont.Weight {
        if weight > 0 {
            switch weight {
            case ..<150: return .ultraLight
            case 150..<250: return .thin
            case 250..<350: return .light
            case 350..<450: return .regular
            case 450..<550: return .medium
            case 550..<650: return .semibold
            case 650..<750: return .bold
            case 750..<850: return .heavy
            default: return .black
            }
        }
        if bold || lowerFace.contains("bold") { return .bold }
        if lowerFace.contains("black") || lowerFace.contains("heavy") || lowerFace.contains("impact") { return .heavy }
        if lowerFace.contains("medium") { return .medium }
        if lowerFace.contains("light") { return .light }
        return .regular
    }

    public static func buildAttributedString(for para: OfficeParagraph) -> NSMutableAttributedString {
        let attr = NSMutableAttributedString()
        var allRuns: [OfficeRun] = []
        if !para.bullet.isEmpty {
            let first = para.runs.first
            allRuns.append(OfficeRun(
                text: para.bullet,
                fontFace: first?.fontFace ?? "",
                size: first?.size ?? 12,
                bold: first?.bold ?? false,
                italic: first?.italic ?? false,
                underline: false,
                color: first?.color ?? 0xff202124,
                strike: false,
                vertAlign: "",
                spacing: 0,
                weight: first?.weight ?? 0
            ))
        }
        allRuns.append(contentsOf: para.runs.filter { !$0.text.isEmpty })

        for run in allRuns {
            let isScript = run.vertAlign == "superscript" || run.vertAlign == "subscript"
            let effectiveSize = isScript ? max(1, run.size * 0.65) : max(1, run.size)
            let font = resolveNSFont(face: run.fontFace, size: effectiveSize, bold: run.bold, italic: run.italic, weight: run.weight)
            let color = argbToNSColor(run.color)
            var attributes: [NSAttributedString.Key: Any] = [
                .font: font,
                .foregroundColor: color
            ]
            if run.underline {
                attributes[.underlineStyle] = NSUnderlineStyle.single.rawValue
                attributes[.underlineColor] = color
            }
            if run.strike {
                attributes[.strikethroughStyle] = NSUnderlineStyle.single.rawValue
                attributes[.strikethroughColor] = color
            }
            if run.vertAlign == "superscript" {
                attributes[.baselineOffset] = effectiveSize * 0.45
            } else if run.vertAlign == "subscript" {
                attributes[.baselineOffset] = -effectiveSize * 0.25
            }
            if run.spacing != 0 {
                attributes[.kern] = run.spacing
            }
            if run.background != 0 {
                attributes[.backgroundColor] = argbToNSColor(run.background)
            }
            attr.append(NSAttributedString(string: run.text, attributes: attributes))
        }
        return attr
    }

    private static let installedFontNames: Set<String> = {
        var names = Set(NSFontManager.shared.availableFontFamilies)
        names.formUnion(NSFontManager.shared.availableFonts)
        return Set(names.map { $0.lowercased() })
    }()

    private static func existingNSFont(name: String, size: CGFloat) -> NSFont? {
        guard name == "PingFang SC" || installedFontNames.contains(name.lowercased()) else {
            return nil
        }
        return NSFont(name: name, size: size)
    }

    public static func resolveNSFont(face: String, size: CGFloat, bold: Bool, italic: Bool, weight: Int = 0) -> NSFont {
        let trimmed = face.trimmingCharacters(in: .whitespacesAndNewlines)
        let key = "\(trimmed)#\(size)#\(bold)#\(italic)#\(weight)"
        fontCacheLock.lock()
        if let cached = fontCache.value(forKey: key) {
            fontCacheLock.unlock()
            return cached
        }
        fontCacheLock.unlock()

        let lower = trimmed.lowercased()
        let targetWeight = mapFontWeight(weight: weight, bold: bold, lowerFace: lower)
        let effectiveBold = bold || targetWeight == .bold || targetWeight == .heavy || targetWeight == .black || weight >= 600

        var font: NSFont?
        if !trimmed.isEmpty {
            font = existingNSFont(name: trimmed, size: size)
            if font == nil && (lower.contains("fangsong") || lower.contains("仿宋")) {
                font = existingNSFont(name: "STFangsong", size: size) ?? existingNSFont(name: "Songti SC", size: size) ?? existingNSFont(name: "Times New Roman", size: size)
            } else if font == nil && (lower.contains("song") || lower.contains("宋体") || lower.contains("mincho") || lower.contains("simsun") || lower.contains("source han serif") || lower.contains("noto serif")) {
                font = existingNSFont(name: "Songti SC", size: size) ?? existingNSFont(name: "STSong", size: size) ?? existingNSFont(name: "Times New Roman", size: size) ?? existingNSFont(name: "Georgia", size: size)
            } else if font == nil && (lower.contains("times") || lower.contains("georgia") || lower.contains("cambria") || lower.contains("palatino") || lower.contains("garamond") || (lower.contains("serif") && !lower.contains("sans"))) {
                font = existingNSFont(name: "Times New Roman", size: size) ?? existingNSFont(name: "Georgia", size: size)
            } else if font == nil && (lower.contains("mono") || lower.contains("consolas") || lower.contains("courier") || lower.contains("menlo") || lower.contains("monaco") || lower.contains("fira code") || lower.contains("jetbrains")) {
                font = NSFont.monospacedSystemFont(ofSize: size, weight: targetWeight)
            } else if font == nil && (lower.contains("kai") || lower.contains("楷") || lower.contains("lisu") || lower.contains("隶书") || lower.contains("cursive") || lower.contains("comic")) {
                font = existingNSFont(name: "Kaiti SC", size: size) ?? existingNSFont(name: "STKaiti", size: size) ?? existingNSFont(name: "Comic Sans MS", size: size)
            } else if font == nil && (lower.contains("hei") || lower.contains("黑") || lower.contains("yahei") || lower.contains("雅黑") || lower.contains("dengxian") || lower.contains("等线") || lower.contains("youyuan") || lower.contains("幼圆") || lower.contains("source han sans") || lower.contains("noto sans")) {
                font = existingNSFont(name: "PingFang SC", size: size)
            }
        }

        var resolved = font ?? NSFont.systemFont(ofSize: size, weight: targetWeight)
        var traits: NSFontTraitMask = []
        if effectiveBold { traits.insert(.boldFontMask) }
        if italic { traits.insert(.italicFontMask) }
        if !traits.isEmpty {
            resolved = NSFontManager.shared.convert(resolved, toHaveTrait: traits)
        }

        fontCacheLock.lock()
        let cached = fontCache.insert(resolved, forKey: key)
        fontCacheLock.unlock()

        return cached
    }

    public static func computeLineHeight(para: OfficeParagraph, naturalHeight: CGFloat) -> CGFloat {
        switch para.lineSpacingRule {
        case .exact:
            return max(1, para.lineSpacing > 0 ? para.lineSpacing : naturalHeight)
        case .atLeast:
            return max(naturalHeight, para.lineSpacing > 0 ? para.lineSpacing : naturalHeight)
        case .auto:
            let factor = para.lineSpacing > 0 ? para.lineSpacing : 1.0
            return max(1, naturalHeight * factor)
        }
    }

    // MARK: - 全文检索高亮矩形计算

    private static func localizeObstacles(
        _ obstacles: [DocxWrapObstacle],
        originX: CGFloat,
        originY: CGFloat
    ) -> [DocxWrapObstacle] {
        obstacles.compactMap { obs in
            guard obs.bottom > originY else { return nil }
            return DocxWrapObstacle(
                left: obs.left - originX,
                right: obs.right - originX,
                top: obs.top - originY,
                bottom: obs.bottom - originY,
                side: obs.side
            )
        }
    }

    private static func pruneObstacles(_ obstacles: inout [DocxWrapObstacle], aboveY y: CGFloat) {
        obstacles.removeAll { $0.bottom <= y }
    }

    private static func maxObstacleBottom(_ obstacles: [DocxWrapObstacle]) -> CGFloat {
        obstacles.reduce(0) { max($0, $1.bottom) }
    }

    private static func layoutDocxBand(
        _ blocks: [OfficeElement],
        baseElementIndex: Int,
        docW: CGFloat,
        marginL: CGFloat,
        availW: CGFloat
    ) -> (placements: [DocxBlockPlacement], height: CGFloat) {
        var result: [DocxBlockPlacement] = []
        var curY: CGFloat = 0
        var maxBottom: CGFloat = 0
        for (offset, block) in blocks.enumerated() {
            let isFloating = block.wrapMode != .inline
            let elW: CGFloat
            if isFloating {
                let rawW: CGFloat
                if block.width > 0 {
                    rawW = block.width
                } else if !block.textWrap && !block.paragraphs.isEmpty {
                    let padding = max(0, block.padding)
                    rawW = measureParagraphsMaxLineWidth(block.paragraphs, maxWidth: docW) + padding * 2
                } else if block.type == .text {
                    rawW = min(availW, 240)
                } else {
                    rawW = 80
                }
                elW = min(docW, max(1, rawW))
            } else if block.width > 0 {
                elW = min(availW, block.width)
            } else if !block.textWrap && !block.paragraphs.isEmpty {
                let padding = max(0, block.padding)
                elW = min(availW, max(1, measureParagraphsMaxLineWidth(block.paragraphs, maxWidth: availW) + padding * 2))
            } else {
                elW = availW
            }
            let blockMaxW = isFloating ? docW : availW
            var elH = block.height
            if elH > 0 {
                if block.width > blockMaxW && block.width > 0 {
                    elH = block.height * (elW / block.width)
                }
            } else if block.type == .line {
                elH = 0
            } else if block.type == .table && !block.rows.isEmpty {
                var tbl = block
                tbl.width = elW
                elH = measureTableHeight(element: tbl)
            } else if !block.paragraphs.isEmpty {
                let padding = max(0, block.padding)
                let availTextW = max(1, elW - padding * 2)
                let wrap = resolveDocxTextWrap(for: block, isFloating: isFloating)
                elH = measureParagraphsHeight(block.paragraphs, availableWidth: availTextW, wrap: wrap) + (block.type == .text ? padding * 2 : max(8, padding * 2))
            } else {
                elH = 24
            }
            let blockX: CGFloat
            switch block.horizontalAlign {
            case 1: blockX = marginL
            case 2: blockX = max(0, marginL + (availW - elW) / 2.0)
            case 3: blockX = max(0, marginL + availW - elW)
            default: blockX = isFloating ? max(0, min(max(0, docW - elW), block.x)) : marginL
            }
            let yPos = isFloating ? max(0, block.anchorVRelative == .page ? block.y : curY + block.y) : curY
            let frame = CGRect(x: blockX, y: yPos, width: elW, height: elH)
            result.append(DocxBlockPlacement(
                elementIndex: baseElementIndex + offset,
                element: block,
                frame: frame,
                isFloating: isFloating,
                behindDoc: block.behindDoc,
                obstacles: []
            ))
            if !isFloating {
                curY += elH + (block.type == .text ? 0 : 4)
            }
            maxBottom = max(maxBottom, frame.maxY)
        }
        return (result, maxBottom)
    }

    private static func resolveCharacterAnchorPoint(
        in block: OfficeElement,
        frame: CGRect,
        charOffset: Int,
        obstacles: [DocxWrapObstacle]
    ) -> (x: CGFloat, lineTopY: CGFloat)? {
        guard block.type == .text, !block.paragraphs.isEmpty else { return nil }
        let padding = max(0, block.padding)
        let availableWidth = max(1, frame.width - padding * 2)
        let wrap = resolveDocxTextWrap(for: block, isFloating: false)
        let lines = layoutParagraphs(block.paragraphs, availableWidth: availableWidth, wrap: wrap, obstacles: obstacles)
        guard !lines.isEmpty else { return nil }

        let clampedOffset = max(0, charOffset)
        var curY = frame.minY + padding
        var targetLine: LaidOutLine?
        var targetLineTopY = curY
        var targetIndex = clampedOffset

        for line in lines where line.paraIndex == 0 {
            curY += line.before
            let start = line.localCharRange.location
            let end = start + line.localCharRange.length
            targetLine = line
            targetLineTopY = curY
            targetIndex = min(clampedOffset, end)
            if clampedOffset < end || line.isLast {
                break
            }
            curY += line.height + line.after
        }

        guard let line = targetLine else { return nil }
        let lineAvailW = max(1, availableWidth - line.leftIndent - line.rightIndent)
        var lineX = frame.minX + padding + line.leftIndent
        if line.alignment == 1 {
            lineX += (lineAvailW - line.width) / 2.0
        } else if line.alignment == 2 {
            lineX += lineAvailW - line.width
        }
        let drawLine: CTLine
        if line.alignment == 3 && !line.isLast, let justified = CTLineCreateJustifiedLine(line.ctLine, 1.0, Double(lineAvailW)) {
            drawLine = justified
        } else {
            drawLine = line.ctLine
        }
        let offsetX = CGFloat(CTLineGetOffsetForStringIndex(drawLine, targetIndex, nil))
        return (x: lineX + offsetX, lineTopY: targetLineTopY)
    }

    private static func shiftPlacements(_ items: [DocxBlockPlacement], dy: CGFloat) -> [DocxBlockPlacement] {
        items.map { item in
            DocxBlockPlacement(
                elementIndex: item.elementIndex,
                element: item.element,
                frame: item.frame.offsetBy(dx: 0, dy: dy),
                isFloating: item.isFloating,
                behindDoc: item.behindDoc,
                obstacles: item.obstacles
            )
        }
    }

    public static func layoutDocxBlocks(
        in doc: OfficeDocument,
        maxHeight: CGFloat? = nil
    ) -> DocxLayoutPlan {
        guard doc.kind == .docx else {
            return DocxLayoutPlan(placements: [], zOrder: [], yOffsets: [], contentHeight: 0, pageHeight: 792, pages: [])
        }

        let docW = doc.width > 0 ? doc.width : 595
        let pageH: CGFloat = doc.pageHeight > 0 ? doc.pageHeight : round(docW * 1.414)
        let pageStride = pageH + docxPageGap
        let marginL: CGFloat = doc.marginLeft > 0 ? doc.marginLeft : 24
        let marginR: CGFloat = doc.marginRight > 0 ? doc.marginRight : 24
        let marginTop: CGFloat = doc.marginTop > 0 ? doc.marginTop : 24
        let marginBottom: CGFloat = doc.marginBottom > 0 ? doc.marginBottom : 24
        let availW = max(100, docW - marginL - marginR)

        let headerBand = layoutDocxBand(doc.headerBlocks, baseElementIndex: 0, docW: docW, marginL: marginL, availW: availW)
        let footerBaseIdx = doc.headerBlocks.count + doc.blocks.count
        let footerBand = layoutDocxBand(doc.footerBlocks, baseElementIndex: footerBaseIdx, docW: docW, marginL: marginL, availW: availW)

        let headerTopRel: CGFloat = doc.headerDistance > 0 ? min(doc.headerDistance, max(16, marginTop * 0.65)) : 16
        let footerDistRel: CGFloat = doc.footerDistance > 0 ? min(doc.footerDistance, max(16, marginBottom * 0.65)) : 16
        var contentTopRel = doc.headerBlocks.isEmpty ? marginTop : max(marginTop, headerTopRel + headerBand.height + 8)
        var contentBottomRel = pageH - (doc.footerBlocks.isEmpty ? marginBottom : max(marginBottom, footerDistRel + footerBand.height + 8))
        if contentBottomRel - contentTopRel < 80 {
            contentTopRel = min(marginTop, pageH * 0.15)
            contentBottomRel = pageH - min(marginBottom, pageH * 0.15)
        }

        let totalCount = doc.headerBlocks.count + doc.blocks.count + doc.footerBlocks.count
        var placements: [DocxBlockPlacement] = []
        placements.reserveCapacity(totalCount)
        var behindIndices: [Int] = []
        var flowIndices: [Int] = []
        var frontIndices: [Int] = []

        // 首页页眉写入 placements[0..<headerBlocks.count]，与全文检索索引严格对齐
        let firstHeaderPlacements = shiftPlacements(headerBand.placements, dy: headerTopRel)
        for p in firstHeaderPlacements {
            let idx = placements.count
            placements.append(p)
            if p.isFloating && p.behindDoc { behindIndices.append(idx) }
            else if p.isFloating { frontIndices.append(idx) }
            else { flowIndices.append(idx) }
        }

        var pageIdx = 0
        var pageOriginY: CGFloat = 0
        var curY: CGFloat = contentTopRel
        var pageHasBody = false
        var activeObstacles: [DocxWrapObstacle] = []
        var pageBehind: [[Int]] = [[]]
        var pageFlow: [[Int]] = [[]]
        var pageFront: [[Int]] = [[]]
        var pageTableSlices: [[Int: DocxTableSlice]] = [[:]]
        var tableSlicesByPlacement: [Int: [DocxTableSlice]] = [:]
        var pendingAnchors: [(placementIndex: Int, pageIndex: Int, behindDoc: Bool)] = []
        var maxBottom: CGFloat = pageH
        let outlineBlockIndices = Set(doc.outline.map { Int($0.blockIndex) })

        func safeTableCutIndices(merges: [OfficeCellRange], numRows: Int) -> [Int] {
            var cuts: [Int] = []
            for r in 1..<numRows {
                let blocked = merges.contains { $0.startRow < r && $0.endRow >= r }
                if !blocked {
                    cuts.append(r)
                }
            }
            cuts.append(numRows)
            return cuts
        }

        func estimateNextBlockKeepHeight(after bodyIndex: Int) -> CGFloat {
            let nextIdx = bodyIndex + 1
            guard nextIdx < doc.blocks.count else { return 0 }
            let nextBlock = doc.blocks[nextIdx]
            guard nextBlock.wrapMode == .inline else { return 0 }
            let nextW: CGFloat = nextBlock.width > 0 ? min(availW, nextBlock.width) : availW
            if nextBlock.type == .table && !nextBlock.rows.isEmpty {
                var tbl = nextBlock
                tbl.width = nextW
                let geom = computeTableGeometry(element: tbl)
                let keepRows = min(2, nextBlock.rows.count)
                return min(100, geom.rowTops[keepRows])
            }
            if nextBlock.height > 0 {
                let scaled = (nextBlock.width > availW && nextBlock.width > 0) ? nextBlock.height * (nextW / nextBlock.width) : nextBlock.height
                return min(72, scaled)
            }
            if !nextBlock.paragraphs.isEmpty {
                let padding = max(0, nextBlock.padding)
                let h = measureParagraphsHeight(
                    nextBlock.paragraphs,
                    availableWidth: max(1, nextW - padding * 2),
                    wrap: resolveDocxTextWrap(for: nextBlock, isFloating: false)
                ) + (nextBlock.type == .text ? padding * 2 : max(8, padding * 2))
                return min(60, h)
            }
            return 0
        }

        func advancePage() {
            if !activeObstacles.isEmpty {
                activeObstacles.removeAll()
            }
            pageIdx += 1
            pageOriginY = CGFloat(pageIdx) * pageStride
            curY = pageOriginY + contentTopRel
            pageHasBody = false
            pageBehind.append([])
            pageFlow.append([])
            pageFront.append([])
            pageTableSlices.append([:])
        }

        var globalIndex = doc.headerBlocks.count
        for (bodyIndex, block) in doc.blocks.enumerated() {
            let isFloating = block.wrapMode != .inline
            if let limitY = maxHeight, !isFloating && curY >= limitY - 16 {
                break
            }

            if !isFloating && block.pageBreakBefore && pageHasBody {
                advancePage()
                if let limitY = maxHeight, curY >= limitY - 16 {
                    break
                }
            }

            if !isFloating {
                pruneObstacles(&activeObstacles, aboveY: curY)
                if block.type == .table && !activeObstacles.isEmpty {
                    curY = max(curY, maxObstacleBottom(activeObstacles) + 8)
                    activeObstacles.removeAll()
                }
            }

            let elW: CGFloat
            if isFloating {
                let rawW: CGFloat
                if block.width > 0 {
                    rawW = block.width
                } else if !block.textWrap && !block.paragraphs.isEmpty {
                    let padding = max(0, block.padding)
                    rawW = measureParagraphsMaxLineWidth(block.paragraphs, maxWidth: docW) + padding * 2
                } else if block.type == .text {
                    rawW = min(availW, 240)
                } else {
                    rawW = 80
                }
                elW = min(docW, max(1, rawW))
            } else if block.width > 0 {
                elW = min(availW, block.width)
            } else if !block.textWrap && !block.paragraphs.isEmpty {
                let padding = max(0, block.padding)
                elW = min(availW, max(1, measureParagraphsMaxLineWidth(block.paragraphs, maxWidth: availW) + padding * 2))
            } else {
                elW = availW
            }

            let blockMaxWidth = isFloating ? docW : availW
            var elH = block.height
            if elH > 0 {
                if block.width > blockMaxWidth && block.width > 0 {
                    elH = block.height * (elW / block.width)
                }
            } else if block.type == .line {
                elH = 0
            } else if block.type == .table {
                if block.rows.isEmpty {
                    elH = 0
                } else {
                    var tbl = block
                    tbl.width = elW
                    elH = measureTableHeight(element: tbl)
                }
            }

            if isFloating {
                if elH <= 0 && block.type != .line {
                    if !block.paragraphs.isEmpty {
                        let padding = max(0, block.padding)
                        let availTextW = max(1, elW - padding * 2)
                        elH = measureParagraphsHeight(block.paragraphs, availableWidth: availTextW, wrap: block.textWrap) + max(8, padding * 2)
                    } else {
                        elH = 80
                    }
                }

                let floatX: CGFloat
                switch block.horizontalAlign {
                case 1:
                    floatX = marginL
                case 2:
                    floatX = max(0, marginL + (availW - elW) / 2.0)
                case 3:
                    floatX = max(0, marginL + availW - elW)
                default:
                    if block.anchorHRelative == .character {
                        floatX = max(0, min(max(0, docW - elW), marginL + block.x))
                    } else {
                        floatX = max(0, min(max(0, docW - elW), block.x))
                    }
                }

                // page/margin 参照直接相对页顶计算；paragraph/line 参照保留负偏移，仅以当前页顶为下界
                let rawFloatY: CGFloat
                if block.anchorVRelative == .page {
                    rawFloatY = pageOriginY + block.y
                } else {
                    rawFloatY = curY + block.y
                }
                let floatY = max(pageOriginY, rawFloatY)
                let placedY: CGFloat
                if block.wrapMode == .topAndBottom {
                    let clearY = max(curY, maxObstacleBottom(activeObstacles))
                    placedY = max(floatY, clearY + max(0, block.distTop))
                    curY = max(curY, placedY + elH + max(0, block.distBottom) + 8)
                    pruneObstacles(&activeObstacles, aboveY: curY)
                } else {
                    placedY = floatY
                    if block.wrapMode != .none {
                        let obsTop = placedY - max(0, block.distTop)
                        let obsBottom = placedY + elH + max(0, block.distBottom)
                        let obsLeft = floatX - max(0, block.distLeft)
                        let obsRight = floatX + elW + max(0, block.distRight)
                        let side: DocxWrapSide
                        if block.horizontalAlign == 1 {
                            side = .left
                        } else if block.horizontalAlign == 3 {
                            side = .right
                        } else {
                            side = (floatX + elW * 0.5 <= marginL + availW * 0.5) ? .left : .right
                        }
                        if obsLeft <= marginL + 40 && obsRight >= marginL + availW - 40 {
                            curY = max(curY, obsBottom + 8)
                            pruneObstacles(&activeObstacles, aboveY: curY)
                        } else {
                            activeObstacles.append(DocxWrapObstacle(
                                left: obsLeft,
                                right: obsRight,
                                top: obsTop,
                                bottom: obsBottom,
                                side: side
                            ))
                        }
                    }
                }

                let frame = CGRect(x: floatX, y: placedY, width: elW, height: elH)
                let placementIdx = placements.count
                placements.append(DocxBlockPlacement(
                    elementIndex: globalIndex,
                    element: block,
                    frame: frame,
                    isFloating: true,
                    behindDoc: block.behindDoc,
                    obstacles: []
                ))
                if block.behindDoc {
                    behindIndices.append(placementIdx)
                    pageBehind[pageIdx].append(placementIdx)
                } else {
                    frontIndices.append(placementIdx)
                    pageFront[pageIdx].append(placementIdx)
                }
                if block.wrapMode == .none && (
                    block.anchorHRelative == .character
                    || block.anchorVRelative == .line
                    || block.y < 0
                ) {
                    pendingAnchors.append((placementIndex: placementIdx, pageIndex: pageIdx, behindDoc: block.behindDoc))
                }
                pageHasBody = true
                maxBottom = max(maxBottom, frame.maxY)
            } else {
                let blockX: CGFloat
                switch block.horizontalAlign {
                case 2:
                    blockX = marginL + max(0, (availW - elW) / 2.0)
                case 3:
                    blockX = marginL + max(0, availW - elW)
                default:
                    blockX = marginL
                }
                if !activeObstacles.isEmpty && block.type != .text {
                    var clearBottom = curY
                    for obs in activeObstacles {
                        if blockX < obs.right && blockX + elW > obs.left {
                            clearBottom = max(clearBottom, obs.bottom + 8)
                        }
                    }
                    if clearBottom > curY {
                        curY = clearBottom
                        pruneObstacles(&activeObstacles, aboveY: curY)
                    }
                }

                func measureInlineBlock(at y: CGFloat, obstacles: [DocxWrapObstacle]) -> (CGFloat, [DocxWrapObstacle]) {
                    if elH > 0 || block.type == .line || (block.type == .table && block.rows.isEmpty) {
                        return (elH, [])
                    }
                    guard !block.paragraphs.isEmpty else { return (80, []) }
                    let padding = max(0, block.padding)
                    let availTextW = max(1, elW - padding * 2)
                    let wrap = resolveDocxTextWrap(for: block, isFloating: false)
                    var localObs: [DocxWrapObstacle] = []
                    if block.type == .text && !obstacles.isEmpty {
                        localObs = localizeObstacles(
                            obstacles,
                            originX: blockX + padding,
                            originY: y + padding
                        )
                    }
                    let measuredH = measureParagraphsHeight(
                        block.paragraphs,
                        availableWidth: availTextW,
                        wrap: wrap,
                        obstacles: localObs
                    ) + (block.type == .text ? padding * 2 : max(8, padding * 2))
                    return (measuredH, localObs)
                }

                var (finalH, localObstacles) = measureInlineBlock(at: curY, obstacles: activeObstacles)
                let remainingOnPage = (pageOriginY + contentBottomRel) - curY

                // 跨页表格按安全行边界拆分，绝不在单行内部硬截断，也不把整张长表盲目推到下一页留大白。
                if block.type == .table && !block.rows.isEmpty && block.rows.count > 1 && finalH > remainingOnPage {
                    var tbl = block
                    tbl.width = elW
                    let geom = computeTableGeometry(element: tbl)
                    let numRows = block.rows.count
                    let cuts = safeTableCutIndices(merges: block.merges, numRows: numRows)

                    let placementIdx = placements.count
                    var firstSliceFrame: CGRect? = nil
                    var slices: [DocxTableSlice] = []
                    var startRow = 0
                    let minFirstChunkEnd = cuts.first(where: { $0 >= min(2, numRows) }) ?? cuts[0]

                    while startRow < numRows {
                        if let limitY = maxHeight, curY >= limitY - 16 {
                            break
                        }
                        let availNow = (pageOriginY + contentBottomRel) - curY
                        let rowY0 = geom.rowTops[startRow]
                        // 当前页已有内容且连「表头 + 首行」都放不下时，先整块换页
                        if startRow == 0 && pageHasBody {
                            let minH = geom.rowTops[minFirstChunkEnd] - rowY0
                            if minH > availNow {
                                advancePage()
                                continue
                            }
                        }
                        var chosenEnd: Int? = nil
                        for cut in cuts where cut > startRow {
                            let h = geom.rowTops[cut] - rowY0
                            if h <= availNow {
                                chosenEnd = cut
                            } else {
                                break
                            }
                        }
                        let endRow: Int
                        if let chosenEnd {
                            endRow = chosenEnd
                        } else if pageHasBody {
                            advancePage()
                            continue
                        } else {
                            // 单个不可拆分的合并组或超高行超过整页高度时，按最小安全边界推进避免死循环
                            endRow = cuts.first(where: { $0 > startRow }) ?? numRows
                        }
                        let sliceH = geom.rowTops[endRow] - rowY0
                        let slice = DocxTableSlice(
                            rowRange: startRow..<endRow,
                            originY: curY,
                            height: sliceH,
                            isFirstSlice: startRow == 0,
                            isLastSlice: endRow == numRows
                        )
                        if firstSliceFrame == nil {
                            firstSliceFrame = CGRect(x: blockX, y: curY, width: elW, height: finalH)
                        }
                        slices.append(slice)
                        pageTableSlices[pageIdx][placementIdx] = slice
                        pageFlow[pageIdx].append(placementIdx)
                        pageHasBody = true
                        curY += sliceH + 8
                        maxBottom = max(maxBottom, curY)
                        startRow = endRow
                        if startRow < numRows {
                            advancePage()
                        }
                    }

                    if let frame = firstSliceFrame {
                        placements.append(DocxBlockPlacement(
                            elementIndex: globalIndex,
                            element: block,
                            frame: frame,
                            isFloating: false,
                            behindDoc: false,
                            obstacles: []
                        ))
                        flowIndices.append(placementIdx)
                        tableSlicesByPlacement[placementIdx] = slices
                    }
                    globalIndex += 1
                    continue
                }

                // 标题与后续块首部同页保护（keep-with-next），避免标题孤零零留在页尾
                let keepNextH = outlineBlockIndices.contains(bodyIndex) ? estimateNextBlockKeepHeight(after: bodyIndex) : 0
                if pageHasBody && (curY - pageOriginY) + finalH + keepNextH > contentBottomRel {
                    advancePage()
                    if let limitY = maxHeight, curY >= limitY - 16 {
                        break
                    }
                    (finalH, localObstacles) = measureInlineBlock(at: curY, obstacles: activeObstacles)
                }

                let frame = CGRect(x: blockX, y: curY, width: elW, height: finalH)
                let placementIdx = placements.count
                placements.append(DocxBlockPlacement(
                    elementIndex: globalIndex,
                    element: block,
                    frame: frame,
                    isFloating: false,
                    behindDoc: false,
                    obstacles: localObstacles
                ))
                flowIndices.append(placementIdx)
                pageFlow[pageIdx].append(placementIdx)
                if !pendingAnchors.isEmpty && block.type == .text {
                    for pending in pendingAnchors {
                        let oldPlacement = placements[pending.placementIndex]
                        let pEl = oldPlacement.element
                        let pFrame = oldPlacement.frame
                        let anchorPt: (x: CGFloat, lineTopY: CGFloat)? = (
                            pEl.anchorHRelative == .character || pEl.anchorVRelative == .line
                        ) ? resolveCharacterAnchorPoint(
                            in: block,
                            frame: frame,
                            charOffset: pEl.anchorCharOffset ?? 0,
                            obstacles: localObstacles
                        ) : nil

                        let resolvedX: CGFloat
                        if pEl.horizontalAlign == 0 && pEl.anchorHRelative == .character, let anchorPt {
                            resolvedX = max(0, min(max(0, docW - pFrame.width), anchorPt.x + pEl.x))
                        } else {
                            resolvedX = pFrame.minX
                        }

                        let resolvedY: CGFloat
                        switch pEl.anchorVRelative {
                        case .page:
                            resolvedY = max(pageOriginY, pageOriginY + pEl.y)
                        case .line:
                            let baseY = anchorPt?.lineTopY ?? frame.minY
                            resolvedY = max(pageOriginY, baseY + pEl.y)
                        case .paragraph:
                            resolvedY = max(pageOriginY, frame.minY + pEl.y)
                        }

                        let updatedFrame = CGRect(x: resolvedX, y: resolvedY, width: pFrame.width, height: pFrame.height)
                        placements[pending.placementIndex] = DocxBlockPlacement(
                            elementIndex: oldPlacement.elementIndex,
                            element: oldPlacement.element,
                            frame: updatedFrame,
                            isFloating: true,
                            behindDoc: oldPlacement.behindDoc,
                            obstacles: []
                        )
                        if pending.pageIndex != pageIdx {
                            if pending.behindDoc {
                                pageBehind[pending.pageIndex].removeAll { $0 == pending.placementIndex }
                                pageBehind[pageIdx].append(pending.placementIndex)
                            } else {
                                pageFront[pending.pageIndex].removeAll { $0 == pending.placementIndex }
                                pageFront[pageIdx].append(pending.placementIndex)
                            }
                        }
                        maxBottom = max(maxBottom, updatedFrame.maxY)
                    }
                    pendingAnchors.removeAll()
                }
                pageHasBody = true
                // 普通 DOCX 文本块已自带段前/段后距与精确行高，不再额外叠加固定 8pt 段间空隙
                curY += finalH + (block.type == .text ? 0 : 8)
                maxBottom = max(maxBottom, curY)
            }

            globalIndex += 1
        }

        let totalPages = max(1, pageIdx + 1)
        let lastPageOriginY = CGFloat(totalPages - 1) * pageStride
        let footerOffsetInPage = max(contentBottomRel + 4, pageH - footerDistRel - footerBand.height)
        let lastFooterPlacements = shiftPlacements(footerBand.placements, dy: lastPageOriginY + footerOffsetInPage)
        for p in lastFooterPlacements {
            let idx = placements.count
            placements.append(p)
            if p.isFloating && p.behindDoc { behindIndices.append(idx) }
            else if p.isFloating { frontIndices.append(idx) }
            else { flowIndices.append(idx) }
        }

        var pages: [DocxPageFrame] = []
        pages.reserveCapacity(totalPages)
        for p in 0..<totalPages {
            let originY = CGFloat(p) * pageStride
            let pageFrame = CGRect(x: 0, y: originY, width: docW, height: pageH)
            let headers = shiftPlacements(headerBand.placements, dy: originY + headerTopRel)
            let footers = shiftPlacements(footerBand.placements, dy: originY + footerOffsetInPage)
            let bodyOrdered = pageBehind[p] + pageFlow[p] + pageFront[p]
            pages.append(DocxPageFrame(
                pageIndex: p,
                frame: pageFrame,
                headerPlacements: headers,
                bodyIndices: bodyOrdered,
                footerPlacements: footers,
                tableSlices: pageTableSlices[p]
            ))
        }

        let totalHeight = max(
            CGFloat(totalPages) * pageH + CGFloat(max(0, totalPages - 1)) * docxPageGap,
            maxBottom + marginBottom
        )
        return DocxLayoutPlan(
            placements: placements,
            zOrder: behindIndices + flowIndices + frontIndices,
            yOffsets: placements.map { $0.frame.minY },
            contentHeight: totalHeight,
            pageHeight: pageH,
            pages: pages,
            tableSlicesByPlacement: tableSlicesByPlacement
        )
    }

    public static func drawDocxPlacement(
        in ctx: CGContext,
        placement: DocxBlockPlacement,
        images: [String: CGImage],
        tableSlice: DocxTableSlice? = nil
    ) {
        var el = placement.element
        el.x = 0
        el.y = 0
        el.width = placement.frame.width
        el.height = tableSlice?.height ?? placement.frame.height
        if !placement.isFloating && el.type == .text {
            el.textWrap = resolveDocxTextWrap(for: placement.element, isFloating: false)
        }

        ctx.saveGState()
        let drawY = tableSlice?.originY ?? placement.frame.minY
        ctx.translateBy(x: placement.frame.minX, y: drawY)
        if let tableSlice, el.type == .table && !el.rows.isEmpty {
            drawTable(in: ctx, element: el, images: images, rowRange: tableSlice.rowRange)
        } else if el.type == .text && !placement.obstacles.isEmpty {
            if el.transform.count >= 6 {
                let m = el.transform
                ctx.concatenate(CGAffineTransform(a: m[0], b: m[1], c: m[2], d: m[3], tx: m[4], ty: m[5]))
            }
            if let fillColor = argbToCGColor(el.fill) {
                ctx.setFillColor(fillColor)
                ctx.fill(CGRect(x: 0, y: 0, width: max(0, el.width), height: max(0, el.height)))
            }
            drawParagraphs(in: ctx, element: el, obstacles: placement.obstacles)
        } else {
            drawElement(in: ctx, element: el, images: images)
        }
        ctx.restoreGState()
    }

    public static func computeDocxBlockYOffsets(in doc: OfficeDocument) -> [CGFloat] {
        layoutDocxBlocks(in: doc).yOffsets
    }

    public static func computeHighlightRects(
        for match: OfficeSearchMatch,
        in doc: OfficeDocument,
        docxBlockYOffsets: [CGFloat]? = nil,
        docxPlan: DocxLayoutPlan? = nil
    ) -> [CGRect] {
        switch doc.kind {
        case .docx:
            let plan = docxPlan ?? layoutDocxBlocks(in: doc)
            guard match.elementIndex >= 0 && match.elementIndex < plan.placements.count else { return [] }
            let placement = plan.placements[match.elementIndex]
            let block = placement.element
            let elW = placement.frame.width
            let elH = placement.frame.height
            let blockOriginX = placement.frame.minX
            let blockOriginY = placement.frame.minY

            if block.type == .table && !block.rows.isEmpty {
                guard let r = match.row, let c = match.column,
                      r >= 0, r < block.rows.count, c >= 0, c < block.rows[r].count else { return [] }
                let cellParas = block.rows[r][c]
                guard match.paragraphIndex >= 0 && match.paragraphIndex < cellParas.count else { return [] }
                var tbl = block
                tbl.width = elW
                let geom = computeTableGeometry(element: tbl)
                let cols = geom.cols
                let colX = geom.colX
                let rowTops = geom.rowTops
                guard cols > 0, r < rowTops.count - 1, c < colX.count - 1 else { return [] }

                let m = findMerge(block.merges, r: r, c: c)
                let anchorR = m?.startRow ?? r
                let anchorC = m?.startColumn ?? c
                let x1 = colX[anchorC]
                let x2 = m != nil ? colX[min(cols, m!.endColumn + 1)] : colX[anchorC + 1]
                let cellX = blockOriginX + x1
                let cellW = max(1, x2 - x1)
                let pad = cellPadding(element: block, row: anchorR, col: anchorC)
                let availCellW = max(1, cellW - pad.left - pad.right)
                let cellH = rowTops[min(block.rows.count, (m?.endRow ?? r) + 1)] - rowTops[anchorR]
                let contentHeight = measureCellContentHeight(
                    cellParas: cellParas,
                    availableWidth: availCellW,
                    wrap: true
                )
                // 文字存放在合并区域的锚点单元格，垂直对齐查询以 (anchorR, anchorC) 为准
                let vOffset = resolveCellVerticalOffset(
                    element: block,
                    row: anchorR,
                    col: anchorC,
                    cellHeight: cellH,
                    contentHeight: contentHeight
                )
                let rowOriginY = plan.tableRowYOffset(placementIndex: match.elementIndex, row: anchorR, fullRowTops: rowTops)
                let cellOrigin = CGPoint(x: cellX + pad.left, y: rowOriginY + vOffset)
                return charHighlightRects(
                    paragraphs: cellParas,
                    targetParagraphIndex: match.paragraphIndex,
                    startChar: match.startChar,
                    endChar: match.endChar,
                    availableWidth: availCellW,
                    wrap: true,
                    origin: cellOrigin
                )
            } else {
                guard match.paragraphIndex >= 0 && match.paragraphIndex < block.paragraphs.count else { return [] }
                let padding = max(0, block.padding)
                let availBlockW = max(1, elW - padding * 2)
                let wrap = resolveDocxTextWrap(for: block, isFloating: placement.isFloating)
                let totalH = measureParagraphsHeight(
                    block.paragraphs,
                    availableWidth: availBlockW,
                    wrap: wrap,
                    obstacles: placement.obstacles
                )
                var offsetY = padding
                let remaining = max(0, elH - padding * 2 - totalH)
                switch block.verticalAlignment {
                case .center:
                    offsetY += remaining / 2
                case .bottom:
                    offsetY += remaining
                case .top:
                    break
                }
                let localOrigin = CGPoint(x: padding, y: offsetY)
                let localRects = charHighlightRects(
                    paragraphs: block.paragraphs,
                    targetParagraphIndex: match.paragraphIndex,
                    startChar: match.startChar,
                    endChar: match.endChar,
                    availableWidth: availBlockW,
                    wrap: wrap,
                    origin: localOrigin,
                    obstacles: placement.obstacles
                )
                let blockAffine: CGAffineTransform
                if block.transform.count >= 6 {
                    let m = block.transform
                    blockAffine = CGAffineTransform(a: m[0], b: m[1], c: m[2], d: m[3], tx: m[4], ty: m[5])
                        .concatenating(CGAffineTransform(translationX: blockOriginX, y: blockOriginY))
                } else {
                    blockAffine = CGAffineTransform(translationX: blockOriginX, y: blockOriginY)
                }
                return localRects.map { $0.applying(blockAffine) }
            }

        case .pptx:
            guard match.pageIndex >= 0 && match.pageIndex < doc.pages.count else { return [] }
            var curY: CGFloat = 0
            for i in 0..<match.pageIndex {
                let pH = doc.pages[i].height > 0 ? doc.pages[i].height : 405
                curY += pH + 16
            }
            let page = doc.pages[match.pageIndex]
            guard match.elementIndex >= 0 && match.elementIndex < page.elements.count else { return [] }
            let el = page.elements[match.elementIndex]

            let affine: CGAffineTransform
            if el.transform.count >= 6 {
                let m = el.transform
                affine = CGAffineTransform(a: m[0], b: m[1], c: m[2], d: m[3], tx: m[4], ty: m[5] + curY)
            } else {
                affine = CGAffineTransform(translationX: el.x, y: el.y + curY)
            }

            if el.type == .table && !el.rows.isEmpty {
                guard let r = match.row, let c = match.column,
                      r >= 0, r < el.rows.count, c >= 0, c < el.rows[r].count else { return [] }
                let cellParas = el.rows[r][c]
                guard match.paragraphIndex >= 0 && match.paragraphIndex < cellParas.count else { return [] }
                let geom = computeTableGeometry(element: el)
                let cols = geom.cols
                let colX = geom.colX
                let rowTops = geom.rowTops
                guard cols > 0, r < rowTops.count - 1, c < colX.count - 1 else { return [] }

                let m = findMerge(el.merges, r: r, c: c)
                let anchorR = m?.startRow ?? r
                let anchorC = m?.startColumn ?? c
                let x1 = colX[anchorC]
                let x2 = m != nil ? colX[min(cols, m!.endColumn + 1)] : colX[anchorC + 1]
                let cellW = max(1, x2 - x1)
                let pad = cellPadding(element: el, row: anchorR, col: anchorC)
                let availCellW = max(1, cellW - pad.left - pad.right)
                let cellH = rowTops[min(el.rows.count, (m?.endRow ?? r) + 1)] - rowTops[anchorR]
                let contentHeight = measureCellContentHeight(
                    cellParas: cellParas,
                    availableWidth: availCellW,
                    wrap: true
                )
                // 文字存放在合并区域的锚点单元格，垂直对齐查询以 (anchorR, anchorC) 为准
                let vOffset = resolveCellVerticalOffset(
                    element: el,
                    row: anchorR,
                    col: anchorC,
                    cellHeight: cellH,
                    contentHeight: contentHeight
                )
                let cellOrigin = CGPoint(x: x1 + pad.left, y: rowTops[anchorR] + vOffset)
                let localRects = charHighlightRects(
                    paragraphs: cellParas,
                    targetParagraphIndex: match.paragraphIndex,
                    startChar: match.startChar,
                    endChar: match.endChar,
                    availableWidth: availCellW,
                    wrap: true,
                    origin: cellOrigin
                )
                return localRects.map { $0.applying(affine) }
            } else {
                guard match.paragraphIndex >= 0 && match.paragraphIndex < el.paragraphs.count else { return [] }
                let padding = max(0, el.padding)
                let availW = max(1, el.width - padding * 2)
                let totalH = measureParagraphsHeight(el.paragraphs, availableWidth: availW, wrap: el.textWrap)
                var offsetY = padding
                let remaining = max(0, el.height - padding * 2 - totalH)
                if el.verticalAlignment == .center {
                    offsetY += remaining / 2
                } else if el.verticalAlignment == .bottom {
                    offsetY += remaining
                }
                let origin = CGPoint(x: padding, y: offsetY)
                let localRects = charHighlightRects(
                    paragraphs: el.paragraphs,
                    targetParagraphIndex: match.paragraphIndex,
                    startChar: match.startChar,
                    endChar: match.endChar,
                    availableWidth: availW,
                    wrap: el.textWrap,
                    origin: origin
                )
                return localRects.map { $0.applying(affine) }
            }

        case .xlsx:
            guard match.pageIndex >= 0 && match.pageIndex < doc.sheets.count else { return [] }
            let sheet = doc.sheets[match.pageIndex]
            let (colOffsets, rowOffsets, _, _) = computeSheetExtents(sheet)
            let r = match.row ?? 0
            let c = match.column ?? 0
            guard r >= 0, r + 1 < rowOffsets.count, c >= 0, c + 1 < colOffsets.count else { return [] }

            if let g = sheet.geometry {
                for m in g.mergeRects {
                    if m.anchor == match.elementIndex {
                        return [CGRect(
                            x: m.left + sheetHeaderWidth,
                            y: m.top + sheetHeaderHeight,
                            width: max(1, m.right - m.left),
                            height: max(1, m.bottom - m.top)
                        )]
                    }
                }
            }
            let cellRect = CGRect(
                x: colOffsets[c],
                y: rowOffsets[r],
                width: max(1, colOffsets[c + 1] - colOffsets[c]),
                height: max(1, rowOffsets[r + 1] - rowOffsets[r])
            )
            return [cellRect]
        }
    }

    private static func charHighlightRects(
        paragraphs: [OfficeParagraph],
        targetParagraphIndex: Int,
        startChar: Int,
        endChar: Int,
        availableWidth: CGFloat,
        wrap: Bool,
        origin: CGPoint,
        obstacles: [DocxWrapObstacle] = []
    ) -> [CGRect] {
        let lines = layoutParagraphs(paragraphs, availableWidth: availableWidth, wrap: wrap, obstacles: obstacles)
        var curY = origin.y
        var rects: [CGRect] = []
        for line in lines {
            curY += line.before
            if line.paraIndex == targetParagraphIndex {
                let lineStart = line.localCharRange.location
                let lineEnd = lineStart + line.localCharRange.length
                let selStart = max(startChar, lineStart)
                let selEnd = min(endChar, lineEnd)

                if selStart < selEnd {
                    let lineAvailW = max(1, availableWidth - line.leftIndent - line.rightIndent)
                    var lineX = origin.x + line.leftIndent
                    if line.alignment == 1 {
                        lineX += (lineAvailW - line.width) / 2.0
                    } else if line.alignment == 2 {
                        lineX += lineAvailW - line.width
                    }

                    let effectiveLine: CTLine
                    if line.alignment == 3 && !line.isLast && !line.endsWithExplicitBreak,
                       let justified = CTLineCreateJustifiedLine(line.ctLine, 1.0, Double(lineAvailW)) {
                        effectiveLine = justified
                    } else {
                        effectiveLine = line.ctLine
                    }

                    let x1 = CTLineGetOffsetForStringIndex(effectiveLine, selStart - lineStart, nil)
                    let x2 = CTLineGetOffsetForStringIndex(effectiveLine, selEnd - lineStart, nil)
                    rects.append(CGRect(
                        x: lineX + min(x1, x2),
                        y: curY,
                        width: max(2.0, abs(x2 - x1)),
                        height: line.height
                    ))
                }
            } else if line.paraIndex > targetParagraphIndex {
                break
            }
            curY += line.height + line.after
        }
        return rects
    }

    // MARK: - XLSX 电子表格绘制（复用 Rust SheetGeometry 预计算偏移与合并区域）

    public static let sheetHeaderWidth: CGFloat = 42
    public static let sheetHeaderHeight: CGFloat = 22

    public static func computeSheetExtents(_ sheet: OfficeSheet) -> (colOffsets: [CGFloat], rowOffsets: [CGFloat], totalWidth: CGFloat, totalHeight: CGFloat) {
        if let g = sheet.geometry,
           g.columnOffsets.count == sheet.columnWidths.count + 1,
           g.rowOffsets.count == sheet.rowHeights.count + 1 {
            let colOff = g.columnOffsets.map { $0 + sheetHeaderWidth }
            let rowOff = g.rowOffsets.map { $0 + sheetHeaderHeight }
            return (colOff, rowOff, colOff.last ?? sheetHeaderWidth, rowOff.last ?? sheetHeaderHeight)
        }
        var colOff: [CGFloat] = [sheetHeaderWidth]
        for w in sheet.columnWidths {
            colOff.append((colOff.last ?? sheetHeaderWidth) + max(0, w))
        }
        var rowOff: [CGFloat] = [sheetHeaderHeight]
        for h in sheet.rowHeights {
            rowOff.append((rowOff.last ?? sheetHeaderHeight) + max(0, h))
        }
        return (colOff, rowOff, colOff.last ?? sheetHeaderWidth, rowOff.last ?? sheetHeaderHeight)
    }

    /// 冻结区占可用正文区的最大比例：超出后该轴冻结降级为不冻结，避免正文被冻结区挤没
    public static let MAX_FROZEN_RATIO: CGFloat = 0.75

    /// 一帧内的冻结几何结果（文档坐标系，与 `viewport` 同一套坐标）
    public struct SheetFreezePlan: Sendable, Equatable {
        /// 工作表声明的冻结行/列数（已按表维度钳位）
        public let frozenRows: Int
        public let frozenColumns: Int
        /// 经视口占比保护后的有效冻结行/列数
        public let effectiveRows: Int
        public let effectiveColumns: Int
        /// 文档坐标系下的滚动量（viewport 原点小于 0 时按 0 处理）
        public let scrollX: CGFloat
        public let scrollY: CGFloat
        /// 冻结区左上角：等于表头右/下侧紧邻位置
        public let frozenOriginX: CGFloat
        public let frozenOriginY: CGFloat
        /// 冻结区在当前坐标系下的宽/高
        public let frozenDataWidth: CGFloat
        public let frozenDataHeight: CGFloat
        /// 冻结边界
        public let frozenRight: CGFloat
        public let frozenBottom: CGFloat
        /// 可滚动右/下边界
        public let bodyMaxRight: CGFloat
        public let bodyMaxBottom: CGFloat
        /// 表头左/上边界（文档坐标系下的固定表头起点）
        public let headerLeft: CGFloat
        public let headerTop: CGFloat

        /// 是否启用了任一轴的冻结
        public var hasFrozen: Bool { effectiveRows > 0 || effectiveColumns > 0 }
    }

    /// 单个绘制象限：行列范围、裁剪区域与内容平移量
    public struct SheetQuadrant: Sendable, Equatable {
        public let rowRange: Range<Int>
        public let columnRange: Range<Int>
        public let clip: CGRect
        public let translateX: CGFloat
        public let translateY: CGFloat
    }

    /// 计算冻结几何：按 X/Y 轴独立执行视口占比保护，两轴互不影响
    public static func resolveFreezePlan(
        frozenRows: Int,
        frozenColumns: Int,
        rowCount: Int,
        columnCount: Int,
        frozenDataWidth: CGFloat,
        frozenDataHeight: CGFloat,
        totalWidth: CGFloat,
        totalHeight: CGFloat,
        viewport: CGRect
    ) -> SheetFreezePlan {
        let scrollX = max(0, viewport.minX)
        let scrollY = max(0, viewport.minY)
        let frozenOriginX = sheetHeaderWidth + scrollX
        let frozenOriginY = sheetHeaderHeight + scrollY
        // 扣除表头后的可用正文区
        let availBodyW = max(0, viewport.width - sheetHeaderWidth)
        let availBodyH = max(0, viewport.height - sheetHeaderHeight)
        let rows = min(max(0, frozenRows), max(0, rowCount))
        let columns = min(max(0, frozenColumns), max(0, columnCount))
        let dataW = max(0, frozenDataWidth)
        let dataH = max(0, frozenDataHeight)
        // 高倍缩放或小窗口下冻结区可能占满视口，此时仅取消超限的那个轴
        let effectiveColumns = (columns == 0 || availBodyW <= 0 || dataW > availBodyW * MAX_FROZEN_RATIO) ? 0 : columns
        let effectiveRows = (rows == 0 || availBodyH <= 0 || dataH > availBodyH * MAX_FROZEN_RATIO) ? 0 : rows
        let effectiveWidth = effectiveColumns > 0 ? dataW : 0
        let effectiveHeight = effectiveRows > 0 ? dataH : 0
        return SheetFreezePlan(
            frozenRows: rows,
            frozenColumns: columns,
            effectiveRows: effectiveRows,
            effectiveColumns: effectiveColumns,
            scrollX: scrollX,
            scrollY: scrollY,
            frozenOriginX: frozenOriginX,
            frozenOriginY: frozenOriginY,
            frozenDataWidth: effectiveWidth,
            frozenDataHeight: effectiveHeight,
            frozenRight: frozenOriginX + effectiveWidth,
            frozenBottom: frozenOriginY + effectiveHeight,
            bodyMaxRight: min(totalWidth, viewport.maxX),
            bodyMaxBottom: min(totalHeight, viewport.maxY),
            headerLeft: scrollX,
            headerTop: scrollY
        )
    }

    /// 依据工作表冻结配置与当前视口计算冻结几何；冻结区尺寸取自 core 预计算的列/行前缀和
    public static func sheetFreezePlan(sheet: OfficeSheet, viewport: CGRect) -> SheetFreezePlan {
        let (colOffsets, rowOffsets, totalW, totalH) = computeSheetExtents(sheet)
        let frozenColumns = sheet.frozenColumns
        let frozenRows = sheet.frozenRows
        let dataW = frozenColumns > 0 && frozenColumns < colOffsets.count
            ? max(0, colOffsets[frozenColumns] - colOffsets[0])
            : 0
        let dataH = frozenRows > 0 && frozenRows < rowOffsets.count
            ? max(0, rowOffsets[frozenRows] - rowOffsets[0])
            : 0
        return resolveFreezePlan(
            frozenRows: frozenRows,
            frozenColumns: frozenColumns,
            rowCount: sheet.rowHeights.count,
            columnCount: sheet.columnWidths.count,
            frozenDataWidth: dataW,
            frozenDataHeight: dataH,
            totalWidth: totalW,
            totalHeight: totalH,
            viewport: viewport
        )
    }

    /// 切分最多 4 个互不重叠的绘制象限（从底到顶：滚动正文、冻结列、冻结行、交叉角）
    public static func sheetQuadrants(plan: SheetFreezePlan, rowCount: Int, columnCount: Int) -> [SheetQuadrant] {
        let rows = max(0, rowCount)
        let columns = max(0, columnCount)
        let frozenRows = min(plan.effectiveRows, rows)
        let frozenColumns = min(plan.effectiveColumns, columns)
        var quadrants: [SheetQuadrant] = []
        if frozenColumns < columns && frozenRows < rows {
            quadrants.append(SheetQuadrant(
                rowRange: frozenRows..<rows,
                columnRange: frozenColumns..<columns,
                clip: CGRect(
                    x: plan.frozenRight,
                    y: plan.frozenBottom,
                    width: max(0, plan.bodyMaxRight - plan.frozenRight),
                    height: max(0, plan.bodyMaxBottom - plan.frozenBottom)
                ),
                translateX: 0,
                translateY: 0
            ))
        }
        if frozenColumns > 0 && frozenRows < rows {
            quadrants.append(SheetQuadrant(
                rowRange: frozenRows..<rows,
                columnRange: 0..<frozenColumns,
                clip: CGRect(
                    x: plan.frozenOriginX,
                    y: plan.frozenBottom,
                    width: plan.frozenDataWidth,
                    height: max(0, plan.bodyMaxBottom - plan.frozenBottom)
                ),
                translateX: plan.scrollX,
                translateY: 0
            ))
        }
        if frozenRows > 0 && frozenColumns < columns {
            quadrants.append(SheetQuadrant(
                rowRange: 0..<frozenRows,
                columnRange: frozenColumns..<columns,
                clip: CGRect(
                    x: plan.frozenRight,
                    y: plan.frozenOriginY,
                    width: max(0, plan.bodyMaxRight - plan.frozenRight),
                    height: plan.frozenDataHeight
                ),
                translateX: 0,
                translateY: plan.scrollY
            ))
        }
        if frozenColumns > 0 && frozenRows > 0 {
            quadrants.append(SheetQuadrant(
                rowRange: 0..<frozenRows,
                columnRange: 0..<frozenColumns,
                clip: CGRect(
                    x: plan.frozenOriginX,
                    y: plan.frozenOriginY,
                    width: plan.frozenDataWidth,
                    height: plan.frozenDataHeight
                ),
                translateX: plan.scrollX,
                translateY: plan.scrollY
            ))
        }
        return quadrants
    }

    /// 把文档坐标下的检索高亮矩形按象限切分：滚动区严格裁剪在冻结区之外，绝不覆盖冻结区
    public static func clipSheetHighlight(
        _ rect: CGRect,
        plan: SheetFreezePlan,
        rowCount: Int,
        columnCount: Int
    ) -> [(rect: CGRect, clip: CGRect)] {
        guard rect.width > 0, rect.height > 0 else { return [] }
        var pieces: [(rect: CGRect, clip: CGRect)] = []
        for quadrant in sheetQuadrants(plan: plan, rowCount: rowCount, columnCount: columnCount) {
            let moved = rect.offsetBy(dx: quadrant.translateX, dy: quadrant.translateY)
            let visible = moved.intersection(quadrant.clip)
            if visible.isNull || visible.width <= 0 || visible.height <= 0 { continue }
            pieces.append((rect: moved, clip: quadrant.clip))
        }
        return pieces
    }

    /// 计算检索跳转的目标滚动偏移（视图坐标）：命中冻结侧则该轴保持当前偏移，否则居中对齐到可滚动视口中心
    public static func sheetScrollTarget(
        docRect: CGRect,
        plan: SheetFreezePlan,
        clipSize: CGSize,
        contentOffset: CGPoint,
        contentSize: CGSize,
        zoom: CGFloat
    ) -> CGPoint {
        let maxX = max(0, contentSize.width - clipSize.width)
        let maxY = max(0, contentSize.height - clipSize.height)
        let centerX = docRect.midX * zoom
        let centerY = docRect.midY * zoom
        var targetX = contentOffset.x
        var targetY = contentOffset.y
        // 冻结列已在视口内固定可见，保持当前水平滚动位置不变
        let frozenWidthPx = (sheetHeaderWidth + plan.frozenDataWidth) * zoom
        let inFrozenColumn = plan.effectiveColumns > 0 && docRect.midX < sheetHeaderWidth + plan.frozenDataWidth
        if !inFrozenColumn {
            let scrollableCenterX = (frozenWidthPx + clipSize.width) / 2
            targetX = min(max(0, centerX - scrollableCenterX), maxX)
        }
        let frozenHeightPx = (sheetHeaderHeight + plan.frozenDataHeight) * zoom
        let inFrozenRow = plan.effectiveRows > 0 && docRect.midY < sheetHeaderHeight + plan.frozenDataHeight
        if !inFrozenRow {
            let scrollableCenterY = (frozenHeightPx + clipSize.height) / 2
            targetY = min(max(0, centerY - scrollableCenterY), maxY)
        }
        return CGPoint(x: targetX, y: targetY)
    }

    public static func drawSpreadsheet(
        in ctx: CGContext,
        sheet: OfficeSheet,
        styles: [OfficeCellStyle],
        viewport: CGRect,
        selection: SheetSelectionModel.SheetSelection? = nil,
        zoom: CGFloat = 1.0,
        images: [String: CGImage] = [:]
    ) {
        let (colOffsets, rowOffsets, totalW, totalH) = computeSheetExtents(sheet)
        let rowCount = sheet.rowHeights.count
        let columnCount = sheet.columnWidths.count
        let plan = sheetFreezePlan(sheet: sheet, viewport: viewport)
        // 选区几何与交互层共用同一份模型布局：绘制位置与鼠标命中位置因此不可能漂移
        let selectionLayout = sheetSelectionLayout(sheet: sheet)

        ctx.saveGState()
        defer { ctx.restoreGState() }

        // 背景
        ctx.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
        ctx.fill(viewport)

        let mergedCellFlags = sheet.geometry?.mergedCells ?? []
        // core 预计算的行起始索引：存在时按行区间二分遍历，避免每帧全表扫描
        let rowStarts = validRowStarts(sheet: sheet, rowCount: rowCount)

        // 1. 四象限正文绘制（从底到顶：滚动正文 → 冻结列 → 冻结行 → 交叉角）
        // 每象限独立 save → clip → 白底 → 单元格 → 网格线 → 合并单元格 → restore
        for quadrant in sheetQuadrants(plan: plan, rowCount: rowCount, columnCount: columnCount) {
            withClip(ctx, quadrant.clip) {
                ctx.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
                ctx.fill(quadrant.clip)
                drawSheetQuadrantContent(
                    in: ctx,
                    sheet: sheet,
                    styles: styles,
                    quadrant: quadrant,
                    rowOffsets: rowOffsets,
                    colOffsets: colOffsets,
                    mergedCellFlags: mergedCellFlags,
                    rowStarts: rowStarts,
                    images: images
                )
            }
        }

        // 2. 行列标头：可滚动区随内容滚动，冻结区锁定，左上角交汇块单独清理
        drawSheetHeaders(
            in: ctx,
            sheet: sheet,
            plan: plan,
            colOffsets: colOffsets,
            rowOffsets: rowOffsets,
            drawW: min(totalW, viewport.maxX),
            drawH: min(totalH, viewport.maxY),
            viewport: viewport,
            selection: selection
        )

        // 3. 冻结分割线：区别于普通网格线与表头分隔线的中性蓝灰
        if let divider = argbToCGColor(0xff9aa5b1) {
            ctx.setStrokeColor(divider)
            ctx.setLineWidth(1)
            ctx.beginPath()
            if plan.effectiveColumns > 0 {
                ctx.move(to: CGPoint(x: plan.frozenRight, y: plan.headerTop))
                ctx.addLine(to: CGPoint(x: plan.frozenRight, y: plan.bodyMaxBottom))
            }
            if plan.effectiveRows > 0 {
                ctx.move(to: CGPoint(x: plan.headerLeft, y: plan.frozenBottom))
                ctx.addLine(to: CGPoint(x: plan.bodyMaxRight, y: plan.frozenBottom))
            }
            ctx.strokePath()
        }

        // 4. 选区填充与描边：压在网格、合并单元格与标头之上，按冻结象限分别裁剪
        // 放在最后是因为选区是交互反馈，不允许被任何单元格底色或网格线盖住
        drawSheetSelection(
            in: ctx,
            layout: selectionLayout,
            selection: selection,
            plan: plan,
            rowCount: rowCount,
            columnCount: columnCount,
            zoom: zoom
        )
    }

    /// 构造与 `computeSheetExtents` 同一坐标系（含标头 gutter）的模型侧布局，供选区几何复用
    public static func sheetSelectionLayout(sheet: OfficeSheet) -> SheetSelectionModel.SheetSelectionLayout {
        SheetSelectionModel.SheetSelectionLayout(
            sheet: sheet,
            headerWidth: sheetHeaderWidth,
            headerHeight: sheetHeaderHeight
        )
    }

    /// 绘制选区：文档坐标矩形按四象限裁剪，滚动区与三个冻结象限各自绘制一份，绝不跨越冻结边界
    private static func drawSheetSelection(
        in ctx: CGContext,
        layout: SheetSelectionModel.SheetSelectionLayout,
        selection: SheetSelectionModel.SheetSelection?,
        plan: SheetFreezePlan,
        rowCount: Int,
        columnCount: Int,
        zoom: CGFloat
    ) {
        guard let selection,
              let cellRect = SheetSelectionModel.docRect(layout: layout, selection: selection) else { return }
        let rect = CGRect(
            x: cellRect.left,
            y: cellRect.top,
            width: cellRect.width,
            height: cellRect.height
        )
        guard rect.width > 0, rect.height > 0 else { return }
        let fillColor = argbToCGColor(SHEET_SELECTION_FILL)
        let strokeColor = argbToCGColor(SHEET_SELECTION_STROKE)
        let lineWidth = SHEET_SELECTION_LINE_WIDTH / max(0.1, zoom)
        // 按象限切分：与检索高亮复用同一套裁剪结果，滚动区选区绝不覆盖冻结区
        for piece in clipSheetHighlight(rect, plan: plan, rowCount: rowCount, columnCount: columnCount) {
            ctx.saveGState()
            ctx.clip(to: piece.clip)
            if let fillColor {
                ctx.setFillColor(fillColor)
                ctx.fill(piece.rect)
            }
            if let strokeColor {
                // 画布外层已按 zoom 缩放，这里除以 zoom 保持 1.5pt 固定物理观感（设计文档 §3.2.1）
                ctx.setStrokeColor(strokeColor)
                ctx.setLineWidth(lineWidth)
                ctx.stroke(piece.rect)
            }
            ctx.restoreGState()
        }
    }

    /// 选区填充色 `#261A73E8`（15% 透明度 Google Blue），设计文档 §3.2.1
    public static let SHEET_SELECTION_FILL: UInt32 = 0x261a73e8
    /// 选区描边色 `#FF1A73E8`，设计文档 §3.2.1
    public static let SHEET_SELECTION_STROKE: UInt32 = 0xff1a73e8
    /// 选区描边线宽（pt），设计文档 §3.2.1 规定固定物理视觉宽度
    public static let SHEET_SELECTION_LINE_WIDTH: CGFloat = 1.5
    /// 选区联动高亮的标头背景色 `#D2E3FC`，设计文档 §3.2.1
    public static let SHEET_HEADER_SELECTION_FILL: UInt32 = 0xffd2e3fc
    /// 选区联动高亮的标头文字色 `#174EA6`，设计文档 §3.2.1
    public static let SHEET_HEADER_SELECTION_TEXT: UInt32 = 0xff174ea6

    /// 裁剪 core 的 rowStarts 是否可用于按行遍历，不可用时返回 nil 走全表扫描回退
    private static func validRowStarts(sheet: OfficeSheet, rowCount: Int) -> [Int]? {
        guard let starts = sheet.geometry?.rowStarts, starts.count == rowCount + 1 else { return nil }
        var previous = 0
        for start in starts {
            if start < previous || start > sheet.cells.count { return nil }
            previous = start
        }
        return starts.filter { $0 <= sheet.cells.count }.count == starts.count ? starts : nil
    }

    /// 绘制单个象限内的单元格、网格线、合并单元格
    private static func drawSheetQuadrantContent(
        in ctx: CGContext,
        sheet: OfficeSheet,
        styles: [OfficeCellStyle],
        quadrant: SheetQuadrant,
        rowOffsets: [CGFloat],
        colOffsets: [CGFloat],
        mergedCellFlags: [Bool],
        rowStarts: [Int]?,
        images: [String: CGImage]
    ) {
        let clip = quadrant.clip
        let tx = quadrant.translateX
        let ty = quadrant.translateY
        let rowCount = sheet.rowHeights.count
        let columnCount = sheet.columnWidths.count
        let firstRow = min(quadrant.rowRange.lowerBound, rowCount)
        let lastRow = min(quadrant.rowRange.upperBound, rowCount)
        let firstColumn = min(quadrant.columnRange.lowerBound, columnCount)
        let lastColumn = min(quadrant.columnRange.upperBound, columnCount)
        let gridColor = argbToCGColor(0xffdce1e5)

        // 1.1 普通单元格填充与文本
        for row in firstRow..<max(firstRow, lastRow) {
            let top = rowOffsets[row] + ty
            let bottom = rowOffsets[row + 1] + ty
            if bottom <= clip.minY || top >= clip.maxY { continue }
            for idx in cellIndices(row: row, rowStarts: rowStarts, cells: sheet.cells) {
                let cell = sheet.cells[idx]
                if idx < mergedCellFlags.count && mergedCellFlags[idx] { continue }
                // 无 rowStarts 回退全表遍历时仍按行号过滤，避免其它行单元格误绘到当前行
                if cell.row != row { continue }
                if cell.column < firstColumn || cell.column >= lastColumn { continue }
                if cell.column + 1 >= colOffsets.count { continue }
                let left = colOffsets[cell.column] + tx
                let right = colOffsets[cell.column + 1] + tx
                if right <= clip.minX || left >= clip.maxX { continue }
                let rect = CGRect(x: left, y: top, width: right - left, height: bottom - top)
                guard rect.width > 0 && rect.height > 0 else { continue }
                drawSpreadsheetCell(in: ctx, cell: cell, rect: rect, styles: styles)
            }
        }

        // 1.2 网格线（仅绘制象限内可见部分）
        if let gridColor {
            ctx.setStrokeColor(gridColor)
            ctx.setLineWidth(0.5)
            ctx.beginPath()
            for row in firstRow..<max(firstRow, lastRow) {
                let y = rowOffsets[row + 1] + ty
                if y < clip.minY || y > clip.maxY { continue }
                ctx.move(to: CGPoint(x: clip.minX, y: y))
                ctx.addLine(to: CGPoint(x: clip.maxX, y: y))
            }
            for column in firstColumn..<max(firstColumn, lastColumn) {
                let x = colOffsets[column + 1] + tx
                if x < clip.minX || x > clip.maxX { continue }
                ctx.move(to: CGPoint(x: x, y: clip.minY))
                ctx.addLine(to: CGPoint(x: x, y: clip.maxY))
            }
            ctx.strokePath()
        }

        // 1.3 合并单元格：利用 startRow/endRow 过滤，跨冻结边界的合并区域在各象限分别平移裁剪绘制
        if let g = sheet.geometry {
            for merge in g.mergeRects {
                if merge.endRow < firstRow || merge.startRow >= lastRow { continue }
                let rect = CGRect(
                    x: merge.left + sheetHeaderWidth + tx,
                    y: merge.top + sheetHeaderHeight + ty,
                    width: merge.right - merge.left,
                    height: merge.bottom - merge.top
                )
                guard rect.width > 0, rect.height > 0, rect.intersects(clip) else { continue }
                ctx.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
                ctx.fill(rect)
                if merge.anchor >= 0 && merge.anchor < sheet.cells.count {
                    drawSpreadsheetCell(in: ctx, cell: sheet.cells[merge.anchor], rect: rect, styles: styles)
                }
                if let gridColor {
                    ctx.setStrokeColor(gridColor)
                    ctx.setLineWidth(0.5)
                    ctx.stroke(rect)
                }
            }
        }

        // 1.4 浮动图片与图形：与单元格共用数据区 point 坐标，在每个冻结象限分别平移并继承象限 clip。
        // `images` 是本帧已解码的图片字典，缺失的部件由 drawElement 回退为灰色占位块。
        if !sheet.elements.isEmpty {
            let offsetX = sheetHeaderWidth + tx
            let offsetY = sheetHeaderHeight + ty
            let dataClip = sheetElementDataClip(quadrant)
            guard dataClip.width > 0, dataClip.height > 0 else { return }
            ctx.saveGState()
            ctx.translateBy(x: offsetX, y: offsetY)
            for element in sheet.elements {
                guard sheetElementBounds(element).intersects(dataClip) else { continue }
                drawElement(in: ctx, element: element, images: images)
            }
            ctx.restoreGState()
        }
    }

    /// 象限数据区裁剪矩形：把绘制用的屏幕裁剪区反平移回元素的数据区坐标系。
    ///
    /// 绘制（`drawSheetQuadrantContent`）与可见图片收集（`visibleSheetImageParts`）共用本函数，
    /// 保证「认为可见的元素」与「真正画出来的元素」永远用同一个判定，不会出现加载了却不画、
    /// 或画到了却没预取的偏差。
    private static func sheetElementDataClip(_ quadrant: SheetQuadrant) -> CGRect {
        let offsetX = sheetHeaderWidth + quadrant.translateX
        let offsetY = sheetHeaderHeight + quadrant.translateY
        return quadrant.clip.offsetBy(dx: -offsetX, dy: -offsetY)
    }

    /// 视口内可见的浮动图片部件路径（保序去重），供视口按需加载与缩略图/导出预取共用。
    ///
    /// 遍历 `sheetFreezePlan` 切出的全部象限（冻结行/列各自独立成象限），把元素的完整
    /// 外接框（含 `transform` 的旋转/翻转）与该象限的数据区裁剪矩形求交；命中即视为可见。
    /// 与绘制层的判定完全一致，因此旋转或被冻结边界切开的图片不会被误剔除。
    public static func visibleSheetImageParts(sheet: OfficeSheet, viewport: CGRect) -> [String] {
        guard !sheet.elements.isEmpty else { return [] }
        let plan = sheetFreezePlan(sheet: sheet, viewport: viewport)
        let rowCount = sheet.rowHeights.count
        let columnCount = sheet.columnWidths.count
        var parts: [String] = []
        var seen: Set<String> = []
        for quadrant in sheetQuadrants(plan: plan, rowCount: rowCount, columnCount: columnCount) {
            let dataClip = sheetElementDataClip(quadrant)
            guard dataClip.width > 0, dataClip.height > 0 else { continue }
            for element in sheet.elements where element.type == .image {
                guard let part = element.image, !part.isEmpty else { continue }
                guard sheetElementBounds(element).intersects(dataClip) else { continue }
                if seen.insert(part).inserted { parts.append(part) }
            }
        }
        return parts
    }

    private static func sheetElementBounds(_ element: OfficeElement) -> CGRect {
        let strokePad = (element.stroke >> 24) == 0 ? 0 : max(0.5, element.strokeWidth) / 2
        var local = CGRect(
            x: -strokePad,
            y: -strokePad,
            width: max(0, element.width) + strokePad * 2,
            height: max(0, element.height) + strokePad * 2
        )
        if element.type == .text {
            // macOS TEXT 元素不沿文本框高度硬裁剪，未换行文本也可能横溢；保留安全余量避免边缘标签被误剔除。
            let extraX: CGFloat = element.textWrap ? 16 : 256
            local = local.insetBy(dx: -extraX, dy: -64)
        }
        let affine: CGAffineTransform
        if element.transform.count >= 6 {
            let m = element.transform
            affine = CGAffineTransform(a: m[0], b: m[1], c: m[2], d: m[3], tx: m[4], ty: m[5])
        } else {
            affine = CGAffineTransform(translationX: element.x, y: element.y)
        }
        return local.applying(affine)
    }

    /// 单行内要遍历的 cell 下标区间，未提供 rowStarts 时回退全表
    private static func cellIndices(row: Int, rowStarts: [Int]?, cells: [OfficeCell]) -> Range<Int> {
        guard let starts = rowStarts, row >= 0, row + 1 < starts.count else { return 0..<cells.count }
        let start = min(max(0, starts[row]), cells.count)
        let end = min(max(start, starts[row + 1]), cells.count)
        return start..<end
    }

    /// 在给定裁剪区域内执行绘制，退出时严格恢复图形状态
    private static func withClip(_ ctx: CGContext, _ rect: CGRect, _ body: () -> Void) {
        guard rect.width > 0, rect.height > 0 else { return }
        ctx.saveGState()
        ctx.clip(to: rect)
        body()
        ctx.restoreGState()
    }

    /// 绘制表头：可滚动段正常滚动，冻结段锁定，左上角交汇块保持干净
    ///
    /// `selection` 非空时，落在选区列/行范围内的标头格改用联动高亮配色（设计文档 §3.2.1）。
    /// 联动判定只依赖选区规范化边界，因此四个标头段（可滚动列、冻结列、可滚动行、冻结行）
    /// 各自调用同一对 `drawColumnHeader` / `drawRowHeader` 就自动获得一致的联动效果，
    /// 无需在每一段里重复写条件。
    private static func drawSheetHeaders(
        in ctx: CGContext,
        sheet: OfficeSheet,
        plan: SheetFreezePlan,
        colOffsets: [CGFloat],
        rowOffsets: [CGFloat],
        drawW: CGFloat,
        drawH: CGFloat,
        viewport: CGRect,
        selection: SheetSelectionModel.SheetSelection? = nil
    ) {
        let headerHeight = sheetHeaderHeight
        let headerWidth = sheetHeaderWidth
        let headerTop = plan.headerTop
        let headerLeft = plan.headerLeft
        let rowCount = sheet.rowHeights.count
        let columnCount = sheet.columnWidths.count
        let frozenColumns = min(plan.effectiveColumns, columnCount)
        let frozenRows = min(plan.effectiveRows, rowCount)
        let bodyRight = min(max(plan.bodyMaxRight, headerLeft), max(drawW, headerLeft))
        let bodyBottom = min(max(plan.bodyMaxBottom, headerTop), max(drawH, headerTop))
        let headerFont = NSFont.systemFont(ofSize: 10, weight: .medium)
        // 联动高亮使用独立的加粗字体与配色，常规标头保持原有字号字重不变
        let headerSelectedFont = NSFont.systemFont(ofSize: 10, weight: .bold)
        let headerColor = argbToNSColor(0xff52606d)
        let headerSelectedColor = argbToNSColor(SHEET_HEADER_SELECTION_TEXT)
        let gridColor = argbToCGColor(0xffdce1e5)
        let headerBg = argbToCGColor(0xfff3f5f7)
        let headerSelectedBg = argbToCGColor(SHEET_HEADER_SELECTION_FILL)

        /// 顶部列头文本与分隔线
        func drawColumnHeader(_ column: Int, offsetX: CGFloat, clip: CGRect) {
            let left = colOffsets[column] + offsetX
            let width = colOffsets[column + 1] - colOffsets[column]
            guard width > 0 else { return }
            let rect = CGRect(x: left, y: headerTop, width: width, height: headerHeight)
            guard rect.intersects(clip) else { return }
            // 标头联动：列号落在选区列范围内时替换底色并加粗文字
            let highlighted = selection?.containsColumn(column) ?? false
            if highlighted, let headerSelectedBg {
                ctx.setFillColor(headerSelectedBg)
                ctx.fill(rect)
            }
            if let gridColor {
                ctx.setStrokeColor(gridColor)
                ctx.setLineWidth(0.5)
                ctx.stroke(rect)
            }
            drawCenteredSingleLine(
                in: ctx,
                text: columnLabel(for: column),
                font: highlighted ? headerSelectedFont : headerFont,
                color: highlighted ? headerSelectedColor : headerColor,
                rect: rect
            )
        }

        /// 左侧行头文本与分隔线
        func drawRowHeader(_ row: Int, offsetY: CGFloat, clip: CGRect) {
            let top = rowOffsets[row] + offsetY
            let height = rowOffsets[row + 1] - rowOffsets[row]
            guard height > 0 else { return }
            let cellRect = CGRect(x: headerLeft, y: top, width: headerWidth, height: height)
            guard cellRect.intersects(clip) else { return }
            // 标头联动：行号落在选区行范围内时替换底色并加粗文字
            let highlighted = selection?.containsRow(row) ?? false
            if highlighted, let headerSelectedBg {
                ctx.setFillColor(headerSelectedBg)
                ctx.fill(cellRect)
            }
            if let gridColor {
                ctx.setStrokeColor(gridColor)
                ctx.setLineWidth(0.5)
                ctx.stroke(cellRect)
            }
            let textRect = CGRect(x: headerLeft, y: top, width: headerWidth, height: min(height, 32))
            drawCenteredSingleLine(
                in: ctx,
                text: "\(row + 1)",
                font: highlighted ? headerSelectedFont : headerFont,
                color: highlighted ? headerSelectedColor : headerColor,
                rect: textRect
            )
        }

        // 顶部列头底板：可滚动段 + 冻结段
        if let headerBg {
            ctx.setFillColor(headerBg)
            ctx.fill(CGRect(x: headerLeft, y: headerTop, width: max(0, bodyRight - headerLeft), height: headerHeight))
            if frozenColumns > 0 {
                ctx.fill(CGRect(x: plan.frozenOriginX, y: headerTop, width: plan.frozenDataWidth, height: headerHeight))
            }
        }
        ctx.saveGState()
        ctx.textMatrix = CGAffineTransform(scaleX: 1.0, y: -1.0)
        // 可滚动列头：[frozenRight..bodyRight]
        let scrollableColumnClip = CGRect(
            x: plan.frozenRight,
            y: headerTop,
            width: max(0, bodyRight - plan.frozenRight),
            height: headerHeight
        )
        withClip(ctx, scrollableColumnClip) {
            for column in frozenColumns..<max(frozenColumns, columnCount) {
                drawColumnHeader(column, offsetX: 0, clip: scrollableColumnClip)
            }
        }
        // 冻结列头：[frozenOriginX..frozenRight]，X 轴锁定
        if frozenColumns > 0 {
            let frozenColumnClip = CGRect(x: plan.frozenOriginX, y: headerTop, width: plan.frozenDataWidth, height: headerHeight)
            withClip(ctx, frozenColumnClip) {
                for column in 0..<frozenColumns {
                    drawColumnHeader(column, offsetX: plan.scrollX, clip: frozenColumnClip)
                }
            }
        }
        ctx.restoreGState()

        // 左侧行头底板：可滚动段 + 冻结段
        if let headerBg {
            ctx.setFillColor(headerBg)
            ctx.fill(CGRect(x: headerLeft, y: headerTop, width: headerWidth, height: max(0, bodyBottom - headerTop)))
            if frozenRows > 0 {
                ctx.fill(CGRect(x: headerLeft, y: plan.frozenOriginY, width: headerWidth, height: plan.frozenDataHeight))
            }
        }
        ctx.saveGState()
        ctx.textMatrix = CGAffineTransform(scaleX: 1.0, y: -1.0)
        // 可滚动行头：[frozenBottom..bodyBottom]
        let scrollableRowClip = CGRect(
            x: headerLeft,
            y: plan.frozenBottom,
            width: headerWidth,
            height: max(0, bodyBottom - plan.frozenBottom)
        )
        withClip(ctx, scrollableRowClip) {
            for row in frozenRows..<max(frozenRows, rowCount) {
                drawRowHeader(row, offsetY: 0, clip: scrollableRowClip)
            }
        }
        // 冻结行头：[frozenOriginY..frozenBottom]，Y 轴锁定
        if frozenRows > 0 {
            let frozenRowClip = CGRect(x: headerLeft, y: plan.frozenOriginY, width: headerWidth, height: plan.frozenDataHeight)
            withClip(ctx, frozenRowClip) {
                for row in 0..<frozenRows {
                    drawRowHeader(row, offsetY: plan.scrollY, clip: frozenRowClip)
                }
            }
        }
        ctx.restoreGState()

        // 左上角交汇块：覆盖 [scrollX..frozenOriginX, scrollY..frozenOriginY]
        if let headerBg {
            ctx.setFillColor(headerBg)
            ctx.fill(CGRect(x: plan.scrollX, y: plan.scrollY, width: headerWidth, height: headerHeight))
        }
        // 表头分隔线（固定贴在表头右/下边缘，不随内容滚动）
        if let separator = argbToCGColor(0xffbfc7cd) {
            ctx.setStrokeColor(separator)
            ctx.setLineWidth(0.75)
            ctx.beginPath()
            ctx.move(to: CGPoint(x: headerLeft + headerWidth, y: plan.scrollY))
            ctx.addLine(to: CGPoint(x: headerLeft + headerWidth, y: viewport.maxY))
            ctx.move(to: CGPoint(x: plan.scrollX, y: headerTop + headerHeight))
            ctx.addLine(to: CGPoint(x: viewport.maxX, y: headerTop + headerHeight))
            ctx.strokePath()
        }
    }

    private static func drawSpreadsheetCell(
        in ctx: CGContext,
        cell: OfficeCell,
        rect: CGRect,
        styles: [OfficeCellStyle]
    ) {
        let style = (cell.style >= 0 && cell.style < styles.count) ? styles[cell.style] : nil
        if let style, let fillCG = argbToCGColor(style.fill) {
            ctx.setFillColor(fillCG)
            ctx.fill(rect)
        }
        guard !cell.text.isEmpty else { return }

        var rawFontSize = style?.fontSize ?? 11
        if let vertAlign = style?.vertAlign, !vertAlign.isEmpty {
            rawFontSize *= 0.65
        }
        let requestedFontSize = max(6, rawFontSize)
        let baseFont = resolveNSFont(
            face: style?.fontFace ?? "",
            size: requestedFontSize,
            bold: style?.bold ?? false,
            italic: style?.italic ?? false
        )
        let baseLine = CTLineCreateWithAttributedString(NSAttributedString(
            string: cell.text,
            attributes: [.font: baseFont]
        ))
        let desiredWidth = CGFloat(CTLineGetTypographicBounds(baseLine, nil, nil, nil))
        let rawAlignment = style?.alignment ?? 3
        let align = rawAlignment == 3 ? (cell.numeric ? 2 : 0) : rawAlignment
        let characterWidth = NSAttributedString(string: "0", attributes: [.font: baseFont]).size().width
        let indent = min(
            style?.indentWidth(characterWidth: characterWidth, resolvedAlignment: align) ?? 0,
            max(0, rect.width - 9)
        )
        let availableWidth = max(1, rect.width - 8 - indent)
        let fontSize = style?.fittedFontSize(
            baseSize: requestedFontSize,
            desiredWidth: desiredWidth,
            availableWidth: availableWidth
        ) ?? requestedFontSize
        let font = resolveNSFont(
            face: style?.fontFace ?? "",
            size: fontSize,
            bold: style?.bold ?? false,
            italic: style?.italic ?? false
        )
        let textColor = argbToNSColor(style?.color ?? 0xff202124)
        var attributes: [NSAttributedString.Key: Any] = [
            .font: font,
            .foregroundColor: textColor
        ]
        if style?.underline == true {
            attributes[.underlineStyle] = NSUnderlineStyle.single.rawValue
            attributes[.underlineColor] = textColor
        }
        if style?.strike == true {
            attributes[.strikethroughStyle] = NSUnderlineStyle.single.rawValue
            attributes[.strikethroughColor] = textColor
        }
        if let vertAlign = style?.vertAlign {
            if vertAlign == "superscript" {
                attributes[.baselineOffset] = fontSize * 0.45
            } else if vertAlign == "subscript" {
                attributes[.baselineOffset] = -fontSize * 0.25
            }
        }
        let attr = NSAttributedString(string: cell.text, attributes: attributes)
        let ctLine = CTLineCreateWithAttributedString(attr)
        var ascent: CGFloat = 0
        var descent: CGFloat = 0
        let textW = CGFloat(CTLineGetTypographicBounds(ctLine, &ascent, &descent, nil))

        ctx.saveGState()
        ctx.clip(to: rect.insetBy(dx: 2, dy: 1))
        ctx.textMatrix = CGAffineTransform(scaleX: 1.0, y: -1.0)
        let tx: CGFloat
        if align == 1 {
            tx = rect.minX + max(3, (rect.width - textW) / 2.0)
        } else if align == 2 {
            tx = rect.maxX - 4 - indent - textW
        } else {
            tx = rect.minX + 4 + indent
        }
        let ty = rect.minY + (rect.height + ascent - descent) / 2.0
        ctx.textPosition = CGPoint(x: tx, y: ty)
        CTLineDraw(ctLine, ctx)
        ctx.restoreGState()
    }

    private static func drawCenteredSingleLine(
        in ctx: CGContext,
        text: String,
        font: NSFont,
        color: NSColor,
        rect: CGRect
    ) {
        let attr = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
        let line = CTLineCreateWithAttributedString(attr)
        var ascent: CGFloat = 0
        var descent: CGFloat = 0
        let w = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, nil))
        let x = rect.minX + (rect.width - w) / 2.0
        let y = rect.minY + (rect.height + ascent - descent) / 2.0
        ctx.textPosition = CGPoint(x: x, y: y)
        CTLineDraw(line, ctx)
    }

    private static func columnLabel(for index: Int) -> String {
        var result = ""
        var temp = index
        while temp >= 0 {
            let scalar = UnicodeScalar((temp % 26) + 65)!
            result = String(Character(scalar)) + result
            temp = (temp / 26) - 1
        }
        return result
    }
}
