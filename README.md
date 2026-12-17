# note — 个人 AI 知识库

> **当前状态（2026-12-18）：M0–M4 已实现。** 纯 Rust 原生桌面应用 `note-desktop`（eframe/egui 0.38.1）、后台运行时 `note-runtime` 与 HTTP MCP 传输均已落地。本地 Windows 自动化测试 **237 项**通过（原 M0–M2 的 56 项 + HTTP 11 项 + note-runtime 71 项 + note-desktop 99 项），包括无窗口驱动真实 egui UI 的 headless 测试。M5（仅性能与检索调优）**未开始**。最终代码提交的 GitHub Actions 三平台 CI 全部通过（Windows 237 / Ubuntu 236 / macOS 236 passed）。真实界面/托盘/自启/系统通知的验证边界见 [实施与验证状态](docs/IMPLEMENTATION_STATUS.md) §3、§5–§7。

`note` 是一个面向个人使用的本地知识库项目：把可复用的知识保存在普通 Markdown 文件中，让 AI 通过 MCP 在需要时检索、读取和写入；同时提供纯 Rust 原生桌面应用，用于人阅读、编辑、浏览反向链接与完整图谱，并管理知识的时效、信任和后台提醒。

## 核心理念

- **Markdown 是唯一真源**：笔记就是普通的 Markdown 文件（YAML frontmatter + 正文）加普通附件。离开 `note` 也能用其他编辑器、Git 或 Markdown 工具打开。
- **检索是缓存**：Tantivy 索引、manifest、链接关系、反向链接和图谱都是可丢弃、可重建的派生数据；删除索引不会丢知识。
- **AI 通过 MCP 取用知识**：AI 客户端可以通过 stdio 或桌面托管的 Streamable HTTP 调用工具；写入受 revision 校验、锁、原子写入、幂等与任务级租约约束。
- **人机共用同一份知识**：CLI、stdio/HTTP MCP 与桌面应用调用同一套 `note-core`，不存在两套“保存”或“过期”逻辑。
- **单机多进程**：只协调同一台机器上的 MCP、CLI 与桌面应用进程；不做跨机锁、自动合并或 CRDT。
- **纯 Rust 原生 GUI**：窗口、编辑器、图谱、反向链接、设置页与通知中心均由 Rust/egui 自绘，不使用 WebView、HTML/CSS/JS、Node 或本地 Web UI 服务。

## 已实现范围（M0–M4）

