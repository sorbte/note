# 实施与验证状态（M0–M2）

> 更新日期：2026-12-18。对应口径：[ARCHITECTURE.md](ARCHITECTURE.md)、[M0_DECISIONS.md](M0_DECISIONS.md)、[ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md)。
>
> **范围声明**：当前已完成 M0（口径冻结、CI、验收用例映射）与 M1–M2（`note-core`、`note` CLI、stdio MCP）的实现；本地 Windows 自动化测试 56 项通过（含 7 项模拟掉电/故障注入），GitHub Actions 三平台 CI 真实全部成功（§6.1），DeepSeek Harness 真实模型会话已验证检索、自主先检索与 create→verify→trust→search→read 写流程（§6.2）。M3（纯 Rust 桌面应用）、M4（HTTP MCP、托盘/后台驻留、开机自启、定时通知与后台巡检）和 M5（仅性能与检索调优）**尚未实施**；HTTP 入口目前不存在。已验证范围不代表全部可能状态：物理断电硬件测试、真实模型对 move/delete/lease 的调用及 GUI/HTTP 均未验证；边界/故障恢复模拟属于当前 M1/M2 验收，不在 M5 范围。

## 1. 已实现内容

| 范围 | 实现位置 | 说明 |
|---|---|---|
| 领域模型、配置、时钟 | `crates/note-core/src/{model,config,clock,error}.rs` | 笔记元数据、三态字段补丁、IANA 时区下的 `today`、可注入 `Clock`、稳定错误码。 |
| Markdown 与存储 | `crates/note-core/src/{markdown,store,path_safety,platform,lock,fault}.rs` | frontmatter 拆分/校验/未知字段保留、正文 BLAKE3 摘要与整文件 revision、CRLF 保留、路径与符号链接/reparse point（含 Windows 目录联接）约束、跨进程锁（超时 `BUSY`）、原子替换与直接删除；Windows 原子替换用 `MoveFileExW(REPLACE_EXISTING \| WRITE_THROUGH)`；Unix `rename` 后 best-effort fsync 父目录；新进程首次持锁操作清理孤儿 `.note-tmp-*.tmp`（不跟随链接、跳过隐藏目录但含 `.note`）。 |
| 应用服务 | `crates/note-core/src/service.rs` | `create/read/update/append/verify/trust/move/delete`、人工入口 `adopt`（保留原文、拒绝无效 UTF-8）、创建与两阶段删除幂等（pending 恢复重验租约与调用方 revision）、`superseded_by` 自指/缺失/任一环检测、人工写使租约失效；幂等日志在 `<vault>/.note/idempotency/`。 |
| 链接与图谱 | `crates/note-core/src/{links,links_store}.rs` | 标准相对链接、wikilink、块引用、嵌入、标题/块 ID、反向链接、图谱、歧义/缺失/嵌入环诊断；`note_move` 尽力改写入站链接并逐篇报告失败；提取相对附件引用供 doctor 检查。 |
| 检索与缓存 | `crates/note-core/src/{index,search}.rs` | Tantivy 0.27.0 + `tantivy-jieba` 0.21.0；独立代码 analyzer；`<cache>/<vault-key>/v1/` generation + `CURRENT`；增量对账、严格全量哈希、缓存删除/损坏重建；成功对账/重建后清理不被 `CURRENT` 引用的 `gen-*` 孤儿 generation（含崩溃在 CURRENT 切换前/后）；搜索命中在落回源文件前重新校验索引路径仍在 vault 内；默认过滤、`omitted_*` 独立计数、源文件再校验；命中返回时效日期、核实者及信任评审信息。 |
| 租约 | `crates/note-core/src/lease.rs` | TTL 惰性过期、fencing token、`LEASE_HELD`/`LEASE_LOST`、人工接管/保存/移动/删除使旧 token 失效；记录在 `<vault>/.note/leases/`，不在可删除缓存中。租约记录暂时不可写时改用独立的 `.revoked` 标记（所有校验先查标记，fail-closed），响应带警告。 |
| 维护命令 | `crates/note-core/src/doctor.rs`、`crates/note-cli` | `note doctor`/`doctor --check`、`note reindex`、`note index status`、`note graph`、`note backlinks`、`note adopt`，以及配置、租约和人工入口命令；`doctor` 报告相对附件引用失效（`broken_attachments`、`broken_attachment`/`attachment_outside_vault`），不修改 Markdown。 |
| MCP stdio | `crates/note-mcp`、`note mcp` | 行分隔 JSON-RPC 2.0；`initialize`/`notifications/initialized`/`tools/list`/`tools/call`；9 个工具（`note_*`，含 `note_lease`）；`instructions` 与双输出（`structuredContent` + 文本）；stdio 默认关闭，支持 `read-only` / `create-only` / `read-write` 模式；`note_create` 拒绝 `path`，`--mode` 省略时保留已有模式。 |
| M0 文档与 CI | `.github/workflows/ci.yml`、`.gitignore`、`docs/{M0_DECISIONS,ACCEPTANCE_TESTS}.md`、[MCP 客户端配置](MCP_CLIENT_SETUP.md) | 三平台 Windows/Linux/macOS 真实 GitHub Actions（fmt、clippy、test）；验收用例映射与决策记录；实际运行记录见 §6。 |

