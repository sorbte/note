# M0 决策记录：冻结口径与实施决定

> 状态：M0（2026-12-17）。本文记录 [ARCHITECTURE.md](ARCHITECTURE.md) 已确认口径的冻结索引，以及进入 M1/M2 前需要明确的实施选择。**不新增、不删除、不放宽任何已确认语义**；若与架构原文冲突，以架构为准并修正本文。
>
> 验证边界：本文记录决定与口径，不单独构成验证通过声明。实际执行记录、三平台验证缺口与未完成项统一见 [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md)；没有 GitHub Actions 三平台运行记录或真实 AI 客户端会话记录时，不作相应声明。

## 1. 冻结口径（只做索引，不改变语义）

完整定义见 [ARCHITECTURE.md](ARCHITECTURE.md) 对应章节；以下为后续实现不得偏离的关键约束：

1. **真源与缓存**：Markdown（YAML frontmatter + 正文）与普通附件是唯一真源；Tantivy 索引、manifest、链接/反向链接/图谱均为可删除、可重建的派生缓存，不引入 SQLite 或第二套权威元数据。笔记身份是稳定 ULID `id`，路径只是物理位置；`revision = BLAKE3(完整文件字节)` 是乐观并发令牌。（§4、§6.1–§6.3）
2. **单写者与提交顺序**：只承诺单机多进程。每次写先取 vault 级锁（进程内 Mutex + OS 咨询锁）；先原子提交 Markdown，再尝试提交索引与 manifest。索引失败不回滚 Markdown，返回成功并带 `index_deferred` 警告，由后续对账修复；读笔记永远以磁盘 Markdown 为准。外部编辑器不遵守锁与 revision，竞争窗口只能缩小，不能承诺完全阻止。（§6.3–§6.8）
3. **时效与核实**：`today` 取 vault 固定 IANA 时区下的当天日期；派生状态（`inactive`/`expired`/`unverified`/`review_due`/`fresh`）读取时计算、不写回文件，不需要定时任务。新笔记默认未核实；`verified_by` 按入口记录：MCP 为 `ai`，GUI/CLI 人工入口为 `human`。`review_policy` 在写入时换算为绝对 `review_after`；`review_policy=none` 或显式 `review_after=null` 清除复核日期；`review_policy` 与 `review_after` 互斥。已过期笔记核实时必须同时给出新的未来 `expires_at` 或显式 `null`。边界：`today >= review_after` 为待复核，`today > expires_at` 才过期。（§5.1–§5.3）
4. **信任评审**：与时效独立。新笔记、未纳管文件默认 `untrusted`；有效 `trusted` 要求 `trust_reviewed_by`、`trust_reviewed_at`、`trust_review_basis`（非空）、`trust_body_digest` 齐全且与当前正文摘要一致。正文变化立即使信任失效：经 `note` 写入时回到 `untrusted` 并清除评审字段；外部编辑由读取/搜索/索引时的摘要校验识别，不后台改写源文件。仅修改标题、标签、状态等元数据不影响信任。默认搜索只返回有效 `trusted`；`include_untrusted=true` 仅用于评审且必须带醒目警告。信任是质量与来源评审流程，不是防提示注入的硬边界。（§5.6）
5. **默认搜索与警告**：默认只返回 `active`、未过期、有效 `trusted` 的笔记；`include_expired`、`include_inactive`、`include_untrusted` 分别放宽对应过滤。`omitted_expired`、`omitted_inactive`、`omitted_untrusted` 按 §6.6 的独立放宽匹配集计数，不受 `limit` 影响。`note_read` 仍可读过期、未信任、非活跃、未核实、待复核笔记，但必须带对应警告：过期给强烈/严重警告并要求先核实，未信任给明显警告，被替代给新笔记指针。中文分词用 `tantivy-jieba`，代码/错误码走独立 `code` 字段；查询由结构化输入构造，不直接执行原始 QueryParser 语法。（§5.2、§5.6、§6.2、§6.6）
6. **MCP 契约与启用**：stdio 与 Streamable HTTP 都默认关闭，必须由用户手动开启（或通过等价配置命令）。stdio 开启后由本地 AI 客户端按需启动 `note mcp`，不要求桌面应用运行；stdout 只承载 MCP JSON-RPC，日志一律写 stderr。HTTP 由桌面应用托管、默认只读、必须令牌鉴权、非 loopback 需显式 TLS/反向代理配置，属于 M4。工具名、输入输出、错误码、`structuredContent` + 文本双输出、`instructions` 与 AI 行为规则全部沿用 §7.2–§7.4；行为规则（如删除前须用户明确同意）不是服务端强制门禁。（§7.1–§7.5）
7. **并发与任务租约**：乐观并发为主；任务级租约为可选补充，只约束同一 vault 上的 MCP 写者，带 TTL 与 fencing token，记录在 `<vault>/.note/leases/`（不在可删缓存中，靠 TTL 惰性回收），不长期占用 OS 锁。有效租约属于他人时返回 `LEASE_HELD`；过期、释放或人工接管后旧 token 返回 `LEASE_LOST`，即使 revision 相同。人工编辑/接管不受租约限制，并立即使旧 AI token 失效。租约不替代 `expected_revision`；外部编辑器不受约束。（§7.5、§6.4）
8. **删除、归档与移动**：`note_delete` 直接删除文件并更新索引，无 `.note/trash/`、回收站、软删除或恢复；同一 `idempotency_key` 重试安全，仅可保留不含正文的最小删除记录；系统不验证“用户同意”，无审批令牌或系统审批门禁。`status: archived` 仍是库内状态，可经 `include_inactive` 查看，与删除分开。`note_move` 保留 `id` 与 revision（完整文件字节不变），目标已存在返回 `TARGET_EXISTS`；移动在锁内完成，入站链接（标准相对链接、wikilink、块引用、嵌入）的更新跨多篇、非事务，失败或部分成功必须如实返回，不回滚移动，由 `doctor` 检查；不移动附件或目录。（§4.4、§6.4、§7.2、§7.3）
9. **阶段与对外宣称**：M1–M4 只验收功能正确、基本稳定、无内存/资源泄漏；性能基准、压力测试、检索质量评测与整体优化在 M5，不提前接入。Windows、Linux、macOS 均为目标平台，但只有在 GitHub Actions 三个平台 runner 的真实文件系统集成测试通过后，才可在发布说明宣称三平台兼容；仅交叉编译或仅 Windows 验证不作此声明。其余 §12.2 已确认口径（本地优先、纯 Rust 原生 GUI、不做内置版本历史/撤销、不自动初始化或提交 Git 等）保持不变。

