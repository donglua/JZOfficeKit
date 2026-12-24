# JZOfficeKit

**English** | [简体中文](README.md)

A lightweight cross-platform offline Office document preview SDK for **Android**, **HarmonyOS NEXT**, and **macOS**, providing local read-only preview of DOCX, PPTX, XLSX, and CSV / TSV files.

Both platforms share the Rust parsing core `jz-office-core`; the platform layers use native components and Canvas for layout and drawing. There is no server-side conversion, no WebView, no external Office app and no bundled fonts. Android also offers an optional `viewer-online` module for online document download and cache management.

The latest version is **0.21.1**. See the [CHANGELOG](CHANGELOG.md) (Chinese) for release notes and [AGENT.md](AGENT.md) (Chinese) for development, testing and release guidelines.

- **GitHub Release**: [v0.21.1 Release](https://github.com/donglua/JZOfficeKit/releases/tag/v0.21.1)
- **Maven Central (Android)**: [io.github.donglua.office:viewer](https://central.sonatype.com/artifact/io.github.donglua.office/viewer/0.21.1) / [viewer-online](https://central.sonatype.com/artifact/io.github.donglua.office/viewer-online/0.21.1)
- **OHPM (HarmonyOS NEXT)**: `@jzdy/office` (`0.21.1`)

## Artifact Size

Actual sizes of the `0.21.0` release artifacts (1 KiB = 1024 bytes):

| Platform | Artifact | Size | Description |
| --- | --- | --- | --- |
| Android | `viewer-0.21.0.aar` | **~1311 KiB** | Core DOCX / PPTX / XLSX / CSV / TSV preview, includes `arm64-v8a` and `armeabi-v7a` |
| Android | `viewer-online-0.21.0.aar` | **~22.2 KiB** | Optional online download and cache module used with `viewer`, no extra networking dependency |
| HarmonyOS | `jzdy-office-0.21.0.har` | **~1597 KiB** | Core preview HAR for HarmonyOS NEXT (`@jzdy/office`), includes `arm64-v8a` and `x86_64` |
| macOS | `CJZOffice-0.21.0.xcframework.zip` | **~12.0 MiB** | macOS native core XCFramework, includes universal `arm64` (Apple Silicon) and `x86_64` (Intel) static library |

No artifact bundles fonts or demo samples. The actual size increase in your app depends on ABI filters, R8/obfuscation and packaging settings.

## Preview

Real-device previews of the built-in demo samples (click to enlarge):

<table>
  <tr>
    <th>DOCX</th>
    <th>PPTX</th>
    <th>XLSX</th>
  </tr>
  <tr>
    <td><a href="docs/images/preview-docx.png"><img src="docs/images/preview-docx.png" width="260" alt="DOCX preview: text styles, images and tables"></a></td>
    <td><a href="docs/images/preview-pptx.png"><img src="docs/images/preview-pptx.png" width="260" alt="PPTX preview: grouped shapes and charts"></a></td>
    <td><a href="docs/images/preview-xlsx.png"><img src="docs/images/preview-xlsx.png" width="260" alt="XLSX preview: cell styles, number formats and sheet tabs"></a></td>
  </tr>
</table>

## Supported Features

This library targets **lightweight, offline, read-only basic preview**. It does not guarantee pixel-perfect fidelity with desktop Microsoft Office.

| Format | Supported | Simplified or ignored |
| --- | --- | --- |
| **DOCX** | Paragraphs and style inheritance, explicit font names, font size / color / bold / italic / underline, multiple / fixed / minimum line spacing, first-line / hanging / left / right indents, 16 common auto-numbering formats, **outline extraction and block navigation (`Heading 1~6` / `w:outlineLvl`)**, **external and bookmark hyperlinks (`#block:<n>`)**, embedded images, floating images and DrawingML shapes / text boxes (`<wp:anchor>`, `<wps:wsp>`/`<wpg:wgp>`, `<wps:txbx>`), text wrapping (square / top-and-bottom / behind or in front of text), embedded and floating charts via the shared DrawingML chart engine, rectangular tables, footnotes and endnotes (static continuous-flow preview with automatic decimal numbering), headers and footers (scroll with content or paginate per page), hidden text (`vanish` / `webHidden`) and phonetic guide filtering; **macOS supports paginated preview, per-page thumbnails and multi-page vector PDF export (Android supports `pageBreakBefore` and `pageHeight` page-break offsets)** | HarmonyOS uses a continuous scrolling flow layout (`pageCount` is fixed to 1); tight contour clipping (approximated via bounding box) and equations are ignored; footnotes and endnotes are not positioned at page bottoms and do not provide reference navigation |
| **PPTX** | Slides rendered in presentation order, text box alignment and wrap control, line spacing and indents, saved autofit (`normAutofit`), embedded images and `blipFill` backgrounds, **non-rectangular picture mask clipping and border strokes (`ellipse` / `roundRect` / 26 preset geometries / custom paths)**, rectangle / ellipse / rounded rectangle / triangle / diamond plus **26 preset geometries** (directional arrows, chevrons, polygons, stars, flowchart boxes and callouts), connector **arrowheads** (`headEnd` / `tailEnd`), **dashed strokes** (`prstDash`), and custom numeric paths, linear gradient fills and backgrounds, nested group transforms (translate / scale / rotate), **tables (including horizontal and vertical merged cells, `tableStyles.xml` conditional style cascade, cell borders, custom row heights and cell paddings)** and cell fills, **external and slide-jump hyperlinks (`#slide:<n>`)**, shared DrawingML charts (line / area / column / bar including stacked, percent-stacked and 3D flattened to 2D, pie / doughnut, scatter, radar, combo charts with secondary axes, basic data labels, `dPt` point styles and adaptive legends) from cached data, cached SmartArt drawings (`diagramDrawing`), cached preview images for embedded OLE objects, theme colors and luminance (`lumMod` / `lumOff`) | Animations, preset geometry guide formulas, WordArt, and SmartArt / OLE objects without cached previews are ignored; 3D charts are flattened to 2D and SmartArt layout is not recalculated; gradient text is approximated with a representative color; font fitting is not re-solved |
| **XLSX** | Multi-sheet switching, row / column headers, frozen panes (row / column header locking with viewport ratio protection and a freeze divider), **cell and range selection copy (TSV)**, **external and cross-sheet cell hyperlinks (`#sheet:<name>[!<cell>]`)**, smooth two-way scrolling and zooming, merged cells, row heights and column widths, font / fill / border / alignment / indent / wrap text / shrink-to-fit (when wrapping is disabled), custom indexed palette and `tint` colors, multi-section number formats (positive / negative / zero / text, percent, date, locale tag stripping), currency and regional currency tags (`$#,##0.00`, `[$¥-804]#,##0.00`, `[$USD] 0.00`, built-in `numFmtId 5..=8`), accounting formats (`numFmtId 37..=44`, including underscore padding and `*` fill characters such as `_(* #,##0_)`), unit literals as quoted or backslash-escaped text (`0" kg"`, `0\ ea`, and non-ASCII unit suffixes), thousands scaling commas (`0,`, `#,##0.0,," M"`), scientific notation (`0.00E+00`, `##0.0E+0`, built-in `numFmtId 11`, `48`), generic custom date and time templates (quoted literal separators such as `yyyy"year"m"month"d"day"`, `yyyy/m/d`, `dddd` / `ddd`, `mmmm` / `mmmmm`, `mm:ss.0`, `AM/PM`, `A/P`, `[h]:mm:ss`, with `m` / `mm` month-versus-minute disambiguation), `t="d"` ISO 8601 date cells (converted to a serial number and rendered with the cell format, defaulting to `yyyy-mm-dd` or `yyyy-mm-dd hh:mm:ss` and right-aligned as numeric cells), cached formula values, embedded charts through the shared DrawingML chart engine (line / area / column / bar / pie / doughnut / scatter / radar, with cell or absolute anchors, theme colors and cached data), **worksheet floating pictures (`<xdr:pic>` with `srcRect` cropping, non-rectangular mask clipping, rotation / flips and an optional outline stroke), DrawingML shapes (`<xdr:sp>` with 26 preset geometries and custom paths, solid / gradient fills, and text boxes at the 11 pt Excel default with theme color inheritance), connectors (`<xdr:cxnSp>` with dashed strokes and arrowheads) and nested groups (`<xdr:grpSp>`, up to 16 levels)** | Formulas and macros are not executed; legacy VML comments and form controls (`<legacyDrawing>`), in-cell pictures (`richData` / `cellimages`), conditional formatting, pivot tables and non-frozen free-split panes are ignored; rich text is merged into plain cell text; charts use cached values with simplified layout, markers and styling; unsupported picture mask geometries fall back to rectangular bounds, and group flips plus picture tiling / effects are not reproduced; conditional comparison sections (`[>0]`, `[<0]`, `[<=100]`), fraction formats (`# ?/?`, built-in `numFmtId 12..=13`), invalid decimal ordering (`0.#0`) and DBNum native numerals (`[DBNum1]`) are not parsed, and such cells together with invalid ISO date text keep their raw value and raise a warning |
| **CSV / TSV** | Reuses the `Kind::XLSX` sheet model and cross-platform cell selection / TSV copy; auto-detects UTF-8 (with or without BOM), UTF-16LE/BE (with BOM) and GB18030/GBK encodings; supports Excel `sep=<char>` directives and `,` / `;` / `\t` delimiter detection (`.tsv` uses `\t`), RFC 4180 quoting and multi-line cells, preserving leading-zero codes while right-aligning plain numbers | Full parsing reads up to **16 MiB** of raw text (excess is truncated with a warning); inherits XLSX row / column / cell / text budgets; multi-character delimiters, charts and formulas are not supported |

- **Legacy binary formats are not supported**: `.doc`, `.ppt` and `.xls` must first be converted to `.docx`, `.pptx` and `.xlsx` (renaming the extension does not work).
- **Text selection and copy (Android / HarmonyOS NEXT / macOS)**: DOCX and PPTX body text supports long-press word selection, drag-extended selection with start / end handles, a floating "Copy" / "Select All" bubble, and the `selectAll` / `clearSelection` / `hasSelection` / `getSelectedText` / `copySelection` control API. Selection covers body paragraphs, text boxes, floating wrapped text and embedded table cells across blocks.
- **Cell and range selection copy (Android / HarmonyOS NEXT / macOS)**: XLSX supports long-press (mobile) or click (macOS) to select a cell, dragging or dragging the two corner handles to extend a rectangular range, automatic merge-closure snapping to whole merged regions, quadrant-clipped highlighting under frozen panes, and linked highlighting of the surrounding row and column headers. `getSelectedText` and `copySelection` emit standard TSV (tab within a row, newline across rows) with hidden rows and columns skipped, merged-cell follower positions left blank, and RFC 4180 quoting for text containing tabs, newlines or quotes, so it pastes directly into Excel / WPS / Feishu Sheets. The same five control APIs work on XLSX, and `selectAll` selects the whole visible data region.
- **Encrypted documents, ZIP64 / split archives and editing are not supported.**
- **Unsupported-content hints**: omitted items detected during parsing are returned via `Info.warnings`.

## Android Integration

Requires **Android 6.0 (API 23)** or higher. Make sure `mavenCentral()` is enabled in `settings.gradle.kts`:

```kotlin
dependencyResolutionManagement {
    repositories {
        google()
        mavenCentral()
    }
}
```

### 1. Add Dependencies

Use `viewer` if you only need to preview local `Uri`s. Use `viewer-online` to also preview online URLs (it transitively exposes the same-version `viewer` via `api`):

```kotlin
dependencies {
    // Option 1: local document preview only
    implementation("io.github.donglua.office:viewer:0.21.1")

    // Option 2: online download and cache + local preview
    implementation("io.github.donglua.office:viewer-online:0.21.1")
}
```

> If you copy the AARs from the release assets into a local `libs/` directory, online preview requires both `viewer-0.21.1.aar` and `viewer-online-0.21.1.aar`.

### 2. Local Document Preview

Accepts `content://` URIs or `file://` URIs your app is allowed to read. Call all UI methods on the main thread; parsing and decoding run on background threads:

```kotlin
import cn.jingzhuan.lib.office.OfficePreviewView

val preview = OfficePreviewView(context)
container.addView(preview)

preview.open(uri, object : OfficePreviewView.Listener {
    override fun onLoaded(info: OfficePreviewView.Info) {
        // info.format, info.pageCount, info.warnings, info.sheetNames
    }

    override fun onError(error: Exception) {
        showError(error.message)
    }
})
```

- **Gestures and zoom**: supports scrolling, pinch zoom, double-tap zoom, and `setZoom()` / `resetZoom()` from code. Content tracks your fingers 1:1 while pinching, with no follow damping. Pinching beyond the 1.0x / 4.0x bounds yields along a resistance curve (at most 0.4x above the upper bound and 0.1x below the lower bound), and on release the view bounces back to the bound with a 220 ms decelerating animation. Double-tap and screen-reader zoom actions use the same 220 ms tween, while `setZoom()` / `resetZoom()` take effect immediately so you can restore an exact zoom level.
- **Page number and page jump** (page numbers start at 1):
  ```kotlin
  preview.setOnPageChangeListener { pageNumber, pageCount ->
      pageLabel.text = "$pageNumber / $pageCount"
  }
  preview.jumpToPage(2)
  ```
- **XLSX sheet switching and the standard tab bar component**:
  Call `preview.selectSheet(2)` to switch sheets (sheet index starts at 1), or use the standard `OfficeSheetTabs` component, which binds to the preview view in both directions and hides itself for non-XLSX documents:
  ```kotlin
  import cn.jingzhuan.lib.office.widget.OfficeSheetTabs

  val sheetTabs = OfficeSheetTabs(context)
  sheetTabs.attachTo(preview)
  container.addView(sheetTabs)
  ```
- **Headless metadata reading (`OfficeMetadata`)**:
  Read the document format, page count, size (in points) and sheet names offline in the background, without creating a View.
  This API reads only the minimal ZIP parts needed to determine the format and page count without building body, style or geometry models, making it suitable for document lists and batch inspection:
  ```kotlin
  import cn.jingzhuan.lib.office.OfficeMetadata

  OfficeMetadata.readAsync(context, uri, object : OfficeMetadata.Callback {
      override fun onSuccess(meta: OfficeMetadata) {
          Log.i("Office", "Format: ${meta.format}, pages: ${meta.pageCount}, sheets: ${meta.sheetNames}")
      }
      override fun onError(error: Exception) { }
  })
  ```
- **Offscreen cover / thumbnail generation (`OfficeThumbnail`)**:
  Render the first page of a document (DOCX / PPTX / XLSX) into a Bitmap within the given maximum bounds (scaled proportionally) on a background worker thread, without any UI view.
  Rendering uses first-screen scope parsing: PPTX renders only the first slide, XLSX parses only the first sheet, and DOCX lays out only down to the bottom of the first-page viewport:
  ```kotlin
  import cn.jingzhuan.lib.office.OfficeThumbnail

  OfficeThumbnail.load(context, uri, 300, 300, object : OfficeThumbnail.Callback {
      override fun onSuccess(bitmap: Bitmap) {
          coverImageView.setImageBitmap(bitmap)
      }
      override fun onError(error: Exception) { }
  })
  ```
- **Lifecycle cleanup**: call `preview.clear()` in `Activity.onDestroy()` or `Fragment.onDestroyView()` to release the image cache and remove private staging files promptly.
- **Parse result reuse**: metadata reading, thumbnails and full preview share a parse cache keyed by file path, size and modification time. Running "metadata → cover → open preview" sequentially on the same file avoids redundant parsing, and a fuller cached parse result can serve cover requests directly. Entries are automatically invalidated when the file size or modification time changes.

### 3. Online Link Preview and Cache Management

`viewer-online` downloads a direct file link or signed URL into the app's private cache directory (`cacheDir/office-preview/`) and hands the result to `OfficePreviewView` for rendering:

```kotlin
import cn.jingzhuan.lib.office.online.RemoteOfficeDownloader
import cn.jingzhuan.lib.office.online.RemoteOfficeLoader
import cn.jingzhuan.lib.office.online.RemoteOfficeRequest

val loader = RemoteOfficeLoader(context)
val request = RemoteOfficeRequest.builder("https://example.com/report.xlsx")
    .header("Authorization", "Bearer <token>")
    .displayName("report.xlsx")
    .build()

val task = loader.open(preview, request, object : RemoteOfficeLoader.Listener {
    override fun onProgress(bytesRead: Long, totalBytes: Long) {
        // totalBytes of -1 means the response did not declare Content-Length
    }

    override fun onDownloaded(result: RemoteOfficeDownloader.Result) {}

    override fun onLoaded(info: OfficePreviewView.Info) {}

    override fun onError(error: Exception) {
        showError(error.message)
    }
})

// Cancel the current task: task.cancel()
// Close when the page is destroyed: loader.close()
```

- **Security policy**: custom request headers are stripped on cross-origin redirects, and HTTPS-to-HTTP downgrade redirects are rejected.
- **Custom downloader**: uses the system `HttpURLConnection` by default. To use OkHttp or custom auth / proxy, implement the `RemoteOfficeDownloader` interface and pass it to the `RemoteOfficeLoader` constructor.
- **Clear idle cache** (files being downloaded or previewed are safely skipped):
  ```kotlin
  RemoteOfficeLoader.clearCache(context) { result ->
      val releasedBytes = result.deletedBytes
  }
  ```

## HarmonyOS NEXT Integration

The HarmonyOS package is `@jzdy/office` (API 12+, Stage model). It shares the same Rust parsing core as Android and supports:
- **DOCX / PPTX**: flow layout and Canvas slide rendering, asynchronous extraction and caching of embedded images, pinch zoom (1.0x–4.0x, yielding along a resistance curve beyond the bounds and bouncing back), double-tap zoom (1.0x / 2.0x, tweened), and native scrolling and panning while zoomed.
- **XLSX**: multi-sheet switching, frozen row / column headers, merged cells, wrap text, pinch / double-tap zoom (bounce-back and tween) and physics-based fling scrolling.

### 1. Install

```shell
ohpm install @jzdy/office
```

Or add it to the module's `oh-package.json5`:

```json5
{
  "dependencies": {
    "@jzdy/office": "^0.21.1"
  }
}
```

### 2. Use the Preview Component and Controller

Pass the absolute path of a document inside the app sandbox (e.g. under `cacheDir` or `filesDir`) to `OfficePreviewView`, and use `OfficePreviewController` to jump to pages, switch sheets and zoom:

```typescript
import { OfficePreviewController, OfficePreviewInfo, OfficePreviewView } from '@jzdy/office';

@Entry
@Component
struct PreviewPage {
  @State filePath: string = '';
  private previewController: OfficePreviewController = new OfficePreviewController();

  aboutToAppear() {
    const hostContext = this.getUIContext().getHostContext();
    if (hostContext) {
      this.filePath = `${hostContext.cacheDir}/sample.docx`;
    }
  }

  build() {
    Column() {
      OfficePreviewView({
        filePath: this.filePath,
        controller: this.previewController,
        onLoaded: (info: OfficePreviewInfo) => {
          console.info(`Loaded ${info.format}, pages: ${info.pageCount}`);
        },
        onError: (error: Error) => {
          console.error(`Preview error: ${error.message}`);
        },
        onPageChange: (page: number, pageCount: number) => {
          console.info(`Page: ${page}/${pageCount}`);
        }
      })
        .width('100%')
        .height('100%')
    }
    .width('100%')
    .height('100%')
  }
}
```

To get the parsed structured document model (`OfficeDocument`) directly, call the async API `NativeCore.parseDocumentAsync(filePath)`.

To read document metadata headlessly, generate offscreen cover thumbnails, or add a multi-sheet tab bar on HarmonyOS, use the ready-made standard APIs:

```typescript
import {
  readOfficeMetadata,
  renderOfficeThumbnail,
  OfficeSheetTabs,
  OfficeMetadataInfo
} from '@jzdy/office';

// 1. Headless metadata reading
const info: OfficeMetadataInfo = await readOfficeMetadata(filePath);

// 2. Offscreen cover / thumbnail generation (DOCX / PPTX / XLSX; call pixelMap.release() when done)
const pixelMap = await renderOfficeThumbnail(filePath, 240, 320);

// 3. Multi-sheet tab bar (just pass the controller to subscribe automatically; hidden for non-XLSX documents)
OfficeSheetTabs({
  controller: this.previewController
})
```

See the `demo-ohos` module for complete usage.

## macOS Native Integration (Swift Package)

The macOS module is located at `viewer-macos` (minimum supported version: **macOS 14.0 Sonoma**). It links directly to the Rust parsing core `jz-office-core` via a C-ABI bridge (`jz-office-macos`). The rendering pipeline is implemented natively on Apple's `CoreGraphics` + `CoreText` + `ImageIO` + `SwiftUI` / `AppKit`, providing symmetrical standardized component interfaces with Android and HarmonyOS NEXT.

### 1. Build XCFramework and Run Tests

```shell
./scripts/build-macos.sh
```

The script automatically compiles `libjz_office_macos.a` (universal `arm64` + `x86_64` binary when both targets are installed or `--universal` is passed), packages `viewer-macos/libs/CJZOffice.xcframework` and `viewer-macos/build/CJZOffice.xcframework.zip`, and runs Swift Package builds along with unit and offscreen rendering tests. You can also run the built-in macOS demo application directly:

```shell
cd viewer-macos && swift run JZOfficeMacDemo
```

### 2. Standardized Preview Component and APIs

```swift
import SwiftUI
import JZOffice

struct DocumentPreviewScreen: View {
    let fileURL: URL
    @StateObject private var controller = OfficePreviewController()

    var body: some View {
        VStack(spacing: 0) {
            OfficePreviewView(
                fileURL: fileURL,
                controller: controller,
                onLoaded: { info in
                    print("Loaded \(info.format), pages: \(info.pageCount)")
                },
                onError: { error in
                    print("Preview error: \(error.localizedDescription)")
                }
            )
            // Multi-sheet tab bar (automatically linked to controller; hidden for non-XLSX documents)
            OfficeSheetTabs(controller: controller)
        }
    }
}

// Headless metadata reading (supports sync read and async readAsync)
let meta = try await OfficeMetadata.readAsync(from: fileURL)

// Offscreen cover / thumbnail generation (DOCX / PPTX / XLSX; returns NSImage or CGImage)
let thumbnail: NSImage = try await OfficeThumbnail.renderAsync(
    from: fileURL,
    maxSize: CGSize(width: 240, height: 320)
)
```

## Resource and Security Limits

To prevent maliciously crafted documents (such as zip bombs or extremely long text) from causing out-of-memory errors or main-thread stalls, the library enforces strict bounds:

| Dimension | Limit |
| --- | --- |
| Input file / total expansion budget | Single file up to **128 MiB**; cumulative ZIP expansion budget up to **256 MiB**, at most **4096** entries |
| XML parsing | A single XML up to **4 MiB**, at most **60,000** nodes, nesting depth up to **64**; DTDs and path traversal are rejected |
| DOCX content | Cumulative text up to **8 MiB**, at most **5,000** table cells |
| PPTX content | At most **100** slides, at most **5,000** elements / nodes / cells in total; a single chart (line / area / column / bar / pie / doughnut / scatter / radar / combo) has at most **8** series and **4,096** data points |
| XLSX content | At most **32** sheets, up to **10,000 rows × 256 columns** and **128** charts per sheet, at most **50,000** stored cells, **5,000** drawing elements (charts / pictures / shapes / connectors / shape text counted together), **100,000** custom path commands, **16** levels of nested groups and **8 MiB** of text in total; cell preview is capped at **4,096** UTF-16 code units (excess is truncated with a warning) |
| Image decoding and caching | A single image part up to **16 MiB** compressed, longest edge up to **4,096 px**; the in-memory cache uses LRU eviction (Android pixel budget ≈ 8 million pixels / 30.5 MiB) |

## Repository Layout and Local Build

| Directory | Description |
| --- | --- |
| `core/` | `jz-office-core`: Rust core parsing library (ZIP/OOXML validation, style computation and platform-independent document model) |
| `viewer/` | Android core preview library (AAR) and JNI bridge (`viewer/native/`) |
| `viewer-online/` | Android online document download and cache module (AAR) |
| `demo/` | Android demo app (built-in samples, file picker and online preview) |
| `viewer-ohos/` | HarmonyOS NEXT preview library (`@jzdy/office` HAR) and N-API bridge (`viewer-ohos/native/`) |
| `demo-ohos/` | HarmonyOS NEXT demo app |
| `viewer-macos/` | macOS native preview library (Swift Package `JZOffice`), C-ABI bridge (`viewer-macos/native/`) and macOS demo app (`JZOfficeMacDemo`) |
| `scripts/` | Cross-platform native build scripts and JVM test cases |

### Build Commands

- **Rust core checks and tests** (Rust 1.88+):
  ```sh
  cargo test --workspace
  ```
- **Android build** (JDK 21, Android SDK 35, NDK `28.2.13676358`):
  ```sh
  ./gradlew :viewer:assembleRelease :viewer-online:assembleRelease :demo:assembleDebug
  ```
- **HarmonyOS NEXT build** (DevEco Studio and `ohrs`):
  ```sh
  ./scripts/build-ohos.sh
  ```
- **macOS native build and tests** (Xcode / Command Line Tools and Rust):
  ```sh
  ./scripts/build-macos.sh
  ```

For architecture constraints, dedicated test suites, sample generators and the Maven Central / OHPM release process, see [AGENT.md](AGENT.md) (Chinese).

## License

This project is licensed under the [Apache License 2.0](LICENSE).
