# ADR-0003：Windows 兼容采用集成路线与共享 C-ABI

- **状态**：Accepted
- **日期**：2026-12-29
- **关联文档**：ADR-0001（无环分层约束与双 SKU 单 FFI 产物模型同样适用于新增的共享 C-ABI crate）、ADR-0002（sidecar 由宿主成对管理的口径在本记录第 5 项延续）

## 背景

`jz-office-core` 当前经三套桥接层交付：Android（`viewer/native`，JNI）、鸿蒙（`viewer-ohos/native`，NAPI）与 macOS（`viewer-macos/native`，C-ABI）。Windows 尚无桥接，core 也没有 Windows 上的构建与测试基线，Windows 宿主应用目前无法集成。

补齐 Windows 兼容有两类做法：一是再做一个独立的 Windows 查看器应用，二是把 kit 做成可被 Windows 应用集成的 SDK。本项目的定位是供宿主集成的解析 SDK，各平台查看器均为集成方；独立查看器意味着新增第三套渲染层，其与 core 模型的长期同步成本与该定位不符。

## 决策

### 1. Windows 兼容只做集成路线

Windows 兼容的交付目标是「可被 Windows 宿主应用稳妥集成」，不立项独立 Windows 查看器应用。未来如有明确的终端产品需求，另立 ADR 再议。

### 2. core 先行建立 Windows 基线

- `jz-office-core` 在 `x86_64-pc-windows-msvc` 上编译、Clippy、测试全绿，并纳入常驻 Windows CI。Windows ARM64（`aarch64-pc-windows-msvc`）不在首批范围，待有真实集成方需求后再增补。
- 平台差异在此层收敛处理，包括：
  - 文件系统路径、长路径前缀与缓存键归一化（核对 `fs::canonicalize` 在 Windows 下返回的 `\\?\` 前缀及缓存淘汰匹配口径）；
  - 文本与 sidecar JSON 显式 UTF-8（不回落系统代码页）；
  - CRLF / LF 归一化；
  - 文档被其他应用打开占用时的共享读与独占锁错误口径（区分对方允许共享读与完全独占两种情形，独占失败时返回明确错误）；
  - sidecar 临时文件替换在 Windows 文件占用与并发写入下的安全性；
  - Windows 默认线程栈下的深层解析。

### 3. C-ABI 抽共享 crate，macOS 与 Windows 共用

- 将 `viewer-macos/native` 中平台无关的 C-ABI 导出抽成共享 crate，作为统一导出层由 macOS 与 Windows 各自薄打包壳依赖，分别产出 `.a` / `.xcframework` 与 `.dll` / 导入库 `.lib`；此结构延续 ADR-0001 的双 SKU 单 FFI 模型（后续若引入 `jz-office-edit`，在共享导出层与平台薄壳按 SKU 控制链接集合）。Android JNI 与鸿蒙 NAPI 保持不变。
- C 头文件以共享 C-ABI crate 为唯一权威源维护（手写或由构建校验与 Rust 导出签名一致），包含跨平台符号导出宏（Windows `__declspec(dllexport)` / `__declspec(dllimport)`）与显式调用约定标注。
- 共享导出层遵循三条硬约束：
  - **panic 隔离**：所有 `extern "C"` 入口以 `catch_unwind` 拦截 panic，禁止异常跨 FFI 边界展开（前提：工作区 release profile 保持 `panic = "unwind"`）。有返回值的接口将错误与 panic 收敛为结构化错误码与错误信息；无返回值的清理接口（如缓存淘汰与清空）在边界内拦截 panic，不穿透宿主进程。
  - **版本与兼容协商**：新增 `abiVersion` / `schemaVersion` 查询入口作为契约。因现有 `jz_office.h` 结果结构体尚无错误码字段，允许在抽共享 crate 时同步完成一次 C-ABI 演进，并同步更新 `viewer-macos` 侧的 Swift 封装（`NativeCore.swift`）。
  - **成对释放**：凡由本库分配返回的字符串与字节缓冲区，一律提供成对的释放函数，宿主不得使用自有分配器释放。

### 4. 首批交付面

- 通用 C-ABI 产物（`.dll`、配套导入库 `.lib`、`.h`；首批不额外提供 Windows 静态库交付）与 Rust crate 直连两条路径，外加一个 C# P/Invoke 轻量示例，覆盖主流 Windows 宿主生态的接入方式。
- 首批 C-ABI 延续现有 `jz_office.h` 的文件路径入口集合，内存字节缓冲区等非路径 C-ABI 入口按后续需求另行扩展。
- NuGet、vcpkg 等包管理器分发与 Windows ARM64 不在首批范围，等有真实集成方需求后再立项；WinRT / COM 投影不做。

### 5. Sidecar 存储路径允许宿主覆盖

`jz-office-core` 的 sidecar 读写 API 继续接受调用方传入的完整路径，不在 core 内部硬编码默认目录。在集成约定层面，批注 sidecar 默认写原文件同目录，同时上层接口允许宿主传入覆盖路径。目录与权限策略（只读目录、受保护目录、应用私有目录等）由宿主决定，库不替宿主做文件系统假设。此项延续 ADR-0002「宿主负责成对管理」的口径。

## 考虑过的备选方案（已否决）

- **独立 Windows 查看器先行**：新增第三套渲染层的长期同步成本与 SDK 定位不符，予以否决。
- **为 Windows 复制一份平行的 C-ABI 桥接 crate**：两套导出面必然随演进分叉，维护与兼容协商成本翻倍，予以否决。
- **首批即发布 NuGet / vcpkg 或支持 Windows ARM64**：尚无真实集成方，先行放大构建与维护面，予以否决。

## 后果

- Windows 成为与现有三端同级的集成目标；共享 C-ABI 后，导出面的任何变更必须同时回归 macOS 与 Windows 两端。
- 工作区 `[profile.release]` 须保持 `panic = "unwind"`，不得改为 `abort`，否则 C-ABI 层的 `catch_unwind` 防护失效。
- CRT 链接策略（动态 / 静态）在实现阶段确定，并写入面向集成方的 Windows 集成文档，本记录不预先锁定。
- 两项验收无法由 CI 完全替代，需要真实 Windows 环境：文档被其他应用以共享读或独占方式打开时的实际行为，以及干净机器上的运行库依赖与系统安全软件对未签名 DLL 的实际表现。
- 本记录只定方向与边界；阶段划分、工作量与任务清单不在本记录范围内。

## 状态与取代规则

> 本记录自接受后不修改原文。决策变更时新增一份 ADR 取代本记录，并将本记录状态改为 Superseded 并注明取代者编号。

- **2026-12-29**：状态定为 Accepted，Windows 集成路线与共享 C-ABI 等边界决策已定；实现未启动。
