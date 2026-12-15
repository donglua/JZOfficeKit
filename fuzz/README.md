# 模糊测试（fuzz）

解析不可信文档的契约是返回错误，而不是 panic、挂死或无界分配。本目录用
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)（libFuzzer）对
`jz-office-core` 的解析入口做覆盖率引导的模糊测试，与根 workspace 隔离，
不进入发布构建与常规 CI（需要 nightly 工具链）。

## Target

| Target | 入口 | 种子 |
| --- | --- | --- |
| `parse_docx` / `parse_pptx` / `parse_xlsx` | 原始字节 → `parse_reader_scoped`（Full + FirstViewport）+ JSON 序列化 | `demo/src/main/assets/samples/` 综合样例 |
| `parse_csv` | 落临时文件 → `parse_path` + `metadata_path_to_json`（首字节奇偶切换 `.csv`/`.tsv`） | `seeds/parse_csv/` |
| `mutate_package` | 综合样例解开部件后结构化变异（改字节/截断/插入/删除/复制片段/数字改写/部件名变异），STORED 重打包后同上解析 | 输入首字节选样例，其余字节播种变异 |

原始字节变异大多死在 ZIP CRC 与中央目录校验，进不了 XML 解析层；
`mutate_package` 保证变异以正确 CRC 到达各格式解析器与限额组合面。

## 运行

```sh
rustup toolchain install nightly
cargo install cargo-fuzz --locked

# 以种子目录为初始语料；新发现的输入写入 corpus/<target>/（已 gitignore）
mkdir -p fuzz/corpus/parse_docx && cp demo/src/main/assets/samples/sample.docx fuzz/corpus/parse_docx/
mkdir -p fuzz/corpus/parse_csv && cp fuzz/seeds/parse_csv/* fuzz/corpus/parse_csv/
cargo +nightly fuzz run parse_docx -- -max_total_time=300 -timeout=10 -rss_limit_mb=2048
```

其余 target 同理。崩溃样本落在 `fuzz/artifacts/<target>/`（已 gitignore）；
修复后应把最小化样本加入 `core/tests/` 回归测试，并可回填为种子。
