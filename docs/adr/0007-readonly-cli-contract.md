# ADR-0007：独立只读 CLI（jz-office-cli）与最小机器可读契约

- **状态**：Accepted
- **日期**：2026-12-31
- **关联文档**：ADR-0001（三层分层与未来可选编辑边界）、ADR-0002（批注 sidecar 格式与原子落盘）、ADR-0006（可选 `pdf` feature 只读解析）

## 背景

`jz-office-core` 已具备纯 Rust、离线、无 GUI 依赖的 OOXML（DOCX / PPTX / XLSX）与 CSV / TSV 解析、轻量元数据速读、可配置安全限额（`ParseLimits`）、全文检索（`SearchOptions` 与语义锚点）以及外部批注 sidecar 读写与批量重定位能力。

当前这些能力仅通过各端原生桥接（Android JNI、HarmonyOS NAPI、macOS C-ABI）面向预览宿主交付，缺少一个直接面向命令行、CI 回归与 AI Agent 的轻量执行入口：

- 调试或复现三端解析、检索与批注问题时，缺乏标准化的单行命令行复现工具；
- AI Agent 与自动化脚本读取本地 Office 文档通常依赖 Python 工具链或 LibreOffice 转换，部署重且难以按结构切片读取，直接倾倒完整 `Document` JSON（含样式表与绘制几何）又会导致上下文载荷过大；
- 后续按 ADR-0001 落地可选编辑或按 ADR-0006 落地只读 PDF 解析时，需要一套提前约定好的命令面、寻址语法与错误信封，避免接口分叉。

## 决策

### 1. 独立 Workspace Binary Crate，对既有 SDK 零影响

- 新增独立 workspace 成员 `cli`（crate 名 `jz-office-cli`，可执行文件名 `jz-office`），仅单向依赖 `jz-office-core`（后续按需通过 Cargo feature 可选接入 `jz-office-pdf` 与 `jz-office-edit`）。
- `jz-office-core` 及各端预编译产物（Android AAR、HarmonyOS HAR、macOS XCFramework、Windows DLL、Web WASM）均不依赖 `cli`，默认产物体积、依赖图与编译耗时不受任何影响。
- 延续工作区约束：`rust-version = "1.88"`、纯 Rust 零原生库依赖、不引入 GUI / 字体 / 渲染栈，遵守 `unwrap_used = "deny"`、`expect_used = "deny"` 与 `undocumented_unsafe_blocks = "deny"`。

### 2. 首批动词集收敛为「只读 + Sidecar 重定位」，预留写动词槽位

每次 `jz-office` 调用均为独立无状态进程，不维护跨调用选区或会话状态。首批提供 7 个动词：

| 动词 | 签名（最小形态） | 职责与底层映射 |
|---|---|---|
| `info` | `jz-office info <file>` | 轻量元数据速读（复用 `metadata` 入口）：返回格式 `kind`、页数或工作表名列表、页面尺寸、文件大小与告警，不触发全量解析 |
| `outline` | `jz-office outline <file>` | 提取文档结构大纲（DOCX `outline` 标题树与三区块统计；XLSX 工作表名与有效行列范围；PPTX 幻灯片摘要；未来 PDF 书签树与页数），每项附可直接传给 `get` 的规范 `path` |
| `view` | `jz-office view <file> [--format text\|markdown\|json] [--scope full\|first] [--max-chars N]` | 面向阅读或 Agent 上下文输出整篇或首屏内容；默认输出紧凑纯文本，`--format json` 默认返回精简结构视图，`--raw-model` 可选输出完整 `core` 模型（`schemaVersion = 9`）用于调试 |
| `get` | `jz-office get <file> <path> [--max-chars N]` | 按统一路径精确读取单个块、段落、单元格/区域或幻灯片元素，避免拉取整篇文档 |
| `search` | `jz-office search <file> <query> [--case-sensitive] [--whole-word] [--limit N]` | 复用 `search_path_with_options`，返回命中片段、`SearchMatch` 原始语义位置及对应的规范 `path` |
| `annotate` | `jz-office annotate <list\|validate\|relocate> ...` | 首批限定为只读查询、校验与重定位，不开放新建/编辑/回复/删除批注：`list <sidecar>` 查询批注列表；`validate <sidecar> [file]` 校验 schema 版本与锚点不变量；`relocate <file> <sidecar> [--write \| --out <path>]` 执行批量重定位（默认只读输出结果，仅在显式指定 `--write` 或 `--out` 时经 `save_path` 原子落盘更新 sidecar），任何情况下均不修改原文档 |
| `help` | `jz-office help [command\|agent]` | 标准帮助输出；`help agent` 直接打印内嵌编译的精简 Agent 使用说明，与当前二进制版本同步发布 |

