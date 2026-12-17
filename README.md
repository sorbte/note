# note — 个人 AI 知识库

> **当前状态（2026-12-18）：M0–M2 已实现并通过本地 Windows 测试（56 项，含崩溃/故障注入）、GitHub Actions 三平台 CI（Windows/Ubuntu/macOS）与 DeepSeek Harness 真实模型 MCP 会话验证。** M3（纯 Rust 桌面应用）与 M4（HTTP MCP、托盘、开机自启、后台巡检/通知）尚未实施，M5（仅性能与检索调优）未开始；边界/故障恢复测试已在本阶段完成，不推迟到 M5。当前可用的是 `note` CLI（含 stdio MCP）与 `note-core`；没有桌面应用或 HTTP 服务。详见 [实施与验证状态](docs/IMPLEMENTATION_STATUS.md) 与 [M0 决策记录](docs/M0_DECISIONS.md)。

`note` 是一个面向个人使用的本地知识库项目：把可复用的知识保存在普通 Markdown 文件中，让 AI 通过 MCP 在需要时检索、读取和写入；同时规划一个纯 Rust 原生桌面应用，用于人阅读、所见即所得编辑、浏览反向链接与完整图谱，并管理知识的时效、信任和后台提醒。桌面应用属于后续阶段。

## 核心理念

- **Markdown 是唯一真源**：笔记就是普通的 Markdown 文件（YAML frontmatter + 正文）加普通附件。离开 `note` 也能用其他编辑器、Git 或 Markdown 工具打开。
- **检索是缓存**：Tantivy 索引、manifest、链接关系、反向链接和图谱都是可丢弃、可重建的派生数据；删除索引不会丢知识。
- **AI 通过 MCP 取用知识**：AI 客户端可以搜索、读取、创建、更新、核实、评审、移动和删除笔记；写入受 revision 校验、锁、原子写入、幂等与任务级租约约束。
- **人机共用同一份知识**：CLI/MCP 与后续桌面应用调用同一套核心服务，不存在两套“保存”或“过期”逻辑。
- **单机多进程**：只协调同一台机器上的 MCP、CLI（以及后续桌面应用）进程；不做跨机锁、自动合并或 CRDT。

## 已实现范围（M0–M2）

- **M0**：冻结口径记录、三平台 CI 工作流（fmt / clippy / test，已在 GitHub Actions 三平台真实通过）、验收用例映射与客户端配置文档。
- **M1 `note-core` + `note` CLI**：Markdown/frontmatter 解析与未知字段保留；BLAKE3 revision；进程内锁 + 文件锁与 `BUSY` 超时；Windows/Unix 原子替换（Windows `MoveFileExW` 写穿）与直接删除；时效状态与信任评审（正文摘要绑定、失效与重审）；四类链接/块 ID 解析、反向链接与图谱派生缓存；Tantivy + `tantivy-jieba` 中英文/代码检索、增量对账、缓存删除/损坏重建、`omitted_*` 计数；任务级租约（TTL、fencing、人工接管/保存失效，记录被占用时用 fail-closed `.revoked` 标记）；`note_move` 入站链接尽力改写；直接删除两阶段幂等（pending 恢复也重验租约与 revision）；`note adopt` 人工纳管未纳管 Markdown 文件；`doctor`（含相对附件引用失效检查）、`reindex`、`index status`、`graph`、`backlinks` 等；模拟掉电/进程中止的故障注入恢复测试（临时文件、替换、删除 pending/unlink、移动、索引 commit/generation 切换、租约双写失败）。
- **M2 stdio MCP**：`note-mcp` 以行分隔 JSON-RPC 2.0 提供服务；9 个工具（`note_search`、`note_read`、`note_create`、`note_update`、`note_verify`、`note_trust`、`note_move`、`note_delete`、`note_lease`）；结构化 + 文本双输出、稳定错误码、`instructions`、默认关闭并需手动开启、`read-only`/`create-only`/`read-write` 模式；stdout 仅承载协议消息。支持 MCP 协议版本 `2024-11-05`、`2025-03-26`、`2025-06-18`、`2025-11-25`。

## 快速开始（当前可用）

要求 Rust stable（`Cargo.lock` 固定依赖版本）。在仓库根目录构建：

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

