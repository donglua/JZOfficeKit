# ADR-0006：可选 PDF 结构与文本解析（默认关闭的 pdf feature）

- **状态**：Accepted
- **日期**：2026-12-30
- **关联文档**：ADR-0001（物理隔离与零体积影响约束）、ADR-0002（批注 sidecar 与 `PdfAnchor` 预留）、ADR-0003（Windows 共享 C-ABI）、ADR-0005（Web WASM 桥接与 `wasm32` 约束）

## 背景

`jz-office-core` 当前聚焦于 OOXML（DOCX / PPTX / XLSX）与 CSV / TSV 的离线只读解析，各端默认产物体积控制在约 1 MiB 级别，不内置字体，也不引入 C / C++ 渲染引擎。

在批注侧，`core/src/annotations.rs` 已按 ADR-0002 预留了 `PdfAnchor` sidecar 变体，用于记录页序号与几何矩形，但核心库目前不解析 PDF，因此只负责字段校验而不执行重定位。同时集成 Office 与 PDF 文档的宿主缺乏统一的轻量元数据读取、大纲提取、全文检索与批注锚点重定位能力。

核心矛盾在于文档形态与约束边界：PDF 是面向页面绘制的底层指令流，而非 OOXML 式的语义 XML 树。如果直接内置完整的 PDF 渲染引擎（如 PDFium、MuPDF 或纯 Rust 光栅器），将与既有的 1 MiB 默认体积目标、纯 Rust 与 WASM 可移植性、不内置字体约束以及攻击面控制产生直接冲突。

## 决策

### 1. 默认关闭的 Cargo feature 与独立可选 Crate 物理隔离

- 新增独立可选的 workspace crate `jz-office-pdf` 承载 PDF 解析逻辑，在 `jz-office-core` 中以默认关闭的 Cargo feature `pdf` 挂接（不加入 `default` feature 集合）。
- 未开启 `pdf` 时，默认构建零新增依赖、零体积增量、零额外编译开销。
- 预编译交付产物（Android AAR、HarmonyOS HAR、macOS XCFramework，以及后续 Windows DLL 与 npm WASM 包）默认均不开启 `pdf`。由于预编译产物消费方无法直接切换 Cargo feature，后续若确有面向预编译接入方交付 PDF 能力的需求，沿用 ADR-0001 的单 FFI 桥接多 SKU 链接模型，不将其并入默认产物。

### 2. 首批能力收敛为结构与文本层，不做内置光栅渲染

`pdf` feature 首批范围限定为 L1（只读结构与文本层）：

- **轻量元数据速读**：读取总页数、各页尺寸（`MediaBox` / `CropBox`，单位为 `point`）、基础文档属性（标题、作者）及解析告警。
- **大纲目录**：提取 PDF Outlines / Bookmarks 树结构及目标页序号。
- **按页文本层与几何包围盒**：解析 Content Stream 文本算子（`BT` / `ET` / `Tf` / `Tj` / `TJ` / `Tm` / `Td` 等）与 `ToUnicode` / CMap 映射，按页提取文本及行/词级包围盒（单位为 `point`），并在 API 层明确规定页面坐标原点与坐标轴方向约定。
- **全文检索接入**：复用 `search` feature 的匹配语义（`SearchOptions`、`MAX_SEARCH_MATCHES`、片段提取），使宿主能通过统一检索契约查询 PDF 内容。
- **批注锚点增强**：支持基于文本层的 PDF 批注校验与重定位，同时对 ADR-0002 既有的纯几何 `PdfAnchor` sidecar 格式保持完全向后兼容；无文本层的扫描件或纯图像页维持几何锚点语义，重定位时不猜测位置。

渲染职责保持与平台原生能力分工：页面绘制交由平台自带 PDF 引擎或宿主渲染器（macOS `PDFKit` / `CGPDFDocument`、HarmonyOS `@kit.PDFKit`、Android `PdfRenderer` / `androidx.pdf`、Web `pdf.js`），直接复用系统 CJK 字体与操作系统安全更新。

PDF 结果不强行并入 OOXML 渲染模型：对外提供独立的只读数据结构与基于 reader 的入口（`Read + Seek` 及路径封装，兼容 ADR-0005 的 `wasm32` 约束），不将 PDF 塞入 `core/src/model.rs` 的 `Document`，也不破坏既有的 `schemaVersion`（9）。

### 3. 安全边界与资源限额

排除像素光栅渲染后，可以避开 PDF 历史上风险最高的攻击面（JBIG2 解码器、JPEG2000 解码器、TrueType / CFF / Type1 字形光栅化及透明组合成）。攻击面收敛至 PDF 对象与 XRef 解析、流解压（Flate / LZW / ASCII85 / ASCIIHex）、文本算子与 CMap 表解析。

PDF 解析遵循 `ParseLimits` / `LimitError` / `LimitKind` 的统一限额机制（具体默认阈值在实现阶段结合语料基准确定）：