## 2. 使用入口

```powershell
note --vault "<VAULT_PATH>" init --timezone Asia/Shanghai
note --vault "<VAULT_PATH>" create "示例标题" --body "正文" --verified --verification-basis "核实依据"
note --vault "<VAULT_PATH>" trust "<NOTE_ID>" --expected-revision "<REVISION>" --trusted true --basis "评审依据"
note --vault "<VAULT_PATH>" search "关键词"
note --vault "<VAULT_PATH>" read --id "<NOTE_ID>"
note --vault "<VAULT_PATH>" adopt "notes/unmanaged.md" --title "被纳管标题"
note --vault "<VAULT_PATH>" doctor --check
note --vault "<VAULT_PATH>" config set-stdio --enabled true --mode read-write
note --vault "<VAULT_PATH>" mcp
```

- 缓存默认位于操作系统用户缓存目录；可用 `--cache-dir "<CACHE_ROOT>"` 或 `NOTE_CACHE_DIR` 覆盖缓存根目录（实际索引仍在其下的 `<vault-key>/v1/`）。缓存可整个删除，下一次搜索从 Markdown 重建。
- `--vault` 可用 `NOTE_VAULT` 或当前已初始化目录；`note init` 只创建 `.note/config.toml`、`notes/`、`assets/`，不会初始化 Git 或自动提交。
- stdio MCP 默认关闭。手动开启后由 AI 客户端启动 `note mcp --vault "<VAULT_PATH>"`，**不要求桌面应用运行**；客户端配置、规则模板与协议版本见 [MCP_CLIENT_SETUP.md](MCP_CLIENT_SETUP.md)。`note config set-stdio` 的 `--mode` 可省略（保留当前模式；首次默认 `read-write`），关闭再开启不会重置只读/仅创建模式。
- `note adopt "<PATH>" [--title "<TITLE>"]` 是人工 CLI 入口（MCP 不提供）：把未纳管 Markdown 的完整原文保留为正文（包括旧的不合法 frontmatter），分配新 `id` 与未核实/未信任系统字段；随后可按正常流程 `verify`/`trust`。无效 UTF-8 拒绝改写。
- 运行时状态目录为 `.note/locks/`、`.note/leases/`（含 `.revoked` 标记）与 `.note/idempotency/`（不含正文的创建/删除幂等日志）；均已列入 `.gitignore`，不应备份或同步。
- `Cargo.lock` 保留在仓库中并固定实际依赖版本；M0–M2 不包含 `rmcp` 或 WebView/GUI 依赖。

## 3. 本轮实际验证记录

验证环境：本地 Windows 环境，`rustc 1.100.1`、`cargo 1.100.1`；时间 2026-12-18（Asia/Shanghai）。以下仅为本地执行记录，不等同于 GitHub Actions 三平台结果。

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过（无告警） |
| `cargo test --workspace --all-targets` | 通过：56 个测试，0 失败，0 忽略（核心 38、MCP 协议 6、CLI/MCP 端到端 5、崩溃/故障注入 7） |

