# 解析基准

`jz-office-core` 完整解析 + JSON 序列化的耗时基线。测的是
`parse_path_to_json`（不走 `parse_cache`），即冷解析一整份文档并产出
跨语言 JSON 模型的成本；平台层排版与绘制不在此列。

## 方法

```sh
cargo run --release -p jz-office-core --example bench_parse -- \
    --iterations 50 demo/src/main/assets/samples/sample.docx \
    demo/src/main/assets/samples/sample.pptx \
    demo/src/main/assets/samples/sample.xlsx
```

每个文件先预热 3 次（页缓存与分配器进稳态），再跑 N 次取
min / 中位数 / p95。样例是仓库自带的综合演示文档（合成夹具），
不是真实世界语料；数字只用于同机回归对比，不代表任意真实文档的耗时。

## 基线（2026-12-22，Linux x86_64，rustc 1.99.0，release）

| 文件 | 大小 | JSON | min | 中位数 | p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| sample.docx | 4,988 B | 21,560 B | 0.53 ms | 0.56 ms | 0.78 ms |
| sample.pptx | 63,453 B | 129,467 B | 6.19 ms | 6.36 ms | 7.16 ms |
| sample.xlsx | 8,180 B | 30,314 B | 0.98 ms | 1.00 ms | 1.08 ms |

n=50。换机器或换样例后数字不可直接比较；改解析热路径时在同一台
机器上重跑本命令，与上表对照中位数即可。