## 2. 实施决定

### 2.1 依赖与版本锁定思路

- 依赖在根 `Cargo.toml` 的 `[workspace.dependencies]` 集中声明，成员 crate 用 `workspace = true` 引用；`Cargo.lock` 必须提交，不得被 `.gitignore` 排除。清单写明测试过的版本号（不使用 `*`），实际解析版本由提交的 `Cargo.lock` 固定；升级须单独变更并审阅 `Cargo.lock` diff，不做顺手大版本升级。
- `tantivy` 使用 0.27.0，`tantivy-jieba` 使用 0.21.0，两者成对锁定并成对升级；升级须运行索引缓存重建、中文/代码检索与格式兼容回归。若持久化格式或 analyzer 行为变化，递增 `index-format-version` 并在新 generation 重建，不原地迁移。
- 其余依赖同样以根清单声明的已测试版本为准，由 `Cargo.lock` 固定实际解析版本；M0–M2 不引入 `rmcp`（见 2.2），也不引入桌面 GUI 依赖。

| 依赖 | 用途与边界 | 锁定 / 升级约束 |
|---|---|---|
| `tantivy` | 全文检索缓存；不是真源，不决定笔记是否存在 | 0.27.0，与 `tantivy-jieba` 成对锁定；索引格式或 analyzer 变更递增 `index-format-version` 后重建；升级跑 A04/A06/A08 相关回归 |
| `tantivy-jieba` | 中文分词；索引与查询使用同一 analyzer；`code` 字段改用独立代码友好 analyzer | 0.21.0，与 `tantivy` 0.27.0 成对锁定（`tantivy-tokenizer-api` 0.7 对齐）；不单独升级 |
| `fs4` | 仅经平台适配层提供跨进程咨询锁，用于 `<vault>/.note/locks/vault.lock`；进程内 Mutex 另行保证同进程线程互斥 | 清单声明并由 `Cargo.lock` 固定已测试版本；升级需在三个平台真实文件系统上重跑锁竞争与超时测试 |
| `serde_yaml_ng` | 仅用于 frontmatter 的解析与编辑，保留未知字段；正文绝不经过 YAML 重序列化 | 清单声明并由 `Cargo.lock` 固定已测试版本；日期字段按文本处理，不依赖 YAML 隐式类型转换；升级跑未知字段/畸形 frontmatter 回归。§9.3 的 `saphyr` 候选不选用 |
| `clap` | `note` CLI 的子命令与参数解析（含 `note mcp`、`doctor` 等） | 清单声明并由 `Cargo.lock` 固定已测试版本；不进入 `note-core` 业务接口 |
| `blake3` | `revision` = 对完整文件字节求 BLAKE3；`trust_body_digest` 记录 `blake3:...`；信任绑定与并发令牌使用同一实现 | 清单声明并由 `Cargo.lock` 固定已测试版本；不得在无版本迁移的情况下变更摘要算法或编码；升级跑摘要兼容与信任失效回归 |
| `ulid` | 创建笔记时生成稳定 `id`；创建后不可改，移动不重分配 | 清单声明并由 `Cargo.lock` 固定已测试版本；升级跑 ID 格式/唯一性与对账重复 ID 回归 |
| `chrono` | UTC 时刻与日期实现：`DateTime<Utc>`、`NaiveDate`、RFC 3339 时间戳/日期算术，覆盖 `created_at`/`updated_at`/`verified_at`/`trust_reviewed_at` 与租约到期时间 | 清单声明并由 `Cargo.lock` 固定已测试版本；不单独承担 IANA 时区换算 |
| `jiff` | 固定 IANA 时区实现：按 vault 配置的时区求本地 `today`（配合注入的 `Clock` 当前 UTC 时刻），并校验配置时区 | 清单声明并由 `Cargo.lock` 固定已测试版本；所有“今天”的判定只经 `Clock` + 时区换算函数，不在别处另写一套 |
| `thiserror` | 核心与 MCP 层的类型化错误定义；映射到 §7.3 稳定错误码 | 清单声明并由 `Cargo.lock` 固定已测试版本；升级跑错误码与不泄露内部堆栈的测试 |