- 输入文件总字节上限（复用 `max_input_bytes`，默认 128 MiB）；
- 流解压累计字节预算（复用 `max_expanded_bytes`，默认 256 MiB，防范 Flate / LZW 解压炸弹）；
- 最大对象数与间接引用最大嵌套深度（防范循环引用死循环与栈溢出）；
- 最大页数与提取文本总字节预算（防范内存耗尽）。

以下能力明确不支持或拒绝：

- 需要用户密码解密的 PDF（延续既有加密文档不支持口径；空用户密码的权限受限 PDF 是否允许读取，在实现阶段核实并定稿）；
- JavaScript 动作与脚本执行；
- 交互式表单执行；
- 内嵌附件提取或执行；
- 任何 PDF 写入或编辑操作。

代码继续遵守 workspace lint 约束（`unwrap_used = "deny"`、`expect_used = "deny"`、`undocumented_unsafe_blocks = "deny"`）及 FFI `catch_unwind` 隔离。引入的第三方解析依赖必须为纯 Rust 实现，无 C / C++ 原生库链接依赖，可编译至 `wasm32-unknown-unknown`，并需审计其 panic 路径。

### 4. 底层依赖选型门禁与未来渲染扩展边界

本记录不提前锁定具体第三方 crate。选型优先评估轻量、纯 Rust、零 `unsafe`、WASM 友好的语法解析库（例如 `hayro-syntax` 及同类候选），以便后续若确需纯 Rust 渲染时能够共用解析底座。

正式启动实现前，候选解析依赖须通过以下三项实测门禁：

1. **体积门禁**：单架构 Release（`opt-level = "z"` + LTO）开启 `pdf` 后的体积增量实测目标不超过 500 KiB；若超出上限，须评审确认后方可继续。
2. **语料门禁**：使用真实语料验证简体/繁体中文（CIDFont、`ToUnicode`、子集字体）、多栏排版、旋转页面、增量更新、XRef 流及对象流的解析准确度。
3. **跨平台与模糊测试门禁**：确认在 `x86_64-pc-windows-msvc` 与 `wasm32-unknown-unknown` 上编译通过，并补充独立 `fuzz` 目标，验证畸形 PDF 不触发 panic、死循环或无界内存增长。

未来若出现明确的离线或无头光栅化需求（如服务端缩略图、Windows C-ABI 或 WASM 独立预览），须另立 ADR，在 `pdf` 之上叠加第二个默认关闭的 `pdf-render` feature，提供按页/按 DPI 的有状态渲染句柄 API，且不改动 L1 文本与结构接口。

## 考虑过的备选方案（已否决）

- **默认启用 PDF 支持**：破坏约 1 MiB 的默认产物体积目标，并为仅需 OOXML 的集成方引入不必要的攻击面，予以否决。
- **首批即引入内置 PDF 渲染（PDFium / MuPDF / 纯 Rust 光栅器）**：PDFium 破坏纯 Rust、多端交叉编译与 WASM 兼容性，且体积增加 10 MiB 以上；MuPDF 的 AGPLv3 协议与 SDK 分发冲突；纯 Rust 光栅器仍会拉入字形与图像解码器导致数 MiB 体积增量，且在无内嵌字体的中文 PDF 上不自带字体仍无法正确显示，予以否决。
- **将 PDF 绘制指令转为 `core/src/model.rs` 的 JSON 模型交由各端 Canvas 绘制**：内嵌子集字体、裁剪栈、混合模式、渐变着色及 CMYK / ICC 色彩转换会严重失真，JSON 载荷庞大，且相当于在三端各自维护一套残缺的 PDF 渲染器，予以否决。
- **直接写入 `jz-office-core` 而不拆独立 crate**：PDF 对象与流模型和 OPC / OOXML 结构无关；拆分 `jz-office-pdf` 可保持核心职责单一与物理隔离，予以否决。

## 后果

- 默认不开启 `pdf` 时，各平台构建体积、依赖图与编译耗时均不受影响。
- CI 的 feature 组合检查需新增 `--features pdf`（以及 `--all-features`、`wasm32` 与 Windows 目标）验证，避免可选代码长期失修。
- 通过 Maven Central / OHPM / SPM / DLL / npm 接入预编译 SDK 的消费方无法直接切换 Cargo feature；若后续需要向该类消费方交付 PDF 能力，须按 ADR-0001 提供独立 SKU 打包方案。
- `core/src/annotations.rs` 中既有 `PdfAnchor` sidecar 序列化格式保持向后兼容；补充基于文本的重定位能力时，不得破坏纯几何锚点的读写行为。
- 本记录仅确立方向、边界与选型门禁；最终依赖 crate 选型、公开 API 签名、实现排期与任务拆分不在本记录范围内。

## 状态与取代规则

> 本记录自接受后不修改原文。决策变更时新增一份 ADR 取代本记录，并将本记录状态改为 Superseded 并注明取代者编号。

- **2026-12-30**：状态定为 Accepted，确立默认关闭的 `pdf` feature 与首批纯 Rust 结构与文本解析边界；实现未启动，排期与底层依赖选型实测另定。
