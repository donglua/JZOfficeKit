# ADR-0005：Web 平台采用 WASM 桥接

- **状态**：Accepted
- **日期**：2026-12-30
- **关联文档**：ADR-0001（无环分层约束）、ADR-0003（新增平台桥接的结构先例；sidecar 由宿主成对管理的口径在本记录第 3 项延续）

## 背景

`jz-office-core` 当前经三套桥接层交付：Android（`viewer/native`，JNI）、鸿蒙（`viewer-ohos/native`，NAPI）与 macOS（`viewer-macos/native`，C-ABI），Windows 集成路线已由 ADR-0003 确定。Web 平台尚无交付路径，浏览器与 Web 宿主（在线文档工具、Web 版宿主应用、Node 服务）目前无法集成。

core 侧的前置条件基本具备：依赖全部为纯 Rust 实现（`zip` 的 `flate2` rust_backend 解压路径、`roxmltree`、`serde` / `serde_json`、`thiserror`），无原生库链接依赖；OOXML 已有字节流解析入口 `parse_reader`（`Read + Seek`），CSV / TSV（`csv::parse_reader_with_name`）与元数据速读（`metadata::read`）已有内部 reader 实现，JSON 协议模型已成套；格式能力按 Cargo feature 模块化（`docx` / `xlsx` / `pptx` / `csv` / `charts` / `search` / `annotations`），可按需裁剪产物；工作区 release profile 已做体积优化（`opt-level = "z"` + LTO）。与 Web 运行环境的差异集中在宿主能力（无文件系统、无文件修改时间、单线程），不在解析逻辑本身。

## 决策

### 1. 新增一家桥接，目录结构不变

沿用现有「一平台一桥接目录」的结构：工作区新增成员 `viewer-web/native`（crate 名 `jz-office-web`，`wasm-bindgen` 绑定），`viewer-web/` 下放 npm 包与 TypeScript 封装。现有成员与目录不做重组，Android、鸿蒙、macOS 三套桥接不受影响。

### 2. 接口形状复用现有 core API

- 输入走字节：JavaScript 侧传入 `Uint8Array`，桥接层以内存游标调用 reader 入口。OOXML 直接复用 `parse_reader` 系列入口；CSV / TSV 与元数据速读复用现有内部实现（`csv::parse_reader_with_name`、`metadata::read`），在 core 补充薄的公开 reader 入口，不另写解析逻辑。
- 输出复用现有模型与 JSON 协议（解析结果、元数据与全文搜索结果），wasm 桥接不另设一套结果模型；全文搜索复用 `search` feature 的 `search_document` / `search_document_with_options`（或 `SearchIndex`）并在桥接层序列化为 JSON，不依赖仅支持路径的 `search_path*_to_json`；内嵌部件按需读取复用已公开的 `Package::new` 与 `Package::read`。
- 目标为 `wasm32-unknown-unknown` + `wasm-bindgen`，浏览器与 Node.js 均可加载。

### 3. 宿主环境差异在 core 以条件编译收敛

以下差异以 `target_arch = "wasm32"` 条件编译或 feature 门控处理，不改动解析逻辑：

- path 系列入口（`parse_path`、`metadata_path_to_json` 等）在 wasm 构建中不暴露；
- 基于文件路径与修改时间失效的缓存（`parse_cache`、`package_cache` 与 `search` 中的索引缓存）依赖 `std::fs` 路径操作（`canonicalize`、`metadata`、`File::open`）并以 `Option<SystemTime>` 记录文件修改时间；在 wasm 构建中不启用这三处缓存（wasm 桥接的输入是内存字节，本无文件路径与修改时间可依，缓存按内容管理或不缓存）；
- 批注 sidecar 的文件系统落盘（`annotations` 的读、写与原子替换）属宿主行为：wasm 下批注数据以字符串形式由 JS 传入与传出，core 不做文件系统假设，延续 ADR-0002 与 ADR-0003「宿主负责成对管理」的口径。

### 4. 首批交付面

- 解析（DOCX / XLSX / PPTX / CSV）与全文搜索的结构化 JSON 输出，feature 组合可裁剪，默认组合与其它桥接保持一致。
- 批注接口首批不接：现有三套桥接均尚无批注导出接口，wasm 不单独先行，待桥接层批注接口统一设计时一并补齐（届时按第 3 项的字符串传入传出口径）。
- 不做渲染：Web 端的文档呈现由宿主基于结构化输出自行实现，与各平台 viewer 基于 core 模型自行渲染的现状一致。

## 考虑过的备选方案（已否决）

- **以服务端解析服务替代 wasm 桥接**：要求集成方部署服务并上传文件，交付形态与本地解析的定位不同；已有服务端能力的集成方亦可自行基于现有产物封装，不构成浏览器端集成的替代，予以否决。
- **经 C-ABI 绕行到 wasm**：在 `wasm-bindgen` 直连 core 之外再加一层 FFI，只增加维护面与体积，不带来能力增益，予以否决。
- **等批注桥接接口齐备后再立项**：批注导出在三套现有桥接均未落地，不构成 wasm 首批的阻塞项，予以否决。

## 后果

- Web 成为新的集成目标；core 的条件编译面新增 `wasm32` 一维，CI 需新增 wasm32 构建检查，保证 core 与 wasm 桥接在该目标上持续可编译；wasm 上的测试运行环境在实现阶段确定。
- wasm 桥接边界同样不得向 JavaScript 宿主泄漏未处理的异常，可预期错误统一以结构化结果返回；工作区 release profile 保持 `panic = "unwind"`（以继续满足 ADR-0003 约束）与 clippy 的 `unwrap_used` / `expect_used = "deny"`。由于 `wasm32-unknown-unknown` 默认不支持 Rust `std::panic::catch_unwind`（panic 会直接 trap），实现阶段需明确不可恢复 panic 的宿主侧边界处理方式（如通过代码约束避免 panic，配合 JavaScript 侧 `try/catch` 处理 `RuntimeError`）。
- 发布面新增 npm 包，其版本纳入既有版本对齐流程，与工作区版本保持一致；默认 feature 组合的产物体积在实现阶段实测并记录于发布说明，本记录不预设数值。
- 本记录只定方向与边界；实现排期、阶段划分与任务清单不在本记录范围内。

## 状态与取代规则

> 本记录自接受后不修改原文。决策变更时新增一份 ADR 取代本记录，并将本记录状态改为 Superseded 并注明取代者编号。

- **2026-12-30**：状态定为 Accepted，Web 平台 WASM 桥接路线与结构边界已定；实现未启动，排期另定。同日实施前修正背景与决策中关于 reader 入口（CSV / 元数据 / 搜索 / 部件读取）、缓存依赖（`std::fs` 与 `Option<SystemTime>`）及 `wasm32` panic 边界的表述。