测试分布（含 2 个 `#[cfg(windows)]` 专项与 7 个仅在 `debug_assertions` 下编译的 `NOTE_TEST_FAULT` 故障注入测试；因此非 Windows 可运行 54 个，release 测试运行会跳过这 7 个崩溃测试）：

- `crates/note-core/tests/storage_and_lock.rs`（7）：路径/便携命名规则、以真实 Windows 目录联接/Unix 符号链接替换 `notes/` 后默认/显式创建与按路径读取被拒绝且不进入索引、原子替换无残留、目标存在不覆盖、同进程锁超时 `BUSY`、真实子进程持锁（握手信号释放，无固定 sleep 窗口）的跨进程锁竞争与恢复。
- `crates/note-core/tests/markdown_and_model.rs`（6）：未知 frontmatter 字段保留、CRLF/BOM、异常文档降级未纳管、补丁/默认值反序列化、时效优先级与日期边界、信任摘要绑定、三态复核策略、IANA 时区跨日边界。
- `crates/note-core/tests/links_graph.rs`（5）：四类链接解析、代码区忽略、目标解析/歧义/缺失/嵌入环诊断、目标集合变化后的重解析、移动链接替换与范围校验。
- `crates/note-core/tests/service_notes.rs`（6）：上述 5 项服务语义，以及未纳管 Markdown 人工 `adopt`（原文保留、新 id、可继续 verify/trust、重复 adopt 与无效 UTF-8 拒绝）。
- `crates/note-core/tests/search_cache.rs`（6）：`omitted_*` 独立计数与过滤、中文/代码/错误码查询与查询注入安全（无词查询严格返回 `INVALID_INPUT`）、缓存删除/`CURRENT`/图谱/索引损坏重建、索引失败时 Markdown 先提交并可恢复、外部编辑/信任失效/`doctor --check`/重复 ID/未纳管/外部重命名与删除、并发同 revision 恰一成功且持久化 revision 等于胜出者返回 revision。
- `crates/note-core/tests/move_delete_lease.rs`（8）：移动保留 id/revision、四类入站链接改写、重试幂等、冲突/越界、不更新回链后的 doctor 断链；Windows 专项用真实文件共享锁触发逐篇回链部分失败（`updated`/`failed` 同时非空、不回滚移动）；`doctor` 报告移动后失效的相对附件引用、忽略远程/行内代码/围栏代码中的引用；直接删除无 trash 与幂等重试；pending 删除恢复重验租约与调用方 revision（接管后旧 token `LEASE_LOST`、错 revision 冲突且保留文件）；AI 租约与人工接管；TTL、续期、释放、fencing、人工保存/移动使旧 token `LEASE_LOST`；Windows 专项在租约文件被占用时人工保存走 `.revoked` fail-closed 标记并警告、旧 token `LEASE_LOST`、后续 acquire 清除标记。
- `crates/note-mcp/tests/protocol.rs`（6）：四个 MCP 协议版本协商、`instructions`、JSON-RPC 与工具错误区分、9 工具 schema、写权限模式、`note_read` 路径/越界、租约续期与释放、冲突提示。
- `crates/note-cli/tests/cli_and_mcp.rs`（5）：CLI 全流程与退出码（含 `adopt`、配置关闭/重开保留 `read-only` 模式）、stdio 默认拒绝/手动开启、真实子进程 stdio 全流程（创建→评审→核实→更新失效→复核→租约→移动→删除幂等）、外部编辑后默认搜索隐藏与重评恢复（含中文/代码检索）、只读模式/畸形输入、两个 CLI 进程同 revision 冲突。
- `crates/note-cli/tests/crash_recovery.rs`（7，`#![cfg(debug_assertions)]`）：真实 `note` 子进程在 `NOTE_TEST_FAULT` 注入点被 `abort` 或原子替换注入 I/O 失败后，由新进程恢复——
  1. Markdown 写入在临时文件刚创建/半写/写后未 fsync/替换前中止：源文件逐个字节保持旧提交，父进程验证孤儿临时文件存在，随后 `doctor --check` 触发清理且无残留，下一次正常更新成功。
  2. 替换后中止：新源文件完整落盘，旧 revision 冲突；默认搜索 reconcile 后不返回未信任笔记，放宽搜索能读到且 `trust.effective=untrusted`/`trust.declared=untrusted`（经 `note` 的更新在写盘前已清空信任）；索引不回滚源文件。
  3. 模拟掉电后 rename 丢失：正常写入 v1 后把旧 v0 源字节写回（缓存/manifest 仍是 v1），新进程对账把索引收敛回 v0，旧 token、旧信任与 body 按 Markdown 恢复，v1 词条不再命中。
  4. 删除在 pending 记录后/unlink 后中止：分别重试同一幂等键恢复（`already_deleted=false/true`），幂等日志 pending→completed、无 `.note/trash/`、索引最终移除。
  5. 索引重建在 CURRENT 切换前中止（旧 generation 仍服务、孤儿 generation 被回收）与增量提交在 Tantivy commit 后/manifest 写入前中止（manifest 仍旧，下一次搜索幂等重放、新旧词条正确，外部改正文的信任失效为 `body_changed`）；`doctor --check` 与无临时文件断言通过。
  6. `.note/leases` 下原子替换全部注入 I/O 失败时，人工保存在响应中明确警告 `lease invalidation failed` 且不落 `.revoked`；旧 token 在降级状态仍可用（真实复现并断言），故障解除后 `lease takeover` 成功并让旧 token 返回 `LEASE_LOST`。
  7. 移动在 `atomic_move_no_replace` 前/后中止：之前中止时源/链接未变，正常重试成功并改写入站链接；之后中止时目标文件字节完整、id 可查，`doctor` 报告尚未改写的入站断链，重试同路径移动为幂等成功（旧链接仍留给 doctor 报告，不假装修复）。