**写动词预留（不在首批实现）**：文档修改类动词（`set` / `add` / `remove`）、sidecar 增改删子命令以及原子事务动词（`batch`，支持 `--dry-run` 预演与 `--out` 副本输出、单步失败整单中止）作为保留动词与子命令名，留待后续批次与 ADR-0001 的 `jz-office-edit` 立项落地后按需接入。

### 3. 统一路径寻址语法与索引口径边界

路径均以 `/` 开头，面向命令行与 Agent 书写的节点序号统一采用 **1-based**（与页码、幻灯片号及 Excel 行号习惯一致）：

- **DOCX**：
  - 区域块：`/body/block[3]`、`/header/block[1]`、`/footer/block[1]`
  - 块内段落：`/body/block[3]/p[1]`
  - 表格单元格：`/body/block[3]/cell[2,4]`（第 2 行第 4 列）
- **XLSX / CSV / TSV**：
  - 工作表：`/sheet/<name>` 或 `/sheet[1]`（工作表名含 `/` 或空白时采用统一转义规则）
  - 单元格与区域：`/sheet/<name>/A1`、`/sheet/<name>/A1:C10`
- **PPTX**：
  - 幻灯片：`/slide[2]`
  - 幻灯片元素：`/slide[2]/element[1]`；表格元素支持 `/slide[2]/element[1]/cell[2,3]`
- **PDF（预留，随 ADR-0006 `pdf` feature 启用）**：
  - 页面：`/page[4]`

**索引口径边界**：路径字符串采用 1-based；JSON 载荷中透传自 `jz-office-core` 的既有协议字段（如 `SearchMatch` 与 `Anchor` 中的 `pageIndex`、`blockIndex`、`elementIndex`、`row`、`column` 及 UTF-16 `startChar`/`endChar`）保持 `core` 原生 **0-based** 不变，避免 CLI 与三端 SDK 产生两套坐标语义。同时 `outline` 与 `search` 结果统一附带可直接复用的规范 `path` 字段，调用方无需手工换算索引。

### 4. 稳定 `--json` 信封、退出码与错误码体系

全局参数支持 `--json`（机器可读模式）及 `ParseLimits` 透传选项（如 `--max-input-bytes`、`--max-expanded-bytes`）。

- **流分离**：启用 `--json` 时，stdout 严格只输出单个合法 JSON 对象；诊断日志仅写入 stderr。
- **JSON 信封版本**：引入独立的 `cliSchemaVersion`（初始为 `1`），与 `core` 文档模型的 `schemaVersion`（当前为 `9`）解耦演进。

成功响应形状：

```json
{
  "ok": true,
  "cliSchemaVersion": 1,
  "command": "search",
  "data": {},
  "warnings": []
}
```

失败响应形状：

```json
{
  "ok": false,
  "cliSchemaVersion": 1,
  "command": "get",
  "error": {
    "code": "not_found",
    "message": "Sheet 'Summary' was not found",
    "suggestion": "Run `jz-office outline <file>` to inspect available sheet paths",
    "candidates": ["/sheet/Sheet1", "/sheet/Q4"],
    "details": {}
  }
}
```

**固定退出码**：

| 退出码 | 含义 |
|---|---|
| `0` | 执行已完成（允许伴随非致命告警，统一放在 `warnings` 字段） |
| `1` | 文档或业务执行失败（文件不存在、解析失败、触发限额、路径未找到对应内容、sidecar 校验未通过等） |
| `2` | 命令行用法有误（未知命令、缺少必选参数、参数格式无效） |