- **M0**：口径冻结、三平台 CI 工作流（fmt / clippy / test）、验收用例映射与客户端配置文档。
- **M1 `note-core` + `note` CLI**：Markdown/frontmatter 解析与未知字段保留；BLAKE3 revision；进程内锁 + 文件锁与 `BUSY` 超时；Windows/Unix 原子替换（Windows `MoveFileExW` 写穿）与直接删除；时效状态与信任评审（正文摘要绑定、失效与重审）；四类链接/块 ID 解析、反向链接与图谱派生缓存；Tantivy + `tantivy-jieba` 中英文/代码检索、增量对账、缓存删除/损坏重建、`omitted_*` 计数；任务级租约（TTL、fencing、人工接管/保存失效，记录被占用时用 fail-closed `.revoked` 标记）；`note_move` 入站链接尽力改写；直接删除两阶段幂等（pending 恢复也重验租约与 revision）；`note adopt` 人工纳管；`doctor`、`reindex`、`index status`、`graph`、`backlinks`；模拟掉电/进程中止的故障注入恢复与孤儿清理。
- **M2 stdio MCP**：`note-mcp` 以行分隔 JSON-RPC 2.0 提供服务；9 个工具（`note_search`、`note_read`、`note_create`、`note_update`、`note_verify`、`note_trust`、`note_move`、`note_delete`、`note_lease`）；结构化 + 文本双输出、稳定错误码、`instructions`、默认关闭并需手动开启、`read-only`/`create-only`/`read-write` 模式；stdout 仅承载协议消息。支持 MCP 协议版本 `2024-11-05`、`2025-03-26`、`2025-06-18`、`2025-11-25`。DeepSeek Harness 真实模型会话已验证检索、自主先搜与 create→verify→trust→search→read（见状态文档 §6.2）。
- **M3 原生桌面应用 `note-desktop`**：eframe/egui 0.38.1 纯 Rust 原生窗口与自绘控件。三栏界面：笔记列表/搜索/标签·kind·状态·时效·信任筛选/排序、评审与待处理视图（待复核、过期、未核实、未信任、断链/歧义/块/嵌入环、索引异常）、**块级 WYSIWYG + 源码模式**（标题/段落/列表/任务/代码/引用/表格/分隔线/链接/wikilink/块 ID/块引用与嵌入；未识别语法与原始 HTML 按原文保留，仅编辑过的块重序列化）、反向链接面板、完整/邻域链接图谱（圆形/网格布局、孤立/断链/标签过滤，偏好存本机 UI 设置）、块引用只读嵌入与环/缺失诊断、元数据/时效编辑与人工核实、信任评审（AI 与人工来源明确区分）、保存冲突/外部修改检测（不静默覆盖，支持重新加载/查看差异/保留我的副本/取消）、AI 租约提示与接管、移动回链报告、直接删除二次确认并明确不可恢复、归档、HTML 导出按钮、通知中心与设置页。
- **M4 桌面后台能力**：
  - **HTTP MCP（桌面托管）**：`note-mcp::http` 实现 Streamable HTTP 单端点 `POST /mcp`（stateless；GET/DELETE 返回 405），复用同一套工具与 `note-core`；Bearer token 必需且常量时间比较、错误与日志不泄露；默认绑定 `127.0.0.1`、默认只读，写权限需在设置中显式开启；支持 rustls PEM TLS，非 loopback 绑定必须配置 TLS 或显式声明位于可信 TLS 反向代理后；令牌可生成/查看/复制/轮换，HTTP 启停/重启失败回滚到旧设置与服务。
  - **后台运行时 `note-runtime`**：本机设置与巡检状态存放在用户配置目录（**不写入 vault 的 `.note/config.toml`**）；`notify` 文件监听与防抖（忽略 `.note`/缓存）；后台巡检按本机时区墙钟调度（每日固定时间或间隔）、错过调度最多补跑一次、按稳定 finding key 去重、恢复后可重新通知、可暂停系统通知、可按范围开关；系统通知默认仅摘要/数量，可选包含标题；应用内通知中心持久化；开机自启适配（`--hidden`）与托盘驻留判断；HTML 导出为自包含安全文档（转义原始 HTML、CSP 禁止脚本、不加载远程资源，显示时效/信任/核实者）。
  - **桌面集成**：系统托盘（`tray-icon` + `muda`，自绘 RGBA 图标）提供打开窗口、HTTP/巡检状态、暂停/续通知、退出；后台能力开启时关窗隐藏驻留，全部关闭时关窗退出；显式退出停止 HTTP、巡检线程与监听；`--hidden` 支持自启隐藏启动到托盘；设置页管理 stdio/HTTP、令牌、地址端口、TLS 路径、写权限、自启、巡检、通知与应用内偏好。

## 快速开始

要求 Rust stable（`Cargo.toml` 的 `rust-version = 1.95`；本轮本地使用 `rustc`/`cargo 1.100.1`）。在仓库根目录构建：

```powershell
cargo build --release
```

基本流程（`<VAULT_PATH>` 为占位符）：

```powershell
note --vault "<VAULT_PATH>" init --timezone Asia/Shanghai
note --vault "<VAULT_PATH>" create "示例标题" --body "## 正文`n`n内容占位" --verified --verification-basis "核实依据占位"
note --vault "<VAULT_PATH>" trust "<NOTE_ID>" --expected-revision "<REVISION>" --trusted true --basis "评审依据占位"
note --vault "<VAULT_PATH>" search "关键词"
note --vault "<VAULT_PATH>" search "关键词" --include-untrusted
note --vault "<VAULT_PATH>" read --id "<NOTE_ID>"
note --vault "<VAULT_PATH>" doctor --check
```

命令结果默认输出 JSON；错误信息与诊断写 stderr，并使用稳定错误码与退出状态。完整命令可用 `note --help` / `note <command> --help` 查看。`--vault` 可通过 `NOTE_VAULT` 设置，默认使用当前目录；`--cache-dir` 覆盖缓存根目录（实际索引位于其下的 `<vault-key>/v1/`）。