## 4. 验收口径对照（详见 [ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md) §3）

| 口径 | 当前结论 |
|---|---|
| A01、A02、A04、A05、A06、A10、A12 | 本地自动化通过（stdio + 核心/CLI；GUI 入口属 M3，不在此结论内）。A05 的边界/策略由核心测试覆盖，MCP 侧覆盖默认未核实未信任、`note_verify` 记 `ai`、`review_policy=none` 与默认过滤；未纳管文件现可经人工 `note adopt` 后进入正常核实/信任流程（GUI 纳管入口属 M3）。A12 的归档 `include_inactive` 由核心测试覆盖。 |
| A03 | 核心与 stdio 的信任可见性、元数据/正文更新与旧 revision 冲突通过；GUI 保存场景未实施（M3）。 |
| A07 | stdio 的 stdout 纯净、EOF 退出与不依赖桌面进程已验证；HTTP/后台驻留/托盘/自启属 M4，未实施。 |
| A08、A09、A13、A14、A15 | 本轮覆盖部分通过：并发/租约/缓存故障/外部变更/路径越界（真实符号链接/Windows 目录联接测试）/移动/图谱/stdio 默认关闭已有测试；新增模拟掉电/进程中止/故障注入测试覆盖写入、替换、pending/unlink 删除、移动前后、索引 generation 切换/增量提交、租约双写失败；A13 的逐篇部分失败与相对附件引用失效由 Windows 本地真实文件共享锁/移动场景验证（MCP 进程层 `failed` 非空分支未触发）；桌面应用（M3）、HTTP（M4）、开机自启/托盘/通知/巡检（M4）未实施。三平台真实 CI 与真实 AI 客户端结果见 §6。 |
| A11、A17 | A11 的三平台 CI 结果见 §6；开机自启、托盘、通知、后台巡检属 M4，仍未实施。 |
| A16 | 本轮未引入性能基准、压力测试或调优；M5 才进行。 |

## 5. 未完成、边界与已知限制