说明：`chrono` 与 `jiff` 是互补分工而非两套业务时间判定——`chrono` 管 UTC 时刻/日期，`jiff` 只负责 IANA 时区与本地日期换算，业务统一经 `Clock`（`SystemClock`；测试使用 `FixedClock` 或测试辅助 `MutableClock` 受控推进时间）取时间。依赖选择只影响实现，不改变任何已确认语义；若后续需要替换，先写明影响与迁移方案，再同步文档与测试。

### 2.2 MCP stdio：由 `note-mcp` 直接实现行分隔 JSON-RPC 2.0

- **决定**：M0–M2 不引入 `rmcp` 或其他 MCP SDK 作为依赖。`note-mcp` 直接实现基于 stdio 的 MCP 服务端：UTF-8、一行一条 JSON-RPC 2.0 消息（换行分隔，消息内部不换行），覆盖 MCP 生命周期所需的 `initialize`、`notifications/initialized`、`tools/list`、`tools/call` 及必要通知/错误处理；只声明已实现的 `tools` 能力，不声明 resources/prompts 等未实现能力。HTTP（Streamable HTTP）在 M4 再单独评估实现方式。
- **职责边界**：`note-cli` 只负责 `note mcp` 子命令与进程入口/退出行为；`note-mcp` 负责 stdio 帧读写、版本协商、JSON-RPC 协议错误、工具分发、`instructions` 与结果编码；所有业务规则仍只存在于 `note-core`，`note-core` 不感知 MCP。stdio 模式下 stdout 只能写 JSON-RPC 消息，日志/诊断只能走 stderr，不得输出 banner 或彩色日志。
- **协议版本**：支持白名单为 `2024-11-05`、`2025-03-26`、`2025-06-18`、`2025-11-25`，在 `initialize` 中按 MCP 版本协商规则处理，并为这四个版本建立协议测试。暂不宣称支持 `2026-07-28`，不将其列入白名单；不得把未验证版本列入支持声明或回显为已支持。实际支持结论以实现后的协议测试为准。
- **错误模型**：协议层错误使用 JSON-RPC 2.0 错误对象；工具域失败使用 §7.3 的稳定错误码（如 `REVISION_CONFLICT`、`LEASE_HELD`、`LEASE_LOST`、`PATH_OUTSIDE_VAULT`、`TARGET_EXISTS`、`READ_ONLY`），不把内部堆栈或内部路径泄露给模型。
- **与候选依赖的关系**：这是**候选依赖层面的实现选择**，不是 MCP 契约变更。§7.2–§7.4 的工具清单、输入输出、语义、错误码、默认关闭与手动开启、`instructions` 和行为规则均不变。ARCHITECTURE §9.3 的 `rmcp` 与 README 技术栈中的“Rust MCP SDK”是候选/概述表述，在 M0–M2 不由实现采用；M4 评估 HTTP 时可重新评估 `rmcp`，届时另行记录决定。

