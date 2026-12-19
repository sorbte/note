# note-bench

M5 的可复现合成性能与检索质量基准。它是 `publish = false` 的内部 workspace 成员，不进入运行时二进制或对外 API。

- **只用合成占位数据**：在系统临时目录生成固定 id、路径、时间、内容与链接的 Markdown 笔记，每篇正文都标明是合成基准样本；不读取任何真实用户 vault/查询，不访问网络。
- **固定负载**：默认 2000 篇、约 4.96 MiB；混合有效/可信、未信任、过期、归档、别名、摘要、错误码与链接；固定时钟为 `2026-12-19T12:00:00Z`。
- **质量门槛**：18 个固定检查（含 12 个唯一答案 Top-1/MRR 用例）先于计时执行；任一失败时进程退出非零。`cargo test -p note-bench` 也会用 96 篇的小型确定性夹具运行同一门槛。
- **计时**：release profile 下取中位数；普通指标先预热 1 次，再取 7 个样本（`--repeats`）。`core.edit.incremental_reconcile` 是无预热的 7 个破坏性编辑样本；`core.reindex` 与 `core.search.rebuild_cache` 各 3 个样本（`--rebuild-samples`）且没有单独预热。计时包含真实公开 API 的对账、文件 I/O、解析、序列化与锁开销。
- **会写入什么**：只写入自身的临时目录（进程结束自动清理）。`core.edit.incremental_reconcile` 会向临时样本追加编辑标记；`core.search.rebuild_cache` 会删除该临时样本的缓存；不触碰仓库文件。

## 用法

```powershell
# 全套计时 + 质量门槛（默认 2000 篇、7 次、3 个重建样本）
cargo run --release -p note-bench

# 只跑质量门槛（不输出耗时表）
cargo run --release -p note-bench -- --quality-only

# 机器可读 JSON（stdout）；stderr 仅用于参数错误
cargo run --release -p note-bench -- --notes 2000 --repeats 7 --rebuild-samples 3 --json

# 小规模冒烟；至少 96 篇以覆盖全部锚点
cargo run --release -p note-bench -- --notes 96 --repeats 1 --rebuild-samples 1
```

选项：`--notes <N>`（≥96，默认 2000）、`--repeats <N>`（≥1，默认 7）、`--rebuild-samples <N>`（≥1，默认 3）、`--quality-only`、`--json`、`-h/--help`。

## 指标说明

| 指标 | 覆盖路径 |
|---|---|
| `core.search_generation.<query>.l8` | 仅对已对账 generation 执行 `search_in_generation`（索引查询、回源校验、排序） |
| `core.search.<query>.l8` | `NoteService::search` 端到端，含每次无变更对账与锁 |
| `core.reconcile.noop` / `core.graph.warm` | 无变更对账 / 读取派生图 |
| `core.doctor.warm` | `run_doctor(false)`（只读诊断） |
| `core.edit.incremental_reconcile` | 在临时样本追加一行后首次增量对账（索引提交、必要时的图更新） |
| `core.reindex` | `NoteService::reindex` 全量构建新 generation |
| `core.search.rebuild_cache` | 删除临时缓存后首次搜索（含自动重建） |
| `desktop.collect_all_items` / `desktop.review_from_service` | 桌面全库列表采集 / 评审视图 |
| `desktop.base_job` | 桌面 `refresh::run_base_job` 一次完整 base 刷新（含列表、评审、图与反向链接） |
| `desktop.list.search_broad` / `desktop.list.search_phrase` | 桌面 `browse::list_notes` 的搜索分支（`SEARCH_LIMIT = 2000`） |
| `quality.*` | 固定用例通过数、Top-1 数、MRR 与失败明细（JSON） |

## 限制

- 合成样本只用于回归与本轮前后对比，不代表任何真实用户知识库、查询分布或生产规模；不能替代 [M5 性能文档](../../docs/M5_PERFORMANCE.md) 所述的真实库标定。
- 未用硬件计数器/分配器剖析峰值 RSS 或临时内存；未控制操作系统页缓存、磁盘调度与后台噪声。JSON 虽输出 nearest-rank `p95_ms`，但 3/7 个样本下它等于最大值，不足以作稳健分位统计。请以同机同条件的中位数对比为准，不把小差异当成确定收益。
- 没有针对 GPU/窗口渲染、逐帧 UI 耗时、锁等待百分位的测量；这些仍以独立真实窗口/性能工具验收为准。