对尚无有效 frontmatter 的普通 Markdown，可人工显式纳管（保留原文件全部文本作为正文，不改写编码；AI MCP 工具不提供纳管）：`note adopt "notes/未纳管.md" --title "纳管标题"`（CLI 或桌面应用中的纳管入口；桌面端的未纳管文件需要先纳管才能进行评审/移动/删除等操作）。

启动桌面应用（默认使用当前 vault；可加 `--hidden` 隐藏启动到托盘）：

```powershell
cargo run -p note-desktop -- --vault "<VAULT_PATH>"
# 或构建后的 release 二进制
target\release\note-desktop.exe --vault "<VAULT_PATH>"
```

`note-desktop` 也支持 `--cache-dir "<CACHE_ROOT>"`、`--config-dir "<CONFIG_DIR>"`（隔离本机桌面设置/巡检状态，便于测试）与 `--help`。首次启动所有后台能力默认关闭：关闭窗口即退出；在设置页显式开启 HTTP/巡检/自启/托盘驻留后，关闭窗口才隐藏到托盘继续运行，顶栏或托盘“退出”才会停止全部后台服务并结束进程。发送到本机的 HTTP 令牌保存在用户配置目录的本机设置中，不随 vault 同步；请按个人设备的安全习惯保护该目录。

启用本地 stdio MCP（默认关闭）：

```powershell
note --vault "<VAULT_PATH>" config set-stdio --enabled true --mode read-write
```

然后在 AI 客户端中配置 `note mcp --vault "<VAULT_PATH>"`，不需要桌面应用运行。`--mode` 省略时保留当前模式（首次为 `read-write`）；关闭时用 `note --vault "<VAULT_PATH>" config set-stdio --enabled false`，不会重置已配置的只读/仅创建模式。桌面设置页也提供相同开关与模式。客户端配置示例、协议版本、HTTP 访问方式与规则模板见 [MCP_CLIENT_SETUP.md](docs/MCP_CLIENT_SETUP.md)。DeepSeek Harness 的真实 headless 会话已经实测通过检索/读取、未点名工具时自主先 `note_search`，以及完整写入评审链路。

## 主要特性

### 数据、检索与一致性

- Markdown + YAML frontmatter + assets 作为唯一真源；SQLite、图数据库或第二份权威知识数据不参与存储。
- Tantivy 全文检索；中文分词固定使用 `tantivy-jieba` 0.21.0（配合 Tantivy 0.27.0），支持中英文混合与代码/错误码检索；MVP 不做向量检索。
- 写入采用乐观并发（`expected_revision`，整文件 BLAKE3 摘要）和短期 vault 锁；先原子提交 Markdown，再更新索引；索引落后时由对账修复。
- 文件监听只用于桌面端刷新提示，不作为正确性前提；搜索/读取前按需对账。

### AI 接入（MCP）

- 工具集合：`note_search`、`note_read`、`note_create`、`note_update`、`note_verify`、`note_trust`、`note_move`、`note_delete`，以及可选的任务级租约 `note_lease`。
- **stdio 与 HTTP 两个入口默认都关闭**，需用户手动开启，可同时开启：
  - stdio 面向本地，由 AI 客户端按需拉起 `note mcp`，不要求桌面应用运行；
  - HTTP 面向远程/局域网，由桌面应用托管，需要桌面应用运行；默认只读，写权限另行显式开启，必须 Bearer token，非 loopback 需配置 TLS 或显式信任的 TLS 反向代理。桌面设置页可生成/查看/复制/轮换令牌，并显示连接状态与错误。
- AI 可自主决定创建、更新、核实、设置状态/替代关系、信任评审、重命名/移动，以及经用户明确同意后的直接删除；安全不变量不由 AI 决定。删除的“用户同意”是 AI 行为规则，`note` 无法验证聊天中的同意，不构成系统门禁。

### 知识时效、信任与人的入口（M3）