### 2.3 路径、锁与原子替换：统一平台适配层

所有平台差异集中在 `note-core` 的 `platform` 适配层（M1 建立，后续 GUI/HTTP 复用）；业务、搜索、MCP 与 CLI 层不直接按操作系统分支处理文件系统语义。

- **路径**：锁定前先把 vault 根规范化为真实路径；对外/对索引使用 vault 相对 POSIX 路径。写入前统一校验并限制在 vault 根内：已实现拒绝绝对路径、`..` 越界、隐藏路径、非法便携文件名字符、Windows 保留设备名，以及笔记路径上的符号链接组件（Windows 同时检查 reparse point，包括目录联接/junction）；默认 `note_create` 路径与显式路径走同一套新建路径校验。路径越界返回 `PATH_OUTSIDE_VAULT`，目标已存在返回 `TARGET_EXISTS`。大小写不敏感和 Unicode 规范化（NFC/NFD 等）造成的路径等价/冲突仍需在三平台真实文件系统上验证并补强，未在三平台通过前不宣称完全覆盖。
- **锁与运行时状态**：跨进程锁固定在 `<vault>/.note/locks/vault.lock`，与缓存目录和 `--cache-dir` 无关；锁路径由平台适配层用 `fs4` 实现，配合每 vault 进程内 Mutex。持锁时间限于一次提交/对账临界区，带超时，超时返回 `BUSY`；所有错误路径都释放锁。`.note/leases/`（含临时失效标记 `.revoked`）、`.note/locks/` 与 `.note/idempotency/` 是运行时状态，被 `.gitignore` 排除，不备份、不参与同步；`.note/config.toml` 与模板仍属 vault。人工写入使租约失效时，如果租约记录暂时无法替换，则写独立 `.revoked` 标记让旧 token 仍失败关闭（fail-closed），响应带警告。
- **原子替换与落盘**：M1 提供统一原语——在目标同目录创建临时文件、写入并 `sync_all`/fsync，以平台原子替换覆盖目标（Unix `rename`；Windows 使用带 `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH` 的 `MoveFileExW`，不依赖 `std::fs::rename` 的替换语义），然后尽量同步父目录；替换失败时清理临时文件且不破坏既有文件。Unix 的父目录 fsync 是 best-effort（失败不反悔已提交替换）；Windows 依赖 `MOVEFILE_WRITE_THROUGH`，不单独刷目录。该原语同时用于 Markdown、manifest、`CURRENT` 指针、租约记录等所有需要原子替换的写入。
- **故障注入与掉电模拟（当前阶段 M1/M2 验证，不推迟到 M5）**：调试/测试构建（`debug_assertions`）支持 `NOTE_TEST_FAULT` 注入：在临时文件刚创建/半写/fsync 后/替换前/替换后、移动前/后、删除 pending 后/unlink 后、索引 commit 后/manifest 前、generation 切换前/后强制 `abort` 子进程；以及让 `.note/leases` 下原子替换注入 I/O 失败。release 构建不含这些钩子。配套恢复实现：新进程第一次持锁操作递归清理 `.note-tmp-*.tmp`（不跟随链接，跳过隐藏目录但含 `.note`）；成功对账后清理不被 `CURRENT` 引用的 `gen-*`；pending/unlink 崩溃由幂等删除与租约重校验恢复。测试还以“恢复旧 Markdown 字节模拟 rename 丢失而缓存已持久化”的方式验证源文件权威收敛。边界：这是应用层崩溃/掉电顺序模拟，不是硬件断电测试，也不把 Unix 目录 fsync 提升为硬保证；Windows 文件占用/替换与 Linux/macOS 行为以真实 CI 结果为准。
- **目录与后续能力**：配置/缓存目录由平台适配层解析，默认缓存位于 vault 外；文件监听、托盘/通知/自启等在 M3/M4 也经平台边界隔离，不进入核心业务。