- **M3/M4/M5 未实施**：没有 `note-desktop`、egui 编辑器/图谱/反向链接面板、HTTP MCP、系统托盘、开机自启、后台巡检/通知或 HTML 导出；架构文档中这些仍是后续契约。M5 仅做性能与检索质量调优，不再承担边界/故障恢复测试。
- **已验证范围与剩余跨平台未知**：GitHub Actions 三平台已真实运行成功（§6），DeepSeek Harness 真实模型会话已验证检索、自主先搜、create/verify/trust/search/read（§6）。仍未验证：真实 AI 会话经模型调用 `note_move`/`note_delete`/`note_lease`（这些由 stdio 子进程端到端测试覆盖）；Windows 目录联接/文件锁特定行为不能从 Linux/macOS 运行外推；大小写不敏感与 Unicode 规范化等价尚无专项测试（不宣称完全覆盖）。
- **持久性与掉电边界（当前阶段已做模拟）**：临时文件先 `sync_all`；Windows 原子替换请求 `MOVEFILE_WRITE_THROUGH`；Unix `rename` 后父目录 fsync 为 best-effort（失败不反悔已提交替换），Windows 未单独刷目录。已用 `NOTE_TEST_FAULT` 调试注入在临时文件创建/半写/fsync/替换前、替换后、移动前后、删除 pending/unlink 后、索引 commit 后/manifest 前、generation 切换后等边界真实中止子进程，并由新进程恢复（7 项崩溃测试，见 §3）。这验证应用层提交顺序、孤儿清理与索引/幂等恢复；**不是硬件断电/断电仪测试**，不证明真实掉电瞬间的文件系统元数据持久性或所有盘上状态，也不把 Unix 目录 fsync 升级为硬保证。
- **外部编辑边界**：`note` 不强制外部编辑器遵守锁/revision；同一篇笔记不要同时在多个地方修改。外部编辑若刻意保留相同大小与 mtime，快速对账可能看不到变化，但读取/搜索会按源文件重校验，`note doctor --check` / `note reindex` / 重建缓存会做全量哈希并修复。
- **移动与附件**：`note_move` 只原子移动笔记文件，不移动附件、目录或整篇笔记的出站相对链接；入站链接改写只处理可纳管笔记，未纳管来源会被跳过并给出警告，由 `doctor` 报告残留。入站链接改写跨多篇、非事务，部分失败不回滚移动。相对附件引用（含图片/非 `.md` 链接）失效由 `doctor` 的 `broken_attachments` 报告，不自动修复，也不检查 HTML `<img>`/`srcset` 等非 Markdown 语法。
- **纳管边界**：`note adopt` 是人工 CLI 路径；MCP 不提供纳管/任意路径创建，GUI 纳管入口属 M3。adopt 将旧文件全部文本保留为正文，不自动迁移/修复其中不合法的 YAML；无效 UTF-8 被拒绝而非有损转换。非笔记附件通过 Web/嵌入读取的权限边界属 M3 GUI，当前未提供附件浏览功能。
- **租约失效降级（已注入验证）**：正常路径替换租约记录；若记录文件被占用，落独立 `.revoked` 标记使旧 token 仍失败关闭并在人工写响应给出警告（Windows 文件共享锁专项）。若租约记录与 `.revoked` 标记都写失败（如磁盘满/目录不可写），响应明确警告 `lease invalidation failed`，但该降级状态下旧 token 仍可能被接受，直到 `note lease takeover <id>` 成功清理；`crash_recovery.rs` 通过真实 I/O 故障注入复现并断言该行为与恢复路径。`doctor` 当前不单独列出失效标记或损坏租约文件。
- **幂等日志增长**：`.note/idempotency/` 内的创建/删除记录（仅 id/路径/revision/幂等键，不含正文）当前不自动清理，长期使用需后续维护/清理策略（属 M3/M4 范围）；创建幂等键 `request_id` 存在 frontmatter 中，不进入结构化输出或搜索命中，但会随 `note_read.raw` 的完整原文可见。
- **未做安全边界声明**：`trusted` 是质量/来源评审流程，不是防提示注入的硬边界；`note_delete` 的“用户明确同意”是 AI 行为规则，服务端不验证对话同意。当前不支持多设备同时写入、自动合并、CRDT、内置版本历史或回收站。
- **暂不支持的 MCP 协议版本**：M0–M2 协议白名单为 `2024-11-05`、`2025-03-26`、`2025-06-18`、`2025-11-25`；未宣称支持 `2026-07-28`。