对尚无有效 frontmatter 的普通 Markdown，可人工显式纳管（保留原文件全部文本作为正文，不改写编码；AI MCP 工具不提供纳管）：`note --vault "<VAULT_PATH>" adopt "notes/未纳管.md" --title "纳管标题"`。

启用本地 stdio MCP（默认关闭）：

```powershell
note --vault "<VAULT_PATH>" config set-stdio --enabled true --mode read-write
```

然后在 AI 客户端中配置 `note mcp --vault "<VAULT_PATH>"`，不需要桌面应用运行。`--mode` 省略时保留当前模式（首次为 `read-write`）；关闭时用 `note --vault "<VAULT_PATH>" config set-stdio --enabled false`，不会重置已配置的只读/仅创建模式。客户端配置示例、协议版本与规则模板见 [MCP_CLIENT_SETUP.md](docs/MCP_CLIENT_SETUP.md)。**M2 尚未在真实 AI 客户端新会话中验证“先查知识库”的规则遵循**，需要在客户端加入 `instructions` 或规则模板后人工确认。

## 主要特性（设计目标）

以下为完整产品目标，其中标注“后续”的部分尚未实现。

### 数据、检索与一致性

- Markdown + YAML frontmatter + assets 作为唯一真源；SQLite、图数据库或第二份权威知识数据不参与存储。
- Tantivy 全文检索；中文分词固定使用 `tantivy-jieba` 0.21.0（配合 Tantivy 0.27.0），支持中英文混合与代码/错误码检索；MVP 不做向量检索。
- 写入采用乐观并发（`expected_revision`，整文件 BLAKE3 摘要）和短期 vault 锁；先原子提交 Markdown，再更新索引；索引落后时由对账修复。
- 文件监听只用于桌面端刷新（后续），不作为正确性前提；搜索/读取前按需对账。

### AI 接入（MCP）

- 工具集合：`note_search`、`note_read`、`note_create`、`note_update`、`note_verify`、`note_trust`、`note_move`、`note_delete`，以及可选的任务级租约 `note_lease`。
- **stdio 与 HTTP 两个入口默认都关闭**，需用户手动开启，可同时开启（HTTP 为后续 M4）：
  - stdio 面向本地，由 AI 客户端按需拉起 `note mcp`，不要求桌面应用运行；
  - HTTP 面向远程，规划由桌面应用托管，需要桌面应用运行；默认只读，写权限另行显式开启，必须 bearer token，远程/局域网需 TLS 或可信反向代理。**当前版本未实现 HTTP 入口。**
- AI 可自主决定创建、更新、核实、设置状态/替代关系、信任评审、重命名/移动，以及经用户明确同意后的直接删除；安全不变量不由 AI 决定。删除的“用户同意”是 AI 行为规则，`note` 无法验证聊天中的同意，不构成系统门禁。

### 纯 Rust 原生桌面应用（后续 M3/M4）

- 桌面应用计划采用 `eframe`/`egui`，**不使用 WebView、HTML/CSS/JS、Node 或浏览器**；当前仓库没有桌面程序。
- 规划能力：所见即所得编辑器与 Markdown 源码模式；反向链接面板、完整链接图谱、块级引用/嵌入；时效与信任评审、待复核/未信任视图、冲突与租约提示；系统托盘、后台驻留、开机自启、定时通知与只读后台巡检。
- 知识时效与信任评审：`verified_at`、`verified_by`、`verification_basis`、`review_after`、`expires_at`、`applies_to`；默认搜索只返回有效 `trusted`、未过期、活跃的笔记，可显式放宽并报告省略数量。M1–M2 已在核心/CLI/MCP 中实现这些语义，桌面界面待 M3。
- 归档通过 `status: archived` 表达；**没有回收站/软删除**，`note_delete` 就是直接删除。AI 仅在用户明确同意后调用，这是 AI 行为规则，系统无法验证聊天中的同意。

### 平台与运行方式

- 目标平台：Windows、Linux、macOS；核心三平台文件系统 CI 已真实通过（Windows 55 / Ubuntu 53 / macOS 53 passed，见 [实施与验证状态](docs/IMPLEMENTATION_STATUS.md) §6）；桌面应用与桌面冒烟测试尚未实施（M3/M4）。
- 当前运行时不依赖外部数据库、Node、Python 或 WebView；后续桌面能力同样保持纯 Rust。
- 默认按需运行；后台驻留、开机自启与巡检由用户显式开启（后续 M4）。

## 当前不做什么