### 2.4 测试使用固定 `Clock`

- `note-core` 提供可注入的 `Clock` 抽象（`now_utc`）：生产实现 `SystemClock` 读取系统时间；测试使用 `FixedClock` 固定在指定 UTC 时刻，集成测试的公共辅助 `MutableClock` 在需要推进时间时受控改变当前时刻；不依赖真实挂钟、宿主时区环境或 `sleep` 等待日期变化。
- 所有业务时间均来自注入的 `Clock`：`created_at`/`updated_at`、`verified_at`（日期）、`trust_reviewed_at`、`review_after` 计算、时效状态判定、租约获取/续期/过期；vault 时区下的 `today` 由该 UTC 时刻经 `jiff` 的固定 IANA 时区转换得到。业务代码不直接调用 `SystemTime::now` 或本地时区函数。
- 测试必须覆盖 §5.2 边界（`review_after` 当天起待复核，`expires_at` 当天仍有效、次日过期）、跨日/跨时区切换，以及租约 TTL 到期、过期后旧 token `LEASE_LOST`；这些测试无需后台任务参与。

### 2.5 M3/M4 实施选择（2026-12-18 补充）

- **GUI 与运行时拆分**：`note-desktop` 用 `eframe`/`egui 0.38.1`（glow 后端，无 WebView）实现纯 Rust 原生 UI；`tray-icon 0.28.0` + `muda 0.22.3` 自绘托盘/菜单；`notify 9.0.0` 文件监听；`notify-rust 4.19.0` 系统通知（best-effort）；`auto-launch 0.6.1` 自启适配；`webbrowser 1.2.8` 仅用于用户点击 `http/https` 外链。为避免 UI 与后台逻辑耦合、便于无窗口测试，新增内部 crate `note-runtime` 承载本机设置、HTTP 托管、监听、巡检、通知、自启与 HTML 导出；`note-desktop` 只含 UI/会话状态/托盘/入口。该拆分不改变架构 §8 的产品边界。因 eframe 的 MSRV，workspace `rust-version` 提升为 1.95（本地验证 1.100.1）。
- **HTTP 传输**：继续不引入 `rmcp`；在 `note-mcp::http` 用 `axum 0.8.9` + `axum-server 0.9.2`（`tls-rustls-ring`）+ `tokio 1.54.2` 实现**无状态 Streamable HTTP 子集**：`POST /mcp` 请求返回 JSON、通知/响应 202，不签发会话 ID、不提供 GET SSE/DELETE 会话（405+Allow: POST）。必须 Bearer token（常量时间比较、Debug 脱敏、错误不泄露）；默认由调用方传只读模式，写权限需桌面显式开启；默认回环绑定、支持 PEM TLS，非 loopback 无 TLS 且未显式声明可信代理则拒绝启动且不监听；请求体上限 2 MiB。这满足单用户桌面托管的主要交互；2026-12-18 已用真实 DSH `streamable-http` 客户端实测默认只读检索读取与显式写开启后的 create/verify/trust/search/read（状态文档 §6.3）；SSE 推送/会话恢复/多用户/CORS 登录不在 M4 范围，已在状态文档列为边界。
- **桌面本机设置与令牌**：存于操作系统用户配置目录的 `desktop-settings.toml` 与 `patrol-state.json`（`--config-dir` 隔离），不写入 vault `.note/config.toml`；原子写且保留未知字段。Bearer 令牌以本机配置文件明文保存（Unix 0600，Windows 依赖用户目录 ACL），不是系统密钥链；不要提交/同步该目录。stdio 开关仍保存在 vault `.note/config.toml`（桌面设置页通过 core `set_stdio_config` 写入）。
- **巡检与通知**：`note-runtime` 复用 `doctor::run_doctor` 与派生时效/信任结果，只读、不写 Markdown、不调用 AI；按本机时区墙钟支持每日/间隔调度，错过多轮最多补跑一次；finding 按稳定 key 去重，恢复后移除以便未来重现再通知；系统通知仅在出现新 finding 时发一条摘要，`include_titles_in_notifications` 才带最多 5 个标题；暂停只抑制系统通知；失败记录且不阻断应用内通知。手动“立即运行巡检”为非阻塞请求（`request_patrol_now` 唤醒调度线程、事件回传，`run_patrol_now` 保留同步 API）；自启注册完整命令 `"<exe>" --hidden --vault "<abs>" --cache-dir "<abs cache root>" --config-dir "<abs>"`（无 token）；`--hidden` 对托盘可用窗口显式发一次性 `ViewportCommand::Visible(false)`。自动化测试不弹真实通知/不写注册表；Windows 实机已另测真实 Toast、注册表自启注册/取消、模拟登录隐藏启动与原生托盘菜单（状态文档 §3.1；Toast 归属显示 Windows PowerShell；真实注销/重新登录与 Linux/macOS 原生平台未人工验收）。
- **WYSIWYG 边界**：M3 的默认编辑器是**块级** WYSIWYG：维护顶层块原始片段，未编辑块逐字节保留，仅编辑块重序列化；点击块进入编辑态时行内 Markdown 源文本可见，非编辑态按样式自绘；原始 HTML/未知缩进块仅按源文本显示/编辑，不执行；图片/附件仅占位，不加载；嵌入支持笔记/块/标题。架构 §8.2 要求的只读嵌入、链接/块/环诊断与源码模式已实现；逐字符原位富文本编辑、媒体嵌入、PDF 导出为后续增强（HTML 导出已实现），在状态文档明确列为已知边界。
- **测试分层**：新 crate 均有无窗口自动化测试；`note-desktop` 另有 `egui::Context::run_ui` 无窗口渲染全部视图/模式的 headless 测试，以及真实临时 vault/`note-runtime` 的集成测试。无窗口/逻辑测试不冒充实机窗口、原生托盘、系统通知或登录自启验收；2026-12-18 已在 Windows 用独立临时 vault 实际完成这些实机交互（状态文档 §3.1）并修复 4 个缺陷（§5.5）。Linux/macOS 原生桌面、真实注销/重新登录、真实墙钟定时点与系统通知点击跳转仍在状态文档 §7 列为未验收/未实现。

