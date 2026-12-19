# M5 性能与检索调优（2026-12-19 首轮）

> **状态与边界**：本轮落地了可复现的合成基准、固定检索质量门槛与首轮有测量依据的优化，本地 Windows 验证通过。**没有获得真实使用中积累的笔记与查询样本**，因此下文的绝对耗时只用于本轮前后对比，不构成对任何真实知识库的容量/延迟承诺；[ARCHITECTURE.md](ARCHITECTURE.md) §11.3 要求的真实库标定仍未完成，不把本轮称为 M5 最终验收。按用户要求，**不发布生产版本**；代码与文档正常提交并推送 GitHub Actions，最终代码提交 `e5a0a0e` 的 [run 50450483369](https://github.com/sorbte/note/actions/runs/50450483369) 三平台全绿（Windows 278 passed / macOS 277 / Ubuntu 277，0 failed；详见状态文档 §6.1）。

## 1. 范围与不变量

- 只做性能与检索质量调优：不改 Markdown 唯一真源、信任/时效/租约语义、默认过滤与 `omitted_*` 口径、搜索排序和路径同分规则，不引入新检索模型或语义检索。
- 不新增运行时依赖；基准工具 `note-bench` 仅作为 workspace 内的 `publish = false` 开发成员，复用 `note-core` / `note-desktop` 的公开 API。
- 优化前的验收门槛（按 2000 篇合成库的中位数）：
  - 正确性：既有测试、故障注入与固定质量用例全部通过；核心广命中的 `limit=1..N` 与不设上限的完整排序逐项一致；
  - 广命中 warm 搜索至少约 3×；无变更 `reconcile` / 代码错误码等低命中路径不回退超过 10%；
  - 全量重建、单篇增量对账、桌面 base 刷新与桌面搜索结果映射均应有可重复的明显收益；
  - 最后做一次全量 fmt / clippy / test 与代码/文档审查。
- 不做：向量检索、rerank 模型、修改 OR 检索口径/权重、并发压力测试或内存占用推断。本轮没有测量进程峰值 RSS，不宣称已优化桌面内存。

## 2. 可复现合成负载

工具位于 [note-bench](../crates/note-bench/README.md)，生成内容全部带“合成工程笔记、非真实用户资料”标识，固定 id、路径、时间、内容与查询集，不读取仓库外数据、不访问网络。

```powershell
cargo run --release -p note-bench -- --notes 2000 --repeats 7 --rebuild-samples 3
cargo run --release -p note-bench -- --quality-only
# 机器可读结果（stdout 为完整 JSON）
cargo run --release -p note-bench -- --notes 2000 --repeats 7 --rebuild-samples 3 --json
```

默认负载：

- **2000 篇 / 5,199,737 字节（约 4.96 MiB）**，16 个主题目录、`notes/topic-XX/note-NNNNN.md`；每篇约 2.5 KiB，含中文正文、英文标记、代码块、标签、摘要、时间与 1 条 `[[wikilink]]`（共约 1999 条解析链接）。
- 状态混合：**1720 篇**有效可信可被默认搜索命中（2000 篇减去未信任 100、已过期 100、已归档 80，三组互不重叠）；其余覆盖未信任、已过期、已归档；另设固定的别名、摘要、代码标识、中文标题、kind/tag 过滤、错误码 `EADDRINUSE`、命令 `cargo test --workspace` 等锚点笔记。
- 固定时钟为 `2026-12-19T12:00:00Z`（UTC），因此“过期 / 有效”等分类与运行日期无关。
- 计时为 release profile、同机同进程的中位数：普通指标先预热 1 次再取 7 个样本；`core.edit.incremental_reconcile` 为 7 个样本但没有预热（编辑本身是破坏性的）；`core.reindex` 与 `core.search.rebuild_cache` 为 3 个样本且**没有单独预热**（全量重建/删缓存本身是破坏性的）。没有控制冷页缓存与后台系统负载，故小幅差异（如 ±5%）视为噪声。
- 测量点：`note.search` 端到端（含对账）与 `search_in_generation`（仅索引查询/回源/排序）、无变更 `reconcile`、`graph`、`doctor`、单篇追加后的增量对账、`reindex`、删缓存后重建搜索、桌面 `collect_all_items` / `review_from_service` / `run_base_job` / `browse::list_notes` 搜索分支。

本机环境（仅用于说明复现条件）：Windows 11、Intel Core i7-11700、32 GB 内存、`rustc`/`cargo 1.100.1`，仓库根目录本地执行。

## 3. 基线与复测（中位数，毫秒）

| 场景 | 优化前 | 优化后 | 倍率（前/后） | 说明 |
|---|---:|---:|---:|---|
| `core.search_generation.cjk-broad.l8` | 534.29 | 5.71 | 93.6× | 仅索引查询 + 8 条回源，不含对账 |
| `core.search_generation.cjk-title.l8` | 540.58 | 5.87 | 92.2× | 中文标题词广命中 |
| `core.search.cjk-broad.l8` | 737.43 | 197.68 | 3.73× | 端到端含约 200 ms 无变更对账 |
| `core.search.english-broad.l8` | 737.68 | 196.16 | 3.76× | 英文常见词广命中 |
| `core.search.cjk-title.l8` | 737.99 | 197.66 | 3.73× | 中文标题词限 8 条 |
| `core.search.code-error.l8` | 201.39 | 193.17 | 1.04× | 低命中不回退 |
| `core.search.code-command.l8` | 201.93 | 194.28 | 1.04× | 命令查询不回退 |
| `core.search.code-identifier.l8` | 738.14 | 197.06 | 3.75× | 代码标识广命中 |
| `core.reconcile.noop` | 200.49 | 196.40 | 1.02× | 无变更对账在噪声范围内 |
| `core.graph.warm` | 198.13 | 197.03 | 1.01× | 缓存图读取在噪声范围内 |
| `core.doctor.warm` | 1425.79 | 562.96 | 2.53× | 图谱查找索引化 + 链接索引 |
| `desktop.collect_all_items` | 878.63 | 791.79 | 1.11× | 仍含整图 reconcile 与逐篇读取 |
| `desktop.review_from_service` | 1605.09 | 759.37 | 2.11× | 图谱/评审复用与查找优化 |
| `desktop.base_job` | 2698.35 | 1354.14 | 1.99× | 一次 base 刷新总耗时 |
| `desktop.list.search_broad` | 1316.59 | 767.22 | 1.72× | `search_notes` 宽命中（limit 2000） |
| `desktop.list.search_phrase` | 1316.24 | 711.73 | 1.85× | `search_notes` 中文短语 |
| `core.edit.incremental_reconcile` | 1094.87 | 244.47 | 4.48× | 单篇追加后的首次增量对账 |
| `core.reindex` | 1905.86 | 660.56 | 2.89× | 全量重建 generation |
| `core.search.rebuild_cache` | 2264.25 | 692.27 | 3.27× | 删除缓存后首次搜索（含重建） |

检索质量（优化前后一致，未针对合成查询调权重）：**18/18 个检查通过；12/12 个唯一答案用例 Top-1；MRR = 1.0000**。固定用例覆盖中英文、中文标题词、错误码、命令、代码标识、别名、摘要、kind/tag 过滤，以及未信任/过期/归档在默认搜索中的隐藏与 `include_*` 后可见。

## 4. 有测量依据的改动

### 4.1 核心检索（`crates/note-core/src/search.rs`、`index.rs`）

- **只取最终需要的源文件**：先读取所有匹配的已存储 path（不读正文），按“原始分数降序、path 升序”排序；维护大小为 `limit` 的、以最差入选者为堆顶的堆。由于回源后的时效系数只有 `1.0 / 0.95 / 0.90`（均不大于 1），当下一候选的原始分低于堆顶的最终分（或原始分相等且 path 不更小）时，其余候选不可能进入 Top-K，可安全终止。回源读取数从“全部匹配”降到通常约 `limit` 条；相等分数的整库命中也不再逐篇读源文件。这一结论基于现有排序语义，没有改 OR 查询口径、字段权重或 analyzer。
- **候选级诊断的有意边界**：提前终止后，`SearchOutput.warnings` 中“某条索引命中无法读取/已跳过/失效”类诊断只覆盖预检过 path 的候选与真正需要回源的候选；不会为了给最终 Top-K 之外的失效候选发提示而重读整个库。一致缓存与正常查询没有这类诊断；缓存损坏仍由对账/重建路径处理，返回结果和过滤口径不变。
- TopDocs 的 collector 上限只取 `num_docs`（不再被调用方传入的超大 limit 抬高分配），`total_matches` 直接由 TopDocs 的匹配数得出，省去一次基础 `Count`；`terms` 提到循环外复用。
- `SearchHit` 增加可选 `status / created_at / updated_at / revision`（`skip_serializing_if = "Option::is_none"`），让桌面排序/筛选直接复用核心已经回源校验过的字段。**这是向结构化搜索结果新增字段**：MCP/CLI JSON 读取方需容忍额外字段；核心的既有字段、类型与语义不变。另有 `#[serde(skip)] read_warnings`，由与 `NoteService::read_by_path` 相同的 `read_warnings` 生成，供桌面保持原 `NoteListItem.warnings` 文本（MCP/CLI JSON 不包含该字段）。
- `build_link_graph_refs` 支持直接借用已有 `SourceDoc` 集合构建图，避免为建图克隆全库源文档。

### 4.2 图谱与缓存（`crates/note-core/src/{links,index,service,lease}.rs`）

- 一次 `build_link_graph` 内预先建立小写 stem、标题、别名与无扩展路径的查找表，`wiki_matches` 从“每条 wikilink 扫描全库并重复小写转换”降为按候选查找；保持原大小写折叠、`.md` 处理、含斜杠路径、标题/别名同等匹配、歧义候选按路径集合排序与诊断顺序。
- `reconcile_current` 区分 `index_changed` 与 `graph_dirty`：图输入（路径、标题、别名、块、标题、链接等 `SourceDoc` 内容）未变时，只更新 Tantivy 索引与 manifest，不重建/重写 `graph.json`；新增、删除、正文或链接相关变更仍重建图，索引提交成功后才写图与 manifest 的故障顺序不变。
- 全新 generation 的首次索引改为 add-only，不再对不存在的旧文档逐个 `delete_term`；`reindex` 直接用重建结果返回 `IndexStatus`，去掉随后一次多余的全量对账。
- `active_summary` 仅在租约目录确认返回 `NotFound` 时直接返回空结果，避免对每篇笔记做两次无意义的租约文件探测；权限错误、损坏或非目录路径仍按原逻辑上报（租约生命周期、`.revoked` 标记与人工接管语义未改）。

### 4.3 桌面刷新与搜索（`crates/note-desktop/src/{browse,refresh}.rs`）

- `run_base_job` 只对账一次图，再把同一 `LinkGraph` 传给 `collect_all_items_with_graph` 与 `review_from_service_with_graph`，并通过新的核心 `backlinks_from_graph` 直接从同图派生反向链接；不再为列表、评审、反向链接各做一次额外的 `note.graph()/backlinks()` 对账。图生成失败时保留原来的独立回退，doctor 仍可产出报告。
- `search_notes` 直接由核心 `SearchHit` 映射为 `NoteListItem`（使用核心带回的 `read_warnings` 保持与原 `ReadResult.warnings` 相同的文本），去掉每条命中又一次 `read_by_path`（整文件读取与解析）。有效 AI 租约摘要通过一次 `all_active_summaries` 扫描按 id 回填，保持原 `NoteListItem.lease` 语义；租约状态不可读时与旧路径一样容忍为空。代价是桌面展示字段与核心回源快照的观察窗口进一步缩小，不再做二次源文件读取；核心自身仍对每个最终候选或检查过的候选重新校验源文件，未降低信任/时效安全边界。
- 评审条目构造先建 path/id 索引，替换逐路径线性查图；旧列表的 Relevance 排序预建 path→rank 映射，避免比较器内重复线性搜索。

## 5. 回归与验证

- 新增/扩展自动化：
  - `crates/note-bench/src/lib.rs` 2 项：合成库确定性；18 项固定检索质量门槛（CI 会运行）。
  - `crates/note-core/tests/search_cache.rs` 3 项：`capped_search_matches_full_ranking_for_every_limit` 对每个 `limit=1..N` 比较 `limit=N` 的完整排序、分数、总数与 `omitted_*`；`metadata_only_update_keeps_graph_cache_and_title_change_rebuilds_it` 验证仅 summary 更新不改写 `graph.json`、标题更新会刷新图并使搜索看到新摘要；`early_stop_bounds_index_drift_warnings_to_examined_candidates` 锁定“Top-K 之外不读源、不产生尾部漂移警告，完整搜索仍报告尾部漂移”的诊断边界。`crates/note-core/tests/move_delete_lease.rs` 另有 1 项 `#[cfg(unix)]` 测试验证租约路径为非目录时 `lease_status` 仍报错。
  - `crates/note-desktop/src/browse.rs` 2 项：`search_notes_projects_active_lease_summary_without_rereading_notes` 验证有效 AI 租约摘要仍回填到搜索列表项；`search_notes_preserves_read_by_path_warning_semantics` 验证未纳管与已替代笔记的逐条警告文本/集合与 `read_by_path` 一致。
- 2026-12-19 本地 Windows（`rustc/cargo 1.100.1`）：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过；`cargo test --workspace --all-targets` **278 passed、0 failed、0 ignored**（`note-core` 41，含新增 3：搜索上限差分、图缓存脏标记、提前终止诊断边界；`note-bench` 2；`note-desktop` 121，含新增 2：搜索租约摘要与警告文本等价；`note-runtime` 85、`note-mcp` 17、`note-cli` 12 保持）。另含 1 项 `#[cfg(unix)]` 租约非目录路径回归测试，在本地 Windows 不运行，Unix CI 会计入。原有模拟掉电/故障注入、缓存删除/损坏重建、并发 revision、租约/接管、信任失效与外部编辑测试全部通过。
- 运行 `note-bench --quality-only` 的 18/18、Top-1 12/12、MRR 1.0000 见第 3 节；无真实库样本，未做人工检索相关性标注、nDCG 或 RSS 采样。工具会输出 nearest-rank `p95_ms` 字段，但默认只有 3/7 个样本时该值等于最大值，本轮没有用它作稳健分位统计或验收结论。

## 6. 已知剩余项（如实保留）

- **真实样本标定未完成**：没有用户实际库/查询，合成夹具不能证明真实中文长文、复杂链接、重复 ID、异常 Markdown 或混合负载下的收益比例；本轮门槛不替代真实规模目标。后续应把脱敏真实库与查询离线导入同一工具/另行标定，再决定字段权重、analyzer 或 OR 口径实验。
- **固定成本仍在**：`core.search` 每次仍做一次无变更对账（本轮约 196–200 ms 的固定大头，含目录枚举、stat、manifest/图缓存反序列化与索引打开），因此端到端广命中约 3.7× 而非纯索引层的 90×；`core.graph`/`reconcile` 的小幅波动（1.01–1.02×）属于噪声，代表它们尚未被优化。
- **桌面 base 仍重复读源**：列表采集（逐篇 `read_by_path`）与 doctor（独立直接扫描全部源文件）各读一轮；本轮只去掉额外对账与重复图，未改为 core 单次快照。`desktop.base_job` 仍约 1.35 s。
- **搜索弹层仍然同步**：`ui_search.rs` 在 UI 线程调用 `search_notes`；本轮消除了二次整文件回读，但宽命中仍要等约 0.7–0.8 s（合成 2000 篇默认列表 `limit=2000` 路径）才能返回。未改候选上限、未改为后台 generation/latest-wins 搜索，输入体验仍有残余风险。旧列表的 `limit=2000` 宽命中也需要回源校验所有候选，收益主要是去掉二次读盘；为保持 `NoteListItem` 的警告与有效租约摘要，最终 `search_notes` 会生成来源警告并做一次租约目录扫描。
- **其他桌面热点未做**：每帧派生列表/图谱 view model、空闲 900 ms 全量读当前笔记、嵌入展开每帧读盘、重复 `VaultChanged`/保存后的 base 提交均未重构；这些属于已落地的 UI 重构范围，需协调真实窗口验收后再做。
- **未发布生产版本，三平台 CI 已通过**：基准只在本地 Windows 以 release profile 运行，Windows 实机验收范围未扩大；不发布生产版本。最终代码提交 `e5a0a0e` 的 [三平台 CI run 50450483369](https://github.com/sorbte/note/actions/runs/50450483369) 全部 success（Windows 278 passed / macOS 277 / Ubuntu 277，0 failed）；首次 `5e3336c` 的 CI 暴露并修复了 macOS FSEvents 下真实 watcher 忽略写入测试的时序假设（见状态文档 §6.1）。仍未做真实库标定、RSS/压力测试，也不把 M5 称为最终验收。
