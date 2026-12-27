# ADR-0001：面向可选编辑的三层 Crate 拆分与双 SKU 交付模型

- **状态**：Accepted（方向已定；编辑线立项待定）
- **日期**：2026-12-27
- **关联文档**：《可选编辑方案 v2》（执行计划与待拍板清单在该文档维护，不在本记录范围内）

## 背景

JZOfficeKit 当前为只读文档解析 SDK：`jz-office-core` 负责基于 OPC（Open Packaging Conventions）的 OOXML 包读取与文档模型构建，并通过 FFI 桥接层向 Android / iOS / 鸿蒙三端交付原生库。其公开 API 与 `schemaVersion`（当前为 9）是三端接入的稳定契约。

引入可选编辑能力需要一条 `jz-office-core` 当前不具备的「写包」管线，核心能力包括：

- 未触碰部件的原始压缩流透传（`zip` `raw_copy_file`），避免无谓的解压与重压缩；
- `.rels` 关系表与 `[Content_Types].xml` 的一致性维护；
- 面向字节区间的 XML 扫描与局部拼接（物化时仅改写命中字节段）；
- 与读路径一致的解析限额（`ParseLimits`）与字符编码检测（写路径同样需读取原包并精确定位字节偏移）。

架构演进受以下三条硬约束限制：

1. **只读隔离**：只读版 SDK 公开契约不变、编辑逻辑物理上不进入只读产物、只读版零体积影响——现有只读客户不为编辑能力承担成本与风险。此约束的达成以实测门禁验证，见「影响与代价」。
2. **单一解析口径**：OPC 包的读取逻辑、编码检测与安全限额（`ParseLimits`）在全项目仅保留单一实现，读写路径不得漂移。
3. **非路径化数据源**：三端宿主接入常通过内存缓冲区、文件描述符或平台沙盒句柄读取文档，包数据源不得强依赖文件系统路径。

## 决策

整体采用无环三层 crate 架构（依赖仅单向收敛，下层对上层无感知）：

```text
jz-office-opc  (内部底层：OPC 读写管线、ParseLimits、编码检测)
   ▲       ▲
   │       │
   │  jz-office-core  (只读解析与文档模型；不暴露 opc，不依赖 edit)
   │       ▲
   │       │ (按需复用锚点定义)
   └─ jz-office-edit  (op 模型、分级手术器与校验；承载 L1/L2/L3 裁剪)
```

### 1. 新增纯内部基础 Crate `jz-office-opc`

`jz-office-opc` 沉淀通用 OPC 包管线，职责覆盖：

- 包读取/写入与未触碰部件的原始压缩流透传（`raw_copy_file`）；
- `.rels` 与 `[Content_Types].xml` 维护；
- 字节区间 XML 扫描与拼接工具；
- 统一的 `ParseLimits` 安全限额与字符编码检测。

包数据源抽象为 `Read + Seek` 或原始字节切片（`&[u8]`），不强依赖文件路径，以满足约束 3。该 crate 定位为纯内部实现层：不独立交付、不独立发版，且不出现在任何对外 Rust/FFI API 签名或公开类型中。

### 2. `jz-office-core` 迁移至 `jz-office-opc` 之上，公开契约不变

`jz-office-core` 的包读取、编码检测与 `ParseLimits` 改为委托 `jz-office-opc` 实现，消除底层重复代码。其现有公开 API 与 `schemaVersion`（9）保持完全不变，不 re-export 或透出任何 `jz-office-opc` 类型与细节，亦不依赖 `jz-office-edit`——只读客户对底座拆分无感知。

### 3. 新增 `jz-office-edit` Crate 承载编辑能力与分级裁剪

`jz-office-edit` 直接依赖 `jz-office-opc`，并按需引用 `jz-office-core` 的只读锚点定义；专注 op 模型、各级编辑手术器与校验。L1 / L2 / L3 的能力分级与 Cargo feature 裁剪严格收敛在 `jz-office-edit` 内部，避免能力分级逻辑渗入 `opc` 或 `core`。

### 4. 物化路线：字节区间手术 + 未触碰部件原始流透传