## 3. 验证现状与声明边界

- 决策与 CI 已落地；M0–M4 实现后的本地验证（2026-12-18，Windows，`cargo fmt`、`clippy -D warnings`、`cargo test --workspace --all-targets`，**254 项通过**，含原 7 项 `NOTE_TEST_FAULT` 模拟掉电/故障注入、11 项 HTTP 传输、85 项 runtime、102 项 desktop）见 [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) §3；另完成 Windows 实机桌面/托盘/Toast/自启/HTTP DSH 验收（§3.1）。
- GitHub Actions 三平台 CI **已真实运行**：M0–M2 的历史成功运行 `50104476882`（提交 `f38efaa`；Windows 55 / Ubuntu 53 / macOS 53 passed）与 `50109498661`（`4e5ad6b`；56/54/54 passed）均三平台 success（fmt、clippy、test）。M3/M4 初始提交 `f15511a` 的 run `50175931589` 三平台全部 success（Windows 237 / Ubuntu 236 / macOS 236 passed）；实机修复后提交 `5ae6b61`（含 `d62df1e` 修复代码与文档）的 run `50192220250` 三平台全部 success（Windows 253 / Ubuntu 251 / macOS 251 passed；fmt、clippy、全部测试；此前 `50189990534` 因更新 push 取消排队中的 macOS，不单独作为三平台证据）；后续文档提交 `bfc88ce` 的 run `50192948605` 中 Windows/Ubuntu 成功、macOS 暴露 watcher 防抖测试假定 FSEvents 批次数量的时序不稳定，已改为确定性 worker 突发合并回归 + 真实监听仅断言收到事件（总数 254）；最终提交 `abbe0ec` 的 run `50194697534` 三平台全部 success（Windows 254 / Ubuntu 252 / macOS 252 passed，fmt、clippy、全部测试；见状态文档 §6.1）；首次运行 `50174176943` 因 Ubuntu Clippy 的 `cfg(unix)` lint 失败后修复重跑，详见状态文档 §6.1。Windows 真实桌面交互/托盘/系统 Toast/自启注册与模拟登录隐藏启动已在 §3.1 实机验证；Linux/macOS 原生桌面、真实注销登录、真实墙钟定时与系统通知点击跳转仍未人工验收，不由编译/无头测试外推。
- MCP 四个协议版本已由协议测试与真实 stdio 子进程测试覆盖；`Cargo.lock` 不含 `rmcp`。**DeepSeek Harness 真实模型会话**已通过 `@deepseek-ai/dsh-mcp-client` 连接 note stdio MCP 并验证：检索/读取、未点名工具时自主先 `note_search`、真实模型完成 create→verify→trust→search→read（会话证据见状态文档 §6.2）。真实模型未单独调用 `note_move`/`note_delete`/`note_lease`（由 stdio 自动化覆盖）。HTTP 入口已在 Windows 实机经真实 DSH `streamable-http` 客户端验证只读检索读取与写入评审检索读取（状态文档 §6.3）。M3/M4 已实现；M5 的合成基准与首轮核心/桌面优化已于 2026-12-19 本地完成（无真实库样本标定、未发布生产版本；三平台 CI 见状态文档 §6.1，详见 [M5_PERFORMANCE.md](M5_PERFORMANCE.md)），不宣称 M5 最终验收；边界/故障恢复测试（含模拟掉电）已在既有阶段完成，不推迟到 M5。