- 不做内容治理、自动去重、语义合并或清理套件。
- 不做内置版本历史/撤销，不自动 Git 提交，不把会话当备份；恢复依赖外部备份或手动 Git。
- 不做多用户协作、云端同步、跨设备同时写入或 CRDT。
- MVP 不做向量检索、知识图谱数据库、自动事实核查或移动端 App。
- 不做回收站、软删除或恢复；删除是直接删除。
- 本轮不实施 M3–M5：桌面 GUI、HTTP MCP、托盘/自启/巡检/通知、性能与检索质量调优。

## 技术栈与依赖

- **语言**：Rust stable，Cargo workspace；`Cargo.lock` 固定实际解析版本。
- **全文检索**：`tantivy` 0.27.0；中文分词 `tantivy-jieba` 0.21.0。
- **MCP stdio**：`note-mcp` 直接实现行分隔 JSON-RPC 2.0（M0–M2 不引入 `rmcp`；HTTP MCP 在 M4 再评估 SDK/实现方式）。`note-cli` 提供 `note` 二进制与 `note mcp` 入口。
- **存储与基础**：`fs4` 咨询锁、`serde_yaml_ng` 仅处理 frontmatter、`blake3`、`ulid`、`chrono`（UTC 日期/时刻）、`jiff`（IANA 时区本地日期）、`clap`、`thiserror`。候选 `rmcp`、`eframe`/`egui`、`tray-icon`、`auto-launch` 等未在 M0–M2 引入。
- **桌面 GUI（后续）**：纯 Rust 原生，首选 `eframe`/`egui` 0.38.x；具体版本在 M3 实施时锁定。

## 项目文档

项目规则与架构内容统一放在 `docs/`，按任务渐进式阅读，不需要一次加载全部文档。

| 文档 | 说明 |
|---|---|
| [docs/README.md](docs/README.md) | 项目文档总入口与渐进式加载说明 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 架构技术文档（v1.3 已冻结）：产品边界、数据模型、时效/信任、索引一致性、MCP、GUI、安全、测试与阶段 |
| [docs/M0_DECISIONS.md](docs/M0_DECISIONS.md) | M0 口径冻结与实施决定（依赖、stdio MCP 实现、平台适配、测试时钟） |
| [docs/ACCEPTANCE_TESTS.md](docs/ACCEPTANCE_TESTS.md) | §11.2 的 A01–A17 验收映射、M0–M2 清单与实际自动化结果 |
| [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) | 当前实现范围、本地验证记录、验收对照、已知限制与后续阶段 |
| [docs/MCP_CLIENT_SETUP.md](docs/MCP_CLIENT_SETUP.md) | stdio MCP 手动开启、客户端配置样例、规则模板、协议版本与错误恢复 |
| [docs/mcp-client-config.example.json](docs/mcp-client-config.example.json) | MCP 客户端配置占位示例 |
| [AGENTS.md](AGENTS.md) | 面向 AI agent 的通用协作规则，以及指向 `docs/` 的渐进式加载索引 |

## 开发状态与验证

- M0–M2 本地验证（2026-12-18，Windows；`rustc`/`cargo` 1.100.1）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 通过；共 56 个测试（核心 38、MCP 协议 6、CLI/MCP 端到端 5、崩溃/故障注入 7），详见 [IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) §3。
- **真实客户端验证**：DeepSeek Harness（`@deepseek-ai/dsh-mcp-client` stdio，真实 `deepseek-flash` 会话）实测通过检索/读取、**未点名工具时自主先调用 `note_search`**，以及 create→verify→trust→默认搜索→read 完整链路；证据与会话 ID 见 [IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) §6。
- **尚未完成/验证**：M3 桌面应用、M4 HTTP/托盘/自启/巡检/通知、M5 性能与检索调优；真实模型未单独调用 `note_move`/`note_delete`/`note_lease`（由 stdio 子进程自动化覆盖）。模拟掉电不等同物理断电测试。
- 后续实现按架构文档阶段推进：M3 完成纯 Rust 桌面应用；M4 补齐 HTTP MCP、后台驻留、开机自启、巡检与通知；功能完成后再进入 M5 性能调优。

欢迎在遵守 [AGENTS.md](AGENTS.md) 与项目文档的前提下参与贡献；提交前请确保不包含本地路径、个人信息、密钥、个人数据或临时生成物。