编辑物化采用「命中区字节改写 + 未触碰部件 `raw_copy_file` 透传」路线，不做全量 DOM 解析后重序列化。OOXML 文档包含大量 SDK 未完整建模的复杂排版、扩展属性与媒体部件，全量重序列化易导致静默失真或数据丢失，且带来高昂编解码开销；字节区间局部改写与原始流透传可最大程度保持原文档的逐字节保真度。此路线同时构成 `jz-office-opc` 写管线的基本形态。

### 5. 交付层双 SKU、单 FFI 产物模型

在**同一个** Rust FFI 桥接 crate 中按构建 SKU 控制链接集合：

- **只读 SKU（`JZOfficeSDK`）**：FFI 桥接 crate 仅链接 `jz-office-core`（间接依赖 `jz-office-opc`），`jz-office-edit` 物理上不进入编译与链接图；
- **编辑 SKU（`JZOfficeSDK-Edit`）**：在同一个 FFI 桥接 crate 中同时链接 `jz-office-core` 与 `jz-office-edit`（共享同一份 `jz-office-opc` 与 Rust 运行时），各端仍交付单个原生产物（Android `.so` / iOS `.xcframework` / 鸿蒙 `.har`）。

## 考虑过的备选方案（已否决）

- **方案 A：写管线直接塞进 `jz-office-core`**
  只读 crate 的职责边界与公开契约被写管线污染，体积与攻击面扩大，写逻辑的稳定性风险由全部只读客户承担（即使辅以条件编译，也难以彻底隔离内部耦合）。违反约束 1。
- **方案 B：写管线仅放 `jz-office-edit`**
  `jz-office-core` 与 `jz-office-edit` 各自维护一套 OPC 包读取、编码检测与 `ParseLimits` 实现，解析口径与安全限额必然随演进漂移，同一文档在读写路径上遵循两套标准。违反约束 2。
- **方案 C：`core` 与 `edit` 编译为两个独立库由宿主共同链接**
  静态库（`staticlib`）形态会触发 Rust 标准库（`std`）、`panic_handler`/全局分配器及共用依赖的重复符号冲突；拆为两个动态库（`cdylib`）则会打包两份 Rust 运行时与共用依赖，导致产物体积显著膨胀并增加跨库 ABI 复杂度。故采用单 FFI 桥接 crate、按 SKU 控制链接集合。

## 后果（影响与代价）

- **解析口径迁移风险**：`jz-office-core` 底层切换至 `jz-office-opc` 存在短期行为回归面，迁移时需以现有测试与真实语料回归验证解析语义等价；迁移完成后读写共享单一实现，长期收益为正。
- **只读 SKU 体积门禁**：`jz-office-opc` 并入 `jz-office-core` 依赖图后，须核验 `raw_copy_file` 在当前 `zip` feature 组合下的可用性，并实测只读 SKU 的产物体积增量（必要时通过 `opc` 内部 feature 隔离写路径代码）。若实测结果违反约束 1，须新增 ADR 修订本方案，不得带病推进。
- **Workspace 维护开销**：由单核心 crate 拆分为三层内部 crate 及双 SKU 构建配置，会引入少量 Cargo workspace 与多形态构建维护成本，以换取只读与编辑边界的物理隔离。
- **与 0.23 批注路线的解耦**：0.23 批注的 sidecar schema 与 `SearchMatch` 结构化定位字段预留属于批注路线图前置动作，独立于本记录所述编辑线是否立项，不受编辑线决策影响。

## 未决问题

以下事项不在本记录内决策，统一留由《可选编辑方案 v2》跟踪；若后续结论改变本文决策，须新增一份 ADR 取代本记录：

- 编辑线的立项决策与启动时点；
- 数字签名文档的处理策略（须在 E0 开工前定；拍板前物化器默认拒绝编辑带 `_xmlsignatures/` 的文档——此为临时规则而非最终策略）；
- 离线授权实现方式（运行时 License 校验与分 SKU 编译交付的取舍）；
- `xlsx` 公式缓存策略；
- L3 受限结构编辑的能力边界；
- 文档谱系归属；
- 授权分层策略。

## 状态与取代规则

> 本记录自接受后不修改原文。决策变更时新增一份 ADR 取代本记录，并将本记录状态改为 Superseded 并注明取代者编号。

- **2026-12-27**：状态定为 Accepted，确立三层 crate 拆分与双 SKU 单 FFI 交付模型；编辑线是否立项不在本记录决策范围内。