- 桌面界面支持编辑 `verified_at`、`verified_by`、`verification_basis`、`review_after`、`expires_at`、`applies_to` 等时效与信任字段；明确区分“标记已核实”（人工 `human`）与信任评审，AI 核实/评审始终显示为 AI。
- 默认搜索只返回有效 `trusted`、未过期、活跃的笔记；桌面列表默认不混入未信任笔记，评审视图显式包含并提示；CLI/MCP 的放宽由既有参数控制。
- 归档通过 `status: archived` 表达；**没有回收站/软删除**，`note_delete` 与桌面删除都是直接删除，桌面删除需要二次确认并明确不可恢复。AI 仅在用户明确同意后调用，这是 AI 行为规则，系统无法验证聊天中的同意。
- 分享：原始 Markdown 可直接分享；桌面应用提供带时效/信任/核实者的阅读视图与单篇 HTML 导出（写入 vault 的 `exports/<净化标题>.html`，固定覆盖同 slug 文件）；PDF 导出未实现。

### 平台与运行方式

- 目标平台：Windows、Linux、macOS。核心三平台文件系统 CI 已真实验证（历史运行记录见状态文档 §6.1）；M3/M4 新增 GUI/托盘/HTTP/后台运行时后，三平台最终结果见状态文档 §6.1，桌面真实交互式窗口/托盘/自启/系统通知的人工验收仍属未验证项（详见状态文档 §5、§7）。
- 当前运行时不依赖外部数据库、Node、Python 或 WebView；GUI、托盘、后台运行时和 HTTP 传输均为 Rust 实现。
- 默认按需运行；后台驻留、开机自启与巡检由用户显式开启；后台能力只存在于桌面应用进程运行期间，显式退出全部停止。

## 当前不做什么 / 已知实现边界

- 不做内容治理、自动去重、语义合并或清理套件。
- 不做内置版本历史/撤销，不自动 Git 提交，不把会话当备份；恢复依赖外部备份或手动 Git。
- 不做多用户协作、云端同步、跨设备同时写入或 CRDT。
- 不做向量检索、知识图谱数据库、自动事实核查或移动端 App。
- 不做回收站、软删除或恢复；删除是直接删除。
- M5 未开始：不做性能基准、压力测试、检索质量调优或整体性能优化。
- **桌面 MVP 边界**：WYSIWYG 为块级编辑（点击块进入编辑态时行内 Markdown 源文本可见；非编辑态按样式渲染；不是逐字符富文本编辑器）；图片/附件只显示占位不加载、不打开；嵌入支持笔记/块/标题，不支持媒体嵌入；同笔记标题链接不自动滚动；仅 HTML 导出，无 PDF；系统通知的真实点击跳转未接入，应用内通知点击可跳转；真实窗口/托盘/自启/系统 Toast 未做人工验收。列表/全文搜索/体检/图谱/反向链接/重建索引由后台刷新线程处理，但手动“立即运行巡检”仍同步调用阻塞的 runtime API，可能短暂阻塞界面；托盘被 OS 静默移除的极端情况无法感知。完整清单见 [IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) §5、§7。
- **HTTP 传输边界**：当前为 stateless Streamable HTTP（不签发 `Mcp-Session-Id`，不提供 GET SSE 服务器主动流）；请求体上限 2 MiB；没有 HTTP 认证页/多租户；只面向单用户本机/受信网络，不替代公网身份网关。详见状态文档 §7。

## 技术栈与依赖

- **语言**：Rust stable，Cargo workspace；`rust-version = 1.95`（`eframe 0.38.1` 的最低编译版本要求）；`Cargo.lock` 固定实际解析版本（本轮验证环境 `rustc`/`cargo 1.100.1`）。
- **全文检索**：`tantivy` 0.27.0；中文分词 `tantivy-jieba` 0.21.0。
- **MCP 传输**：`note-mcp` 直接实现 stdio 行分隔 JSON-RPC 2.0 与 HTTP `axum 0.8.9` + `axum-server 0.9.2`（`tls-rustls-ring`）+ `tokio 1.54.2`；不引入 `rmcp`。`note-cli` 提供 `note` 二进制与 `note mcp` 入口。
- **桌面**：`eframe`/`egui 0.38.1`（glow 渲染，无 WebView）；`tray-icon 0.28.0` + `muda 0.22.3`；`notify 9.0.0`；`notify-rust 4.19.0`；`auto-launch 0.6.1`；`directories 6.0.0`；`webbrowser 1.2.8`（仅用户点击外链时调用系统浏览器）。
- **存储与基础**：`fs4` 咨询锁、`serde_yaml_ng` 仅处理 frontmatter、`blake3`、`ulid`、`chrono`（UTC 日期/时刻）、`jiff`（IANA 时区本地日期）、`clap`、`thiserror`。
- **桌面后台**：`note-runtime`（workspace 内部 crate）聚合本机设置、HTTP 托管、文件监听、巡检、通知、自启、导出；`note-desktop` 只负责原生 UI 与托盘集成，便于无窗口测试。