## 6. 真实 CI 与真实 AI 客户端验证记录（2026-12-18）

### 6.1 GitHub Actions 三平台 CI

仓库 `sorbte/note` 的 master 分支已实际触发并完成 GitHub Actions（`.github/workflows/ci.yml`，每平台执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`）：

- 运行：[CI #50104476882](https://github.com/sorbte/note/actions/runs/50104476882)，提交 `f38efaa`（含 6 项崩溃/故障注入测试的版本），**Windows、Ubuntu、macOS 三个 job 全部成功**。
- 实际测试数：Windows 55 passed；Ubuntu 53 passed；macOS 53 passed；三平台均无失败。差异来自 2 个 Windows 专用锁/目录联接测试在非 Windows 跳过（7 项崩溃测试在三平台 debug 构建均运行）。
- 之后提交只新增第 7 项移动中止边界测试和文档；最新 master 的 CI 运行结果以 GitHub Actions 页面为准，本地 Windows 全量已通过 56 个测试。
- 首次运行 `50100686273` 的 Windows/Ubuntu 成功，但 macOS 在排队后被取消，未作为通过证据；通过证据仅取成功完成的三平台运行。

### 6.2 DeepSeek Harness 真实 AI 客户端（stdio MCP）

客户端：本机安装的 DeepSeek Harness `0.3.0-rc.3`，使用其官方 `@deepseek-ai/dsh-mcp-client`（stdio，serverName=`note`，命令为构建的 `note.exe mcp --vault <临时测试 vault>`）。通过 `dsh --profile headless --patch <临时 overlay>` 在真实模型 `deepseek-flash`（DeepSeek account 路由）上运行；overlay 只位于临时目录，未写入仓库或持久修改用户 Desktop profile。测试 vault 为临时目录，不在仓库内。

| DSH 会话（真实模型） | 用户提示性质 | 实际工具调用序列 | 结果与独立核对 |
|---|---|---|---|
| `session-df633c74-53af-4f49-a244-779d0a61dab9` | 明确要求检索并读取 | `mcp__note__note_search` → `mcp__note__note_read` | 模型回答口令 `蓝鲸-4721`、标题、`trust.effective=trusted`、`freshness=fresh`，与测试 vault 一致；会话最终 `completed`。 |
| `session-ad49ddf8-0d1c-4abb-b7fc-136d78bfc17c` | **未点名任何工具**，只问“记忆里…验证口令…只回复口令” | 仅 `mcp__note__note_search` | 模型自主先查知识库并只回复 `蓝鲸-4721`；证明 `instructions`/工具描述在真实 DSH 会话中被接收并触发先检索行为（单次会话证据，不是对所有提示的统计保证）。 |
| `session-d22f543e-d62e-4db4-af4d-2ac6338d3236` | 要求完成新建→核实→信任→默认搜索→读取 | `mcp__note__note_create` → `mcp__note__note_verify` → `mcp__note__note_trust` → `mcp__note__note_search` → `mcp__note__note_read` | 模型逐步使用上一步返回的 revision；最终 `note id=01MA2E4DFVHTSED4QYZZ7TMH8N`、`revision=blake3:e050a56a56d4b1f69729d32414f29d9f9871f513b0bc913640d39c0ff37cd8fc`、默认搜索命中 1、`trust=trusted`、`verified_by=ai`、`freshness=fresh`。独立 CLI `note read` 核对正文为 `handwritten-walnut-6042 来自真实 DSH 会话的写入`、`trust=trusted`、`verified_by=ai`。 |

限制：真实模型会话覆盖读路径、自主先检索和 create/verify/trust/search/read 写流程；`note_move`、`note_delete`、`note_lease` 的真实模型调用未单独执行（由 stdio 子进程自动化测试覆盖）。未测试 DSH Web/Desktop 交互界面配置持久化，也未测试 HTTP（M4）。MCP 客户端 SDK 的版本协商由 Harness 处理；本次未抓包记录协商出的协议版本。