**核心错误码（与 `jz_office_core::Error` 显式映射）**：

- 参数与路由：`usage`、`unknown_command`（附相近命令 `candidates`）、`invalid_path`、`not_found`（附可用路径或工作表 `candidates`）；
- 文件与解析：`file_not_found`、`io_error`、`invalid_archive`、`invalid_xml`、`invalid_document`、`missing_part`、`unsupported_format`（含 `.doc`/`.xls`/`.ppt`、加密文档、未启用 `pdf` feature 时的 `.pdf`）；
- 限额与批注：`limit_exceeded`（`details` 透传 `kind`、`limit`、`actual`）、`unsupported_sidecar_version`、`invalid_annotation`；
- 预留编辑错误码：`batch_failed`（未来附逐步状态明细）、`read_only_rejected`（如带数字签名文档）。

### 5. 安全边界与大输出保护

- 全程继承 `jz-office-core` 只读安全边界：不执行宏、公式计算或脚本，不发起网络请求，默认启用 `ParseLimits::default()`。
- 对可能产生超大输出的命令提供显式截断保护：`view` 与 `get` 支持 `--max-chars`，`search` 遵守 `MAX_SEARCH_MATCHES` 与 `--limit`；发生截断时在 JSON `data` 中返回 `truncated: true` 与实际边界信息，不静默丢弃数据。

## 考虑过的备选方案（已否决）

- **直接以 `core` 完整 `Document` JSON 作为 CLI 唯一输出，不设路径寻址与精简视图**：`Document` 包含全量样式表、边框、坐标与绘制路径，单份文档 JSON 体积过大，不适合终端查看与 Agent 上下文消费；保留 `view --format json --raw-model` 作调试出口，不作为默认契约，予以否决。
- **首版直接实现为常驻 MCP Server 而非无状态 CLI**：MCP 传输层与宿主适配演进较快，常驻进程引入额外生命周期管理成本；先建立无状态 CLI 与稳定 `--json` 契约，可直接服务脚本、CI 与具备 Shell 工具的 Agent，后续若需 MCP Server 仅需薄包装层转发，予以否决。
- **首批在 `annotate` 中同步开放 sidecar 写入（新增/回复/删除）**：会提前引入 CLI 参数层面的交互与并发写边界复杂度；首批收敛至只读查询、校验与显式重定位，降低契约面并保持 CLI 只读定位一致，予以否决。
- **将透传的 `SearchMatch` / `Anchor` 索引也改写为 1-based**：会破坏与三端 SDK 共享的 `schemaVersion = 9` 及 ADR-0002 定位契约，导致同一文档在 CLI 与移动端/桌面端坐标不一致，予以否决。

## 后果

- 仓库新增纯只读命令行交付面，可同时用于开发者调试、CI 语料回归与外部 AI Agent 集成。
- CI 需新增 `jz-office-cli` 的编译与契约测试（覆盖退出码、`--json` 信封形状、路径寻址边界、`annotate` 重定位与 `help agent` 输出），保证契约不漂移。
- 参数解析与格式化逻辑完全收敛在 `cli` crate 内，不污染 `core` 的最小依赖约束。
- 本记录仅确立最小 CLI 契约与架构边界；具体实现排期、任务拆分与分发方式不在本记录范围内。

## 未决问题

以下事项在实现启动前拍板：

1. **参数解析依赖**：在手工解析（零额外依赖）与轻量解析库（如 `lexopt` / `clap` 最小 feature）之间权衡二进制体积与维护成本。
2. **分发形态**：首批仅随 GitHub Release 发布预编译二进制，还是同步纳入 crates.io / Homebrew 分发。

## 状态与取代规则

> 本记录自接受后不修改原文。决策变更时新增一份 ADR 取代本记录，并将本记录状态改为 Superseded 并注明取代者编号。

- **2026-12-31**：状态定为 Accepted，确定独立二进制名 `jz-office`、`annotate` 首批范围（`list` / `validate` / `relocate`）与最小只读契约；实现未启动，排期另定。