## 项目文档

项目规则与架构内容统一放在 `docs/`，按任务渐进式阅读，不需要一次加载全部文档。

| 文档 | 说明 |
|---|---|
| [docs/README.md](docs/README.md) | 项目文档总入口与渐进式加载说明 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 架构技术文档（v1.3，M0 已冻结）：产品边界、数据模型、时效/信任、索引一致性、MCP、GUI、安全、测试与阶段 |
| [docs/M0_DECISIONS.md](docs/M0_DECISIONS.md) | M0 口径冻结与实施决定（依赖、stdio MCP、平台适配、测试时钟、边界模拟） |
| [docs/ACCEPTANCE_TESTS.md](docs/ACCEPTANCE_TESTS.md) | §11.2 的 A01–A17 验收映射、M0–M4 清单与实际自动化/未验证项 |
| [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) | M0–M4 实施与验证状态、237 项本地测试分布、三平台 CI、真实 DeepSeek Harness 证据、验收对照与已知限制 |
| [docs/MCP_CLIENT_SETUP.md](docs/MCP_CLIENT_SETUP.md) | stdio 与桌面托管 HTTP MCP 手动开启、客户端配置、规则模板、协议版本、TLS 与错误恢复 |
| [docs/M3_M4_INTERFACES.md](docs/M3_M4_INTERFACES.md) | M3/M4 实施期内部接口契约（note-mcp HTTP、note-runtime、note-desktop）与实现偏差记录 |
| [docs/mcp-client-config.example.json](docs/mcp-client-config.example.json) | MCP 客户端配置占位示例 |
| [AGENTS.md](AGENTS.md) | 面向 AI agent 的通用协作规则，以及指向 `docs/` 的渐进式加载索引 |

## 开发状态与验证

- **本地验证（2026-12-18，Windows；`rustc`/`cargo 1.100.1`）**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 通过；**237 项测试通过**（核心 38、CLI 12（CLI/MCP 5 + 崩溃/故障注入 7）、MCP 17（协议 6 + HTTP 传输 11）、`note-runtime` 71、`note-desktop` 99（单元 78 + 桌面逻辑/集成 6 + 无窗口 egui 渲染 1 + 审查修复回归 14））；诊断详见 [IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) §3。
- **三平台 CI**：M0–M2 历史运行 `50104476882`/`50109498661` 三平台通过；M3/M4 最终代码提交 [`f15511a` 的 run 50175931589](https://github.com/sorbte/note/actions/runs/50175931589) **三平台全部 success**（Windows 237 passed / Ubuntu 236 / macOS 236；差异为 Windows 专属与 Unix 专属测试的净差 +1）。首次 M3/M4 运行 `50174176943` 在 Ubuntu Clippy 暴露 `cfg(unix)` watcher lint，修复后重跑通过；详见状态文档 §6.1。
- **真实 AI 客户端验证**：DeepSeek Harness（`@deepseek-ai/dsh-mcp-client` stdio，真实 `deepseek-flash` 会话）实测通过检索/读取、**未点名工具时自主先调用 `note_search`**，以及 create→verify→trust→默认搜索→read 完整链路；证据与会话 ID 见状态文档 §6.2；HTTP 入口尚未用真实 AI 客户端实测。
- **尚未完成/验证**：M5 性能与检索调优；真人交互式 GUI/原生托盘/自启/系统通知/真实浏览器打开未做人工验收（无窗口 egui 测试、逻辑/集成测试与编译已通过）；PDF 导出、附件/图片渲染、原位逐字符富文本 WYSIWYG 未实现（属后续增强或已知边界）；模拟掉电不等同物理断电测试；真实模型未单独调用 move/delete/lease。

欢迎在遵守 [AGENTS.md](AGENTS.md) 与项目文档的前提下参与贡献；提交前请确保不包含本地路径、个人信息、密钥、个人数据或临时生成物。
