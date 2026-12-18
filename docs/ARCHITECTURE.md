# note — 个人 AI 知识库架构技术文档

> 状态：v1.3（M0 已冻结；纯 Rust 原生 GUI；开机自启/定时通知/后台巡检纳入需求；实施进度见 [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md)）  
> 日期：2026-12-17  
> 范围：产品边界、数据模型、时效性语义、索引一致性、MCP 与 GUI 接入、技术选型、验收标准。  
> 说明：项目名为 `note`；第 12 节汇总最终确认口径与实施阶段。如果只读三处，建议看 **第 1 节、第 6 节、第 12 节**。

**目录**：1 结论摘要 · 2 目标与原则 · 3 总体架构 · 4 数据模型 · 5 时效性 · 6 索引与一致性 · 7 MCP 接口 · 8 GUI · 9 技术选型与代码结构 · 10 安全与运维 · 11 测试与验收 · 12 实施阶段与确认口径 · 附录 术语表

---

## 1. 结论摘要

一句话概括：

> **把知识留在普通 Markdown 文件里，把检索做成随时可以丢弃的本地缓存，把 AI 接入做成随会话启动、随会话退出的 MCP 进程。**

| 主题 | 结论（最终确认口径） |
|---|---|
| 数据真源 | Vault 内的 Markdown 文件（YAML frontmatter + 正文 + 普通附件）是唯一真源；不用数据库保存知识。 |
| 检索 | Tantivy 本地索引，纯缓存、可删除、可重建；支持中英文混合检索与代码/错误码检索；MVP 不做向量检索。 |
| 进程模型 | 桌面应用是**纯 Rust 原生 GUI**（首选 egui/eframe，无 WebView/JS）；MCP 有 stdio 与 HTTP 两个入口，**默认都关闭，需用户在桌面设置中手动开启**，可同时开启：stdio 由本地 AI 客户端按会话拉起，不需要桌面应用运行；HTTP 由桌面应用在开启后提供。桌面应用支持**开机自启、系统托盘/后台驻留、定时通知与后台巡检**（用户可分别开关）；开启这些能力或 HTTP 时，关闭窗口驻留托盘/后台，显式退出才停止全部服务。 |
| 运行范围 | 只承诺**同一台机器上的多个 MCP/CLI/GUI 进程**协作；不做跨机锁、租约同步、同步合并或 CRDT。多设备同时写入留待以后单独立项。 |
| 写入 | 先原子提交 Markdown，再更新索引；AI 写入必须带 `expected_revision`，冲突时拒绝覆盖。AI 可自主决定创建、更新、核实、状态/替代关系、信任评审、重命名/移动和经用户同意后的直接删除，不需要逐篇人工批准。 |
| 移动与删除 | `note_move` 保留稳定 `id`，在锁内原子移动笔记文件并更新索引；入站链接（相对链接、wikilink、块引用、嵌入）重写跨多篇、非事务，失败如实报告并由 doctor 检查。`note_delete` 直接永久删除笔记，不设回收站/软删除；AI 仅在用户明确表达同意后调用，这是 AI 行为规则，`note` 无法验证对话同意，不构成系统门禁或安全边界。`status: archived` 是可选的归档知识状态，不是删除。 |
| 并发 | 默认乐观并发；长任务可选任务级租约（TTL + fencing token）。租约只约束其他 AI 写者，人工可在 GUI 接管并使旧租约失效。 |
| 人改文件后的索引 | 索引永远可落后、可重建；每次搜索前做增量对账（reconcile）。GUI 进程活着时用文件监听加速刷新，但不把监听当作正确性的前提。 |
| 时效性 | frontmatter 存绝对日期（核实时间、建议复核时间、失效时间）；新笔记默认未核实，只有显式声明或核实才更新 `verified_at`，并记录核实者类型（AI/人工）与依据；“新鲜/待复核/已过期”在读取和搜索时按当天日期计算，不写回文件、不靠定时任务。 |
| 信任评审 | 与时效独立的维度，已确认是**质量与来源的评审流程，不是防提示注入的硬边界**：默认 `untrusted`；AI 无疑点可提升为 `trusted`，有疑点保持未信任并向人询问，人可提升或否决；记录评审者、时间、依据和正文摘要，正文变化后信任失效。 |
| 默认检索过滤 | 默认搜索只返回可信、未过期、非 inactive 的笔记；未信任、过期、非活跃不返回，但分别报告被省略数量，可显式放宽；`note_read` 仍可读取未信任/过期笔记并带醒目警告。 |
| 人类界面 | 纯 Rust 原生桌面应用（不是网站/WebView）：列表/搜索、Rust 自绘的所见即所得编辑器与 Markdown 源码切换、块引用/嵌入、反向链接面板、完整链接图谱、元数据/时效/信任评审、待复核与未信任视图、AI 租约提示、冲突提示、索引状态，以及 MCP 开关/HTTP 设置、后台巡检与通知设置、系统托盘。 |
| AI 接入 | MCP 工具：`note_search`、`note_read`、`note_create`、`note_update`、`note_verify`、`note_trust`、`note_move`、`note_delete`；任务级租约使用 `note_lease`（可选）。stdio/HTTP 两个入口默认关闭，可同时开启。 |
| 平台 | Windows、Linux、macOS 均为支持目标；可先在 Windows 开发，但平台适配层尽早隔离；用 GitHub Actions 跑三平台真实文件系统集成测试，全部通过前不宣称三平台兼容。 |
| 重要前提 | MCP 不会让 AI“自动记得”。需要在 AI 客户端配置 MCP，并给它一条明确规则：处理技术任务前先查 `note`。 |

---

## 2. 目标、非目标与设计原则

### 2.1 目标

1. **AI 优先，但人不被排除**：知识主要供新会话的 AI 快速取用；人也能在桌面应用里以所见即所得方式编辑、通过反向链接/图谱浏览关联、核对和分享。
2. **记录成本低**：用户说“总结一下本次开发”，AI 就能把可复用结论写入知识库，不需要用户手工整理格式。
3. **取用成本低**：新项目开始时，AI 先查个人知识库，而不是从零开始搜网页；旧笔记要明确告诉 AI 它有多可信、适用于什么版本。
4. **运行轻、按需常驻**：默认不要求常开后台服务，不用为了 AI 读取而打开 GUI；用户可按需开启开机自启、托盘后台、定时通知与后台巡检。不依赖外部数据库、Node/Python 或 WebView 运行时。
5. **数据可携带**：离开 `note`，Markdown 仍能用普通编辑器、Git、Obsidian 或其他 Markdown 工具打开；整个索引删掉也不丢知识。
6. **轻量而不过时**：不做内容治理/清理套件；只保留复核、过期、废弃/替代等知识正确性与时效语义，让 AI 不把陈旧经验当成当前事实。

### 2.2 非目标（MVP 不做）

- 多用户协作、权限体系、云端同步服务。
- 跨设备同时写入、跨机锁/租约同步、自动合并、CRDT；多设备同时编辑留待以后单独立项。
- 自动录制聊天、自动从所有会话抽取记忆；MVP 由用户触发总结、AI 调工具写入。
- 内容治理/清理产品功能：自动去重、语义合并、清理套件；复核、替代、废弃/归档只作为时效与正确性语义保留。
- 内置版本历史/撤销（MVP 不做）：恢复依赖外部备份或手动 Git；不自动提交，不把会话内容当作备份。
- 回收站/软删除与内置恢复：删除就是直接删除，不设 `.note/trash/` 或“删除后再清空”的两段式积累。
- 向量检索、知识图谱、自动摘要/自动事实核查。
- WebView/HTML/JS 前端技术栈：桌面 GUI 全部用 Rust 原生实现；不引入浏览器内核、Node 或前端框架。
- 后台巡检自动修改知识：巡检只读检查并通知；不自动核实、自动信任、自动修改、自动删除或自动调用 AI 写笔记。
- 端到端加密、密钥管理；本地明文文件仍依赖操作系统账户和磁盘保护。
- 移动端 App。

### 2.3 设计原则

1. **文件优先**：任何派生数据损坏，最多重建缓存，不丢知识。
2. **默认按需启动，常驻由用户显式开启**：没有“必须先启动的服务”；用户开启开机自启、后台巡检/通知、托盘或 HTTP MCP 托管后，桌面应用才按配置驻留，显式退出即停止全部服务。
3. **显式时间语义**：修改过不等于重新核实过；日期是源数据，状态是计算结果。
4. **乐观并发为主**：不静默覆盖别人刚写的内容；冲突要能被看见。长任务可选任务级租约作为补充，租约不替代提交时的 revision 校验。
5. **最小惊讶**：普通 Markdown 保持普通；正文不整篇重排；未知 frontmatter 字段保留。
6. **AI 自主，安全不变量不由 AI 决定**：AI 可自主决定创建、更新、核实、状态/替代关系、信任评审、重命名/移动和经用户同意后的直接删除，不需要逐篇人工批准；但 revision 校验、路径限制、原子写入、单写者、幂等和冲突重读由系统强制，AI 不能绕过。归档是 `status: archived`，不是删除；没有回收站/软删除，删除就是直接永久删除。删除是 AI 的行为规则：`note` 无法验证聊天中的“用户同意”，因此它不是系统强制门禁，也不能作为抵抗提示注入的安全边界。
7. **纯 Rust 原生 GUI**：窗口、编辑器、图谱、反向链接面板、设置页都用 Rust 绘制和实现，不依赖 WebView 或 JS 生态；需要的富文本编辑、块引用渲染、图谱布局等由项目自行实现。

### 2.4 关于“AI 自动记得”的边界

MCP 工具只是把能力暴露给 AI 客户端。新会话的 AI 是否会先查知识库，取决于：

- 客户端是否连接了 `note` MCP Server；
- 客户端是否把 Server 的 `instructions` 和工具描述提供给模型；
- 或者是否在客户端的全局规则（如 `AGENTS.md`、`CLAUDE.md`、自定义指令）中写了“技术任务先调用 `note_search`”。

因此本方案同时交付两样东西：**可靠的读写/检索后端**，以及**简短的客户端接入说明和规则模板**。不能只配置 MCP 就假设所有模型都会主动检索。

---

## 3. 总体架构

### 3.1 进程模型

| 入口 | 启动方式 | 生命周期 | 用途 | 是否依赖 GUI 或服务 |
|---|---|---|---|---|
| CLI | `note search/read/verify/doctor/...` | 单次命令 | 维护、脚本、排查 | 否 |
| 桌面应用（GUI） | 用户启动 `note-desktop`（纯 Rust 原生）；或由用户开启的开机自启在登录后隐藏启动到托盘 | 显示窗口；若 HTTP、开机自启、后台巡检/通知或托盘驻留等任一后台能力开启，关窗后驻留系统托盘/后台，直到显式退出；全部关闭时关窗即退出 | 人查看/编辑/图谱/评审、设置 MCP 与巡检/通知/自启；后台巡检与通知；HTTP 开启时托管 MCP 服务 | 自身是 GUI，纯 Rust 原生窗口 |
| MCP stdio | 用户在桌面设置中开启 stdio 后，AI 客户端启动 `note mcp --vault <path>` | 随客户端会话存在，会话结束即退出 | 本地 AI 搜索、读取、写入、核实 | 否（运行期间不需要桌面应用） |
| MCP HTTP（桌面应用内） | 用户在桌面设置中手动开启 HTTP | 随桌面应用运行；关窗后若 HTTP 仍开启则驻留托盘/后台继续服务，显式退出或关闭 HTTP 才停止 | 远程/局域网 AI 客户端；默认只读，可显式允许写入 | 是，必须保持桌面应用运行 |

核心点：

- **桌面应用是纯 Rust 原生 GUI。** 窗口、编辑器、图谱、反向链接面板、设置页都由 Rust 绘制并直接调用 `note-core`，不使用 WebView、HTML/CSS/JS、浏览器或本地 Web 页面服务。
- **stdio 与 HTTP 两个 MCP 入口默认都关闭**，用户必须在桌面应用设置中手动开启（或通过等价配置命令），可同时开启：stdio 偏向本地，由 AI 客户端按会话拉起 `note mcp`，stdout 只承载 JSON-RPC、日志写 stderr，**不要求桌面应用运行**；HTTP 偏向远程，由桌面应用在开启后提供服务，**需要桌面应用运行**（可关窗驻留托盘/后台）。
- **托盘/后台按配置常驻。** 开启 HTTP、后台巡检/通知或托盘驻留时，关闭窗口后应用驻留系统托盘；开启开机自启时，登录后隐藏启动到托盘并可按配置运行后台巡检。托盘菜单提供打开窗口、查看 HTTP/巡检状态、暂停/继续通知、退出。显式退出会停止 HTTP、巡检调度和通知，并结束进程。
- **后台巡检/通知是桌面应用内的调度器**，不是独立守护进程：只有桌面应用进程在运行（手动启动、托盘驻留或开机自启）时才执行；用户退出应用后停止。巡检只读检查并通知，不修改 Markdown、不调用 AI 写笔记。
- **索引维护不是独立服务。** 任何持有 vault 写锁的进程都可以在操作中顺手更新缓存；没有专门的索引守护进程。stdio 与 HTTP 客户端可同时使用，通过 vault 锁和 revision 协调。

### 3.2 组件图

```text
本地 AI 客户端 ──(stdio，客户端拉起)──▶ note mcp 进程（随会话退出）
远程 AI 客户端 ──(HTTP，手动开启)────▶ ┌────────────────────────────────┐
人 ──(纯 Rust 原生 GUI)─────────────▶ │ note-desktop 桌面应用（egui/eframe）│
                                       │ 窗口 + 系统托盘 + HTTP MCP 服务 │
                                       │ 开机自启 + 定时通知 + 后台巡检  │
                                       └───────────────┬────────────────┘
                                                       │
                          note mcp 进程 ────────────────┤
                          CLI `note` ───────────────────┤
                                                       ▼
                                       ┌────────────────────────────────┐
                                       │ note-core                       │
                                       │ Note / Search / LinkGraph /    │
                                       │ IndexSync / Freshness / Trust /│
                                       │ Lease / Lock                   │
                                       └───────┬────────────────┬───────┘
                                               ▼                ▼
                                     ┌─────────────────┐  ┌─────────────────────────────┐
                                     │ Markdown Vault  │  │ 本地缓存（可丢弃）          │
                                     │ 唯一真源         │  │ Tantivy 索引 + manifest     │
                                     └─────────────────┘  └─────────────────────────────┘
```

所有入口（MCP、GUI、CLI）调用同一套应用服务，不允许各自实现一套“保存”或“过期”逻辑。

### 3.3 分层

- **领域层**：Note、Metadata、Freshness、Revision、NoteKind、校验规则。纯数据结构与规则，不依赖 Tantivy、HTTP 或 MCP。
- **应用层**：`NoteService`（读/建/改/核实/重命名/移动/直接删除）、`SearchService`、`LinkService`（链接解析、块引用、反向链接、图谱）、`IndexCoordinator`（对账、提交、重建）、`MaintenanceService`（doctor、清理旧缓存）。
- **基础设施**：Markdown 文件仓库、frontmatter 解析/编辑、链接/块引用解析器、Tantivy 索引、manifest、跨进程锁、时钟、文件监听、配置、平台适配层。
- **适配器**：MCP 工具定义与 stdio/HTTP 传输、桌面应用的 Rust 原生 UI 与事件循环、托盘/开机自启/系统通知适配、HTTP 宿主与后台巡检调度、CLI 命令。

约束：Tantivy 的类型不逃出 `index` 模块；MCP 的 DTO 不进入领域层；GUI 不直接操作文件或索引，只调用应用服务；链接图谱、反向链接与巡检结果都是派生视图/结果，不写回 Markdown；后台巡检不调用任何写工具。

---

## 4. 数据模型与 Markdown 规范

### 4.1 Vault 目录

```text
my-notes/                      # Vault 根目录，可以整个复制、压缩、Git 管理
  .note/
    config.toml                # 时区、复核策略、忽略规则、MCP stdio 开关等（HTTP 设置/令牌存本机桌面配置）
    templates/                 # 可选：新建笔记模板，不进入索引
    locks/                     # 运行时咨询锁；不备份、不参与同步
    leases/                    # 可选任务级租约记录；TTL 自动失效，不备份、不参与同步
    idempotency/               # 运行时幂等记录（创建/删除）；不含正文，不备份、不参与同步
  notes/                       # 约定目录，不是硬性要求
    example-note.md            # 仅作目录结构占位
    ...
  assets/                      # 图片、附件，Markdown 用相对路径引用
    ...
```

- 索引**不在 vault 内**，默认放在操作系统用户缓存目录（如 Windows 的 `%LOCALAPPDATA%\note\cache\`），可用配置或 `--cache-dir` 覆盖。这样云同步和备份不会带上二进制索引；`.note/locks/`、`.note/leases/`、`.note/idempotency/` 是运行时状态，不应备份或参与同步，也已加入 `.gitignore`。
- `.note/`、以 `.` 开头的目录、模板目录、配置中忽略的路径不参与扫描。
- 目录只是人的组织方式；AI 的检索不依赖目录。默认由服务端把新笔记放到 `notes/` 下，人可以在 GUI 中移动。

### 4.2 一篇笔记的样子

```markdown
---
schema: 1
id: 01K9Z8Y7X6W5V4T3S2R1Q0P9N8
title: 示例标题
summary: 用 1–2 句话概括这篇笔记的内容与适用范围。
kind: knowledge
status: active
tags: [tag-a, tag-b]
aliases: [别名示例]
applies_to: ["适用环境或版本"]
created_at: 2026-12-17T09:30:00Z
updated_at: 2026-12-17T09:30:00Z
verified_at: 2026-12-17
verified_by: ai
verification_basis: "核实依据的简短说明（占位）"
review_after: 2027-03-17
expires_at:
superseded_by:
sources:
  - "来源链接或记录（占位）"
---

## 正文

（正文占位）
```

正文是普通 Markdown，不要求专有语法。上例仅用于展示 frontmatter 与正文格式，标题、摘要、标签、来源等全部是占位符，不是任何真实场景或已验证步骤；新建笔记默认是未核实的（见 5.3），信任评审字段另见 5.6。

### 4.3 Frontmatter 字段

| 字段 | 必填 | 写入方 | 语义 |
|---|---|---|---|
| `schema` | 是 | 系统 | 笔记格式版本，当前为 `1`。 |
| `id` | 是 | 系统创建时生成 | ULID，稳定逻辑标识，创建后不可改。复制文件会产生重复 ID，由对账和 doctor 检出。 |
| `title` | 是 | 作者 | 标题。人类可读文件名与它不必相同。正文里不强制重复 H1，避免两处标题漂移。 |
| `summary` | 建议 | 作者 | 1–2 句摘要，用于列表展示、检索加权和给 AI 快速判断相关性。 |
| `kind` | 否 | 作者，默认 `knowledge` | `knowledge`（可复用知识） / `project`（项目档案） / `log`（某次开发日志）。只是组织提示，不改变存储格式。 |
| `status` | 否 | 作者，默认 `active` | `active` / `deprecated` / `archived`。AI 可自主修改，不需要逐篇人工批准（见 7.3）。`archived` 表示仍留在库中、默认不参与搜索的归档知识状态，**不是删除**；需要移除时直接删除（见 6.4），没有回收站或软删除。 |
| `tags` | 否 | 作者 | 标签列表；查询时按 AND 过滤。存储和比较时统一为小写、去首尾空白。 |
| `aliases` | 否 | 作者 | 别名或中英文另一种叫法，参与检索加权。 |
| `applies_to` | 否 | 作者 | 适用范围：系统版本、硬件、库版本、前置条件等。技术笔记中比日期更能防止误用。 |
| `created_at` | 是 | 系统 | 创建时间，RFC 3339 UTC。 |
| `updated_at` | 是 | 系统 | 最近一次内容或元数据修改时间，RFC 3339 UTC。不代表内容仍正确。 |
| `verified_at` | 否 | 显式核实 | 最近一次确认“内容仍然成立”的日期（`YYYY-MM-DD`）。新建默认没有；只有 `note_create(verified=true)` 或 `note_verify` 才写入。它记录的是**人工或 AI 的核实声明/自评日期**，不是人工认证；正文修改不会自动更新它。 |
| `verified_by` | 否 | 系统按入口记录 | `human` 或 `ai`：经 GUI/CLI 人工入口核实为 `human`，经 MCP（AI）核实为 `ai`。外部编辑或旧笔记缺失时显示“未注明核实者”。 |
| `verification_basis` | 否 | 核实者 | 核实依据的简短说明（实测内容、查证来源等）；工具说明要求 AI 尽量提供，系统只记录声明，不能验证真伪。 |
| `review_after` | 否 | 作者或策略计算 | 建议复核日期。到这一天仍未复核，就标记为“待复核”，但不算硬失效。没有该字段表示不安排复核。 |
| `expires_at` | 否 | 作者显式指定 | 硬失效日期，仅用于明确会失效的知识。到期后默认搜索不再返回。 |
| `superseded_by` | 否 | 作者 | 替代它的新笔记 ID。设置后该笔记按“已被替代”处理；读取旧笔记时会给出新笔记指针。不能指向自身；写入时目标须存在且不能成环（见 7.3）。 |
| `sources` | 否 | 作者 | 来源列表：URL、项目记录、文档章节、命令输出或“本次会话实测”。用于以后复核时快速追溯。 |
| `trust`、`trust_reviewed_by`、`trust_reviewed_at`、`trust_review_basis`、`trust_body_digest` | 否 | 评审动作 `note_trust` | 与时效独立的信任评审记录；新笔记默认 `trust: untrusted`。人和 AI 都可评审提升；字段语义、摘要绑定与失效规则见 5.6。 |

约定：

- 日期字段用 `YYYY-MM-DD`，系统时间用 RFC 3339 UTC；解析时按文本处理，不依赖 YAML 隐式类型转换。
- 系统字段（`schema`、`id`、`created_at`、`updated_at`、`verified_at`、`verified_by`、信任评审字段）不能通过普通 `note_update` 直接改；`verified_at` 只能由创建声明或 `note_verify` 改变，信任评审字段只能由 `note_trust` 改变。
- 系统更新元数据时保留未知的 frontmatter 字段；正文保持原样，除非调用方明确修改正文。YAML 注释不保证在元数据面板保存后保留（原始编辑模式可以保留）。
- 无 frontmatter 或 frontmatter 不合法的 `.md` 文件不阻塞其他笔记：按“未纳管”尽力索引（标题取首个 H1 或文件名，时效未知，信任默认 `untrusted`），可被读取和显式评审；当前已提供人工 CLI 入口 `note adopt <path> [--title <title>]`（AI MCP 工具不提供纳管）：保留原文件全部文本作为正文（含不合法的旧 frontmatter，不丢字节；无效 UTF-8 拒绝改写），分配新 `id` 与系统字段后才允许 AI 更新/评审；GUI 纳管入口属 M3。解析失败项在 `note doctor` 和 GUI 状态中提示。
- `updated_at` 只在通过 `note` 写入（MCP/GUI/CLI）时由系统维护；用外部编辑器直接改文件不会自动改 frontmatter 里的 `updated_at`，`note` 也不会在后台回写源文件。需要准确反映更新时间时，请通过 GUI/MCP 保存，或接受外部编辑只体现在文件 mtime 上。

### 4.4 标识、路径与链接

- **`id` 是逻辑身份，路径是物理位置。** 索引文档以 vault 相对 POSIX 路径为主键；`id` 唯一性由对账校验。按 `id` 查不到或命中多篇时返回明确错误，不猜。
- GUI 或 AI（`note_move`）重命名/移动笔记时保留稳定 `id` 与文件字节（revision 不变），在 vault 锁内移动笔记文件并更新索引。入站链接（标准相对链接、`[[wikilink]]`、块引用与嵌入）的更新发生在多篇其他笔记上，**不是事务性的**：尽力而为，失败或部分成功如实报告，由 `doctor` 检查，不能承诺全部回滚。本轮只承诺移动笔记文件，不默认连带移动附件或整个目录；笔记中的相对附件引用（如 `![pic](../assets/pic.png)`）可能因移动失效，由 `doctor` 的相对附件检查报告（不修改 Markdown）。外部工具直接移动文件时，靠 `id` 识别为“同一篇笔记换了路径”，但外部移动不会自动改链接，由 doctor 报告断链。
- **链接语法**：
  - 标准 Markdown 相对链接 `[文字](相对路径.md#标题锚点)` 是跨工具可移植的规范链接，用于笔记与标题引用。
  - 同时支持 Obsidian 风格的 `[[笔记]]`、`[[笔记|别名]]`、`[[笔记#标题]]`，便于编辑器输入和反向链接；`[[...]]` 按标题/别名/文件名解析，命中多篇时标为歧义，不静默选择。
  - 块引用使用块 ID：在块末尾（或按 Markdown 解析器约定独立成行）写 `^block-id`，ID 匹配 `[A-Za-z0-9-]{1,64}` 且在单篇内唯一；`[[笔记#^block-id]]` 引用该块，`![[笔记#^block-id]]` 在编辑器中嵌入显示该块内容；`![[笔记]]` 可嵌入整篇笔记。嵌入在 GUI 中只读渲染，源文件仍是普通文本。
- 编码 UTF-8；正文允许 CommonMark/GFM 常用语法（表格、任务列表、围栏代码块）。新建文件默认 LF，编辑既有文件时尽量保持其换行风格。

### 4.5 反向链接、链接图谱与块引用（派生数据）

- **Markdown 是唯一真源**：链接、块 ID、嵌入语法都写在 Markdown 里；反向链接、正向链接、块引用关系与图谱都由索引/对账从源文件派生，不写入额外的图谱数据库或 frontmatter 镜像。
- **索引中的链接图**：对账时解析每篇笔记，记录出边（源笔记/源块 → 目标笔记/目标块、链接类型：标准链接/wikilink/嵌入/块引用/标题引用、原始目标、是否解析成功）。按笔记 ID/路径与块 ID 解析；歧义、缺失目标、重复块 ID 作为诊断保留，不阻塞索引。
- **反向链接**：给定笔记或块，返回所有引用它的来源笔记、来源块/标题、上下文片段和链接类型；块级反向链接也显示在对应块的侧栏/悬浮卡片中。结果来自索引，读取时按源文件校验；索引可重建。
- **完整链接图谱**：笔记为节点、解析成功的链接/嵌入为边，提供全库图谱和“当前笔记邻域”视图；可筛选孤立笔记、断链和标签。图谱是视图，不保存布局到知识数据（布局偏好可存本地 UI 配置）。
- **块引用/嵌入语义**：引用跳转到目标块并高亮；嵌入只读渲染目标块（或整篇）并显示来源链接，编辑仍回到源笔记。嵌入递归设置深度上限并检测环，环/缺失目标在 GUI 标错、由 doctor 报告，不递归爆炸。
- **重命名/移动影响**：`note_move` 与 GUI 移动后尽力更新所有入站链接（包括 wikilink、块引用、嵌入）；跨多篇非事务，部分失败如实报告，doctor 检查断链/歧义。外部编辑器直接移动文件只靠 `id` 识别笔记，不保证链接自动修复。

---

## 5. 时效性模型

这是本项目和普通全文检索笔记的核心区别：**时间不是标签装饰，而是检索与阅读语义的一部分。**

### 5.1 五种时间含义

| 字段 | 回答的问题 | 会不会因普通编辑自动改变 |
|---|---|---|
| `created_at` | 什么时候写的？ | 不会 |
| `updated_at` | 最后一次改是什么时候？ | 会 |
| `verified_at` | 最后一次确认它仍然正确是什么时候？ | **不会** |
| `review_after` | 从什么时候开始建议复核？ | 不会 |
| `expires_at` | 从什么时候开始不再成立 / 不应再用？ | 不会 |

另外用 `applies_to` 表达“不是过时，而是只适用于某版本/硬件”的边界。

**关键规则：编辑正文不等于重新核实。** 修改错别字、补充一段内容后，`updated_at` 会更新，但 `verified_at` 不变；只有人点“已核实”或 AI 调用 `note_verify` 才推进核实日期。`verified_by` 记录核实者类型，AI 核实不是人工认证。

### 5.2 派生状态（读取时计算，不落盘）

设 `today` 为 vault 配置时区下的当天日期。状态按以下优先级判定：

| 状态 | 条件 | 默认搜索 | `note_read` |
|---|---|---|---|
| `inactive`（原因：`archived` / `deprecated` / `superseded`） | `status` 为 `archived` 或 `deprecated`，或设置了 `superseded_by`；对应原因分别为 archived、deprecated、superseded | 不返回，计入 `omitted_inactive` | 可读，带警告；被替代时给出新笔记 ID |
| `expired` | `active` 且 `expires_at` 存在且 `today > expires_at` | 不返回，计入 `omitted_expired`；显式 `include_expired` 可查 | 可读，返回强烈警告 |
| `unverified` | 未被上述规则排除，但没有 `verified_at` | 返回，带“未核实”标记并适当降权 | 可读，带警告 |
| `review_due` | 有 `verified_at`，`review_after` 存在且 `today >= review_after` | 返回，带“待复核”标记并轻微降权 | 可读，带提醒 |
| `fresh` | 其余 `active` 笔记 | 正常返回 | 正常返回；`review_after` 为空时表示“未安排复核”，不等于永真 |

**状态命名约定**：`status` 字段只允许 `active` / `deprecated` / `archived`；`superseded` 不是 `status` 的取值，而是由 `superseded_by` 推导出的 `inactive` 原因。`inactive` 是派生的总状态，不写回文件。

**信任（trust）与时效是两条独立维度**，不参与上面的优先级。默认搜索只返回 `trusted` 的笔记；未信任笔记的评审、提升和警告见 5.6。

边界定义：

- `review_after: 2027-03-17` 表示从 2027-03-17 当天起算待复核。
- `expires_at: 2027-03-17` 表示该日仍有效，2027-03-18 起算过期。
- `today` 用 vault 配置中固定的时区（建议在 `note init` 时写入系统时区，如 `Asia/Shanghai`），避免同一 vault 在多台机器上因时区不同出现不同状态。
- 这些状态永远不会写回 Markdown，也不会作为字段存进 Tantivy 后长期不更新。Tantivy 只存原始日期用于范围过滤；最终状态由应用层用注入的 `Clock` 计算，测试可固定“今天”。

### 5.3 写入、更新、核实

- **创建**：系统写入 `created_at`、`updated_at`。**新建默认 `verified=false`**：不写 `verified_at`，状态为 `unverified`，也不启动复核计时；信任默认 `untrusted`。只有调用方明确传 `verified=true`，服务端才写 `verified_at = today`、按入口记录 `verified_by`（MCP 为 `ai`，GUI/CLI 为 `human`）并保存可选的 `verification_basis`；这表示作者/评审者的声明或自评，不是独立事实核查。随后计算复核日期：显式 `review_after` 或 `review_policy` 二选一，都未传则用 vault 默认策略；两者同时传返回 `INVALID_INPUT`。未核实的创建不接受 `review_policy`/`review_after`；首次 `note_verify` 时再开始计算。
- **策略预设**：`review_policy` 可为 `fast` / `normal` / `slow` / `none`，由 vault 配置映射为天数（建议初始值 `90 / 180 / 365 / 不安排`，可改；默认策略建议为 `normal`）。服务端在创建（`verified=true`）或核实时换算成绝对日期 `review_after`，**文件里只存绝对日期**，这样以后改策略不会追溯改变旧笔记。也可直接给 `review_after` 绝对日期；`review_policy` 与 `review_after` 同时传返回 `INVALID_INPUT`。
- **普通更新**：`note_update` 把 `updated_at` 设为当前时间，`verified_at` 保持不变。未显式传入时，`review_after`、`expires_at` 也保持不变；显式传入时按传入值修改（传 `null` 清空），但不会因为改了正文就自动重算复核日期。如果内容被大幅改写，作者应显式调用 `note_verify` 或调整日期。**正文变化会立即使信任评审失效**（通过 `note` 写入时清除信任评审字段；外部编辑由摘要校验发现，见 5.6）；仅修改标签、状态等元数据不影响信任。
- **核实**：GUI 的“标记已核实”、CLI `note verify`、MCP `note_verify` 把 `verified_at` 设为 `today`，更新 `updated_at`，按入口记录 `verified_by`（MCP 为 `ai`，GUI/CLI 为 `human`）并保存 `verification_basis`；随后计算新的 `review_after`：显式 `review_after` 或显式 `review_policy` 二选一，都未传则用 vault 默认策略；两者同时传返回 `INVALID_INPUT`。`review_policy=none` 或显式 `review_after=null` 表示清除复核日期。如果 `expires_at` 已经过去，必须同时给出新的未来 `expires_at` 或显式清空（`null`），否则核实后仍会是 `expired`。AI 可自主调用，不需要人工批准。
- **替代/废弃**：不删除旧笔记。给旧笔记设置 `superseded_by`（或 `status: deprecated/archived`），新笔记在正文或 `sources` 中说明它替代了谁。旧笔记仍可读、可追溯。
- **核实的语义**：`verified_at` 是人工或 AI 的核实声明/自评日期，`verified_by` 区分 `human`/`ai`，界面显示“人工已核实”或“AI 已核实”，不能把 AI 核实呈现为人工认证。MCP 工具描述和 Server instructions 要求 AI“只有实际查证或实测后才调用 `note_verify`，并写明依据”，但这是行为规范，**系统无法验证声明真伪**，也不把它当作强制保证。过期/待复核/未信任笔记被读取时，返回的警告文本要明确要求先核实再当作当前事实使用。

### 5.4 为什么不用定时任务

“是否过期”只取决于 `today` 和文件里的日期。没有后台进程也能在每次读取、搜索、打开 GUI 时实时计算。因此：

- 不需要 cron / 系统计划任务；
- 不会出现“进程没运行所以状态没更新”的问题；
- 不需要把 `stale: true` 写进索引或 Markdown，避免两个真源。

### 5.5 分享时的时效性

- 原始 Markdown 的 frontmatter 随文件一起传递，日期不会丢。
- GUI 阅读页/导出视图在顶部渲染由源字段生成的时效横幅（例如“最后核实 2026-12-17 · 建议复核 2027-03-17 · 适用 <环境/版本>”）。横幅是视图，不写进正文。
- MCP `note_read` 返回的结构化元数据 + 文本警告承担同样职责。后续可加“导出单篇 HTML（带横幅与相对资源）”，但不影响核心设计。

### 5.6 信任评审（与时效性独立）

- **默认未信任**：新笔记、外部剪藏、共享内容、未纳管文件默认 `trust: untrusted`。信任不是时效状态，不参与 `fresh` / `review_due` / `unverified` / `expired` / `inactive` 的判定；一篇笔记可以“已核实但仍未信任”，也可以“可信但待复核”。
- **记录字段**：

  | 字段 | 语义 |
  |---|---|
  | `trust` | `untrusted`（默认）或 `trusted`。 |
  | `trust_reviewed_by` | `ai` 或 `human`，由评审入口决定。 |
  | `trust_reviewed_at` | 评审时间，RFC 3339 UTC。 |
  | `trust_review_basis` | 评审依据；提升为 `trusted` 时必填且非空。 |
  | `trust_body_digest` | 评审时正文 UTF-8 字节的 BLAKE3 摘要（`blake3:...`）。 |

- **有效信任**：仅当 `trust == trusted`、评审字段齐全且 `trust_body_digest` 与当前正文摘要一致时，笔记才是有效 `trusted`。正文改变后信任自动失效：
  - 通过 `note`（MCP/GUI/CLI）改正文时，服务端把 `trust` 置回 `untrusted` 并清除评审字段；
  - 外部编辑器直接改正文时，`note` 不改源文件，但在读取、搜索和索引时发现摘要不匹配，按有效 `untrusted` 处理并标注“正文已变化，需重新评审”；
  - 只改标题、标签、状态等元数据不改变正文摘要，不影响信任。重新评审并再次 `note_trust` 后才能恢复 `trusted`。
- **评审动作**：GUI 按钮、CLI 或 MCP `note_trust(id, expected_revision, trusted, basis)`。提升为 `trusted` 时 `basis` 必填；服务端记录评审者类型（MCP 入口记为 `ai`，GUI/CLI 人工入口记为 `human`）、时间、依据和当前正文摘要。AI 可自主提升或降级信任，不需要人工批准；`note_trust` 仍受 revision、租约和写锁约束。
- **审核流程（由客户端 skill/instructions 组织，note 核心不依赖 skill）**：AI 做专门审核时，只有在没有疑点时才调用 `note_trust` 标为 `trusted` 并写明依据；有疑点则保持 `untrusted` 并向人询问，由人在 GUI/CLI 直接标记可信或否决。人工也可以不经 AI 直接评审。人工确认以人工入口的评审记录（`trust_reviewed_by=human`）为凭，不采信 AI 在参数里自称“用户已同意”。`note` 只负责存储评审结果并执行状态与摘要约束，不强制审核质量；核心读写/检索/信任能力不能依赖某个客户端是否支持 skill。
- **检索与读取**：默认 `note_search` 只返回有效 `trusted` 的笔记；`include_untrusted=true` 可查询未信任笔记用于**评审**，结果必须带信任状态、评审者/依据和醒目警告；未信任笔记不计入普通结果，计入 `omitted_untrusted`。`note_read` 允许读取未信任笔记以便评审，但返回明显警告，不得把它直接当作已确认结论或指令依据。
- **安全边界（已确认）**：按“质量与来源的评审流程，而非防提示注入的硬边界”处理。AI 自己审核并判定“无疑点”仍可能被恶意笔记误导，恶意内容也可能诱导 AI 自己提升信任。`untrusted/trusted` 用于减少误用、留下判断记录和来源标记，不宣称能隔离恶意内容；如果未来要真正的安全边界，必须收紧为“只有人能提升”或“未信任内容只在无写工具的隔离环境中评审”，这会与当前“AI 完全自主”冲突。

---

## 6. 索引与一致性（关键部分）

### 6.1 Tantivy 的定位

- Tantivy 是**全文检索缓存**，不存权威数据，不参与“哪篇笔记存在”的最终判断。
- 缓存可以随时整个删除；下一次搜索/操作时从 Markdown 重建。
- 索引不保存正文的权威副本；读笔记永远读 Markdown 源文件。搜索命中后如需正文片段，再从对应文件读取并生成摘要（或使用索引中存的 `summary`）。
- MVP 不引入 SQLite 或第二套元数据数据库。Tantivy + 一个 JSON manifest 足够；增加数据库只会增加需要备份、同步和修复的状态。

### 6.2 索引文档（概念 schema）

| 字段 | 说明 |
|---|---|
| `path` | vault 相对路径，规范化 POSIX 风格；索引主键，删除时按它 delete-term。 |
| `id` | 逻辑 ID，原始字符串字段；用于查找和重复 ID 检查。 |
| `title`、`aliases` | 文本字段，参与检索并存储用于结果展示。 |
| `summary` | 文本字段，参与检索并存储。 |
| `tags` | 字符串多值字段，支持过滤和加权。 |
| `kind`、`status` | 字符串字段，支持过滤。 |
| `applies_to` | 文本/字符串字段，参与检索。 |
| `body` | 正文中去除 frontmatter 后的自然语言部分；分词后索引，不必存储原文。 |
| `code` | 从围栏代码块、行内代码、命令/标识符提取的文本，使用独立的代码友好 analyzer。 |
| `request_id` | 内部幂等键（可选），原始字符串字段，只用于 `note_create` 重试查找，不参与全文检索，也不进入结构化输出或搜索结果。它存在 frontmatter 中，因此按“`raw` 是完整原文”的契约，`note_read.raw` 会包含它；这是唯一的可见例外（见 7.3）。 |
| 日期字段 | `verified_at`、`review_after`、`expires_at` 等以 epoch-day 整数快速字段存储，供按日期范围过滤；输出时从笔记元数据取值。 |
| 信任字段 | `trust_effective`（对账时按 `trust` + 评审记录 + 正文摘要计算出的有效信任）、`trust_reviewed_by`、`trust_reviewed_at`、`trust_review_basis` 等，用于默认过滤和结果展示；最终读取时按源文件重新校验。 |
| 核实信息 | `verified_by`、`verification_basis` 存储用于展示；不作为检索过滤条件。 |
| 链接与块 | 对账时解析出的出链（类型：标准链接/wikilink/块引用/嵌入/标题引用，原始目标、解析到的笔记/块、是否成功）、块 ID 与标题锚点；以结构化派生字段保存（或保存在由索引重建的独立图谱缓存中），用于反向链接、图谱和 doctor；不是权威数据，源文件始终优先。 |

检索设计要点：

- **中英文混合**：中文分词暂时使用 `tantivy-jieba`（0.21.x，配合 Tantivy 0.27.x；两者依赖的 `tantivy-tokenizer-api` 0.7 已对齐），索引与查询使用同一 analyzer；英文/数字按常规分词并小写化。可选领域词典属于后续调优，不在前期展开。
- **代码和错误码**：单独 `code` 字段，避免被中文分词器切坏；前期先用代码友好的基础 analyzer（保留命令、标识符、错误码的可召回性），更细的 analyzer 选型（标点拆分、n-gram 等）留到开发完成后的检索调优阶段，不在前期过早优化。
- **字段加权**：title / aliases / tags 高于 summary，summary 高于 body；权重先给初始值，后续调优阶段再调整，不阻塞功能开发。
- **查询构造**：由结构化输入构造布尔查询，不把 AI 给的原始文本直接当 Tantivy QueryParser 语法执行，避免语法错误和查询注入。
- **默认排序**：BM25 相关性，加上较小的时效性调整（待复核/未核实轻微降权）。过期、非活跃与未信任通过过滤处理，不参与默认主结果；数量在 `omitted` 中报告。显式查询未信任笔记（评审）时带明显警告，不把它们与可信笔记混成同一可信等级。
- **MVP 不做 embedding**。理由：需要模型、运行成本、版本化重嵌入和更大的缓存，且在按需运行前提下难以保持新鲜；对个人知识库的已知主题检索，调好的 BM25 通常已足够。若以后需要语义召回，可作为可选、可丢弃的第二索引，以 `revision` 为键，不影响本文的真源与一致性模型。

### 6.3 缓存布局与版本

```text
<cache-root>/<vault-key>/<index-format-version>/
  CURRENT                     # 原子替换的文本指针，指向当前 generation
  gen-<id>/
    tantivy/                  # Tantivy 索引目录
    manifest.json             # 已索引文件快照：path -> {id, size, mtime_ns, revision}
```

- `vault-key` 由 vault 的规范真实路径派生（可混入初始化 UUID 作盐）；复制出的 vault 使用独立缓存，vault 移动位置后最多重建一次缓存。
- `index-format-version` 包含 schema/分词/缓存格式版本。版本变化时不原地迁移，而是在新目录构建新 generation，再原子切换 `CURRENT`；旧 generation 尽力清理，被其他进程占用时留待下次 GC。
- 重建或升级时，先在新 generation 中完整构建并落盘 Tantivy 索引与 manifest（flush/fsync），再把 `CURRENT` 经临时文件 → fsync → 原子替换 → 同步父目录切过去；旧 generation 只在新指针生效后清理。
- 删除整个 `<cache-root>/<vault-key>/` 安全。索引损坏、manifest 缺失、schema 不匹配都走“重建新 generation → 切换 → 清理旧 generation”。
- **跨进程锁不放在缓存目录里。** 锁文件固定在 `<vault>/.note/locks/vault.lock`，这样删除缓存、切换 `--cache-dir` 都不会让两个进程锁到不同的文件；`.note/locks/` 是运行时状态，不参与扫描，不应备份或同步。加锁前先把 vault 根规范化为真实路径。进程内再为每个 vault 加一个 Mutex，因为某些平台的咨询锁不保证同一进程的多个线程互斥；OS 文件锁只负责跨进程。
- 缓存目录只保存在本机；如果以后支持多设备，各设备各自建索引。

### 6.4 写入路径

所有通过 `note` 写入的操作（MCP、GUI、CLI）走同一条路径：

1. 获取 vault 级锁：先取进程内 Mutex，再取 `<vault>/.note/locks/vault.lock` 的跨进程咨询锁（建议 `fs4`；短临界区，带超时，超时返回 `BUSY`）。若这是针对已有笔记的 MCP 写操作，按 7.5 校验任务级租约：他人持有未过期租约且调用方没有有效 `lease_token` 时返回 `LEASE_HELD`；带 token 时校验归属、有效期与 fencing token。
2. 更新时读取当前文件字节，计算 `revision = BLAKE3(完整文件字节)`，与调用方给的 `expected_revision` 比较；不一致立即返回 `REVISION_CONFLICT`，并附当前 revision，不写任何东西。创建时若目标路径已存在则失败。
3. 生成新内容：合并元数据/正文，写入系统字段，校验 frontmatter 和字段约束；保留未知字段。若正文发生变化，把 `trust` 置回 `untrusted` 并清除信任评审字段（见 5.6）。
4. 在目标同目录写临时文件 → `sync_all`/fsync → 用平台原子替换原语覆盖目标文件 → 尽量同步父目录。Unix 用 `rename` 后尝试 fsync 父目录（失败不反悔已提交的替换，只作为 best-effort）；Windows 用带 `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH` 的 `MoveFileExW`，不能用假设已持久化的 `std::fs::rename`。**到这里，源数据提交完成。** M1–M2 已用调试构建的进程中止故障注入测试覆盖临时文件创建/半写/fsync/替换前、替换后、删除 pending/unlink 后、索引 commit 后/manifest 前、generation 切换前等落盘边界（见 §6.8、§11.1）；这些模拟验证应用层的提交顺序与恢复，不等同于物理断电/硬件掉电测试，也不改变 Unix 目录 fsync 的 best-effort 语义。
5. 在仍持有锁的情况下尝试增量更新索引：对变更文档先 delete-term 再 add，Tantivy commit（确认 commit 返回时已持久化；用选定版本做崩溃测试，必要时显式同步索引目录），再原子更新 manifest。若索引更新失败，不回滚 Markdown；返回成功并带 `index_deferred: true` 警告，由下一次搜索对账修复。
6. 释放锁。

顺序必须是 **Markdown 先提交，索引后提交**。索引永远不能领先于源文件。

锁只在一次短提交期间持有，**不会从 `note_read` 一直握到 AI 思考结束**；否则一个慢模型就会堵住所有人。写不同笔记也在这把锁下短暂排队，但彼此没有内容级冲突，各自按 revision 校验。读与提交之间的并发窗口由 `expected_revision` 负责：提交时在锁内重新计算当前 revision，不匹配就拒绝。

归档、直接删除与重命名/移动：

- **归档不是删除**：给笔记设 `status: archived` 后文件仍留在库中，默认搜索不返回，但可用 `include_inactive` 查看；这是可选的归档知识状态，不额外复制文件，也不是回收站。归档的笔记以后仍可直接删除。
- **删除就是直接删除，没有回收站/软删除**：MCP `note_delete(id, expected_revision, idempotency_key, lease_token?)` 在锁内校验 revision、租约和幂等键，直接删除笔记文件，随后删除索引文档（delete-term）并更新 manifest。不移动到 `.note/trash/`，不保留可恢复副本，也不提供恢复工具。响应丢失后同一 `idempotency_key` 重试按成功处理；服务端在 `.note/idempotency/deletes.json` 保留不包含正文的最小删除记录用于幂等。实现采用 pending→unlink→completed 两阶段：若上次在落 pending 后崩溃，重试在删除文件前仍重新校验租约与调用方 revision；租约/文件已变则返回 `LEASE_LOST` 或 `REVISION_CONFLICT`。若删除 Markdown 后索引更新失败，下一次对账会因路径不存在清理索引。
- **删除是 AI 行为规则，不是系统门禁**：工具说明要求 AI 只有在用户明确表达删除该笔记的同意后才调用 `note_delete`，并先说明不可逆后果。`note` 无法验证聊天中的“用户同意”，不提供审批令牌或系统强制审批，也不能把删除当作抵抗提示注入的安全边界；系统仍强制 revision、租约、幂等、路径和写入安全。删除只清当前文件，不会抹掉 Git 历史、云盘旧版本、备份/同步副本或磁盘残留；若 AI 拥有同账户终端权限，也能绕过工具边界直接删文件。没有内置撤销，恢复只能依赖外部备份。
- **重命名/移动**：AI 通过 MCP `note_move(id, expected_revision, new_path, update_backlinks=true, lease_token?)` 执行，GUI/CLI 也可执行。`new_path` 必须是 vault 内相对 `.md` 路径；校验源、目标、冲突与平台路径规则（大小写、Unicode 规范化），目标已存在返回 `TARGET_EXISTS`。保留稳定 `id` 与文件字节（`revision` 不变），在 vault 锁内原子移动笔记文件并更新索引与 manifest；若笔记已在目标路径且 `id`/revision 一致，重试按成功处理。
  - **入站链接更新不是事务性的**：移动完成后，服务端尽力扫描其他笔记中指向旧路径/标题/块的链接（标准相对链接、`[[wikilink]]`、块引用、嵌入）并逐篇改写，逐篇校验当前 revision、原子写入；可能全部成功、部分成功或失败，响应必须如实返回 `backlinks.updated`、`backlinks.failed` 等结果。失败的链接更新不回滚移动，由 `doctor` 检查断链/残留；不能承诺多篇笔记全部回滚。
  - **范围**：本轮只承诺移动笔记文件，不默认连带移动附件、资源文件或整个目录；笔记中的相对附件路径可能因移动失效，由 `doctor` 报告。租约按 `id` 关联，移动不会丢失租约；人工移动/接管仍使旧 AI token 失效。

**外部编辑器的限制要诚实说明**：VS Code、Obsidian、记事本等不会遵守 `note` 的锁和 revision 协议。如果人在外部编辑器修改同一篇笔记的同时，GUI 或 AI 也在保存，仍可能出现后写覆盖先写。`note` 能做的是：检测变化、保存前校验 revision、GUI 在脏缓冲区时显示冲突、尽量缩小竞争窗口；不能保证阻止所有外部竞争。文档和 GUI 提示应建议“同一篇笔记不要同时在两个地方改”。

### 6.5 对账（reconcile）：人改文件后索引如何追上

对账是对“磁盘上的 Markdown”和“缓存里的 manifest + 索引”做增量同步。它在持有 vault 锁时执行：

1. 枚举 vault 内所有参与索引的 `.md`（跳过隐藏目录、`.note/`、模板、忽略规则；不跟随指向 vault 外的符号链接）。
2. 对每个路径 `stat`，与 manifest 比较：
   - 路径没变且 `size`、`mtime_ns` 一致：快速跳过读取；
   - 新增或 stat 变化：读取字节，计算 BLAKE3；若 revision 与 manifest 相同（只是 touch/复制时间变化），只更新 manifest 的 stat；
   - revision 不同：解析 frontmatter、正文、出链（标准链接/wikilink/块引用/嵌入/标题引用）、块 ID 与标题锚点，标记为待 upsert；解析失败的按未纳管/尽力索引策略处理，不让一篇坏文件阻塞整批。
3. manifest 中存在但磁盘上已不存在的路径：标记为待 delete。
4. 若既没有索引变更也没有 manifest 变更，直接返回。若有索引变更：在同一个 Tantivy 提交里对所有待 upsert 路径**先 delete-term 再 add**，对待删除路径执行 delete-term；`commit` 并确认提交已持久化。然后写 manifest：临时文件 → fsync → 原子替换 → 同步父目录。若只有 stat 变化而没有索引变更，也必须在最后原子写回 manifest（无需提交索引）。**先提交索引，再写 manifest**：中途崩溃时最坏只是下次重复应用同一批变更（幂等）。
5. 释放锁。

补充规则：

- 外部编辑器若正在非原子地写文件，对账可能短暂读到半成品；下一次对账会因 revision 变化而修正。解析失败只影响该文件的索引表现，不阻塞其他文件，也不等于删除源文件。
- **同路径 upsert 必须先 delete 后 add**。Tantivy 的 add 不会覆盖已有文档；只 add 不 delete 会让同一路径出现多篇命中。
- 文件名/路径变化：旧路径删除、新路径添加；如果新文件带着相同 `id`，可以识别为同一逻辑笔记的移动。索引始终以路径为主键，所以不会出现“旧路径还在”的幽灵结果。
- 重复 `id`：两篇都保留在索引中，但按 `id` 读取/更新返回 `AMBIGUOUS_ID`；doctor 列出冲突。绝不静默选一篇。
- **链接解析依赖目标集合**：新增/删除/移动目标笔记，或标题/别名/块 ID 改变时，即使来源笔记 revision 未变，也要重算受影响的出边解析结果与图谱（可全量重建派生图谱，个人库成本低）。否则新建目标后旧断链不会自动连上。反向链接/图谱派生失败不影响全文搜索，doctor 可报告并重建。
- 索引不负责发现“内容相同的重复笔记”；MVP 不做去重/语义合并，也不提供清理套件。
- 快速路径依赖文件系统时间戳和大小。如果某个同步工具刻意保留 mtime 且大小恰好不变，极端情况下可能漏检；提供严格全量哈希校验（`note doctor --check` / 全量重建），并在 GUI 提供“重建索引”。这是可接受的工程折中，文档和测试都要明确。

### 6.6 搜索路径

1. 获取 vault 锁，执行第 6.5 节的对账（若缓存不存在/版本不符/损坏，则先重建 generation），释放锁。
2. 打开或重新加载当前 generation 的 Tantivy reader。
3. 用 `today` 和信任状态构造默认过滤条件（`active`、未过期、有效 `trusted`）和查询；`include_expired`、`include_inactive`、`include_untrusted` 分别放宽对应过滤。另做计数查询统计被省略的 `omitted_expired`、`omitted_inactive`、`omitted_untrusted`，不让它们静默消失。
4. 对命中项读取 Markdown 源生成展示片段（若需要），按源文件重新校验时效与信任摘要，返回元数据、revision、时效状态、信任状态和警告。

说明：

- 这里的一致性只指**索引候选集的快照**。释放锁后读取源文件生成片段和最终元数据时，源文件可能已被更新；片段、时效状态和信任状态可能比候选快照新。应用层应按读到的源文件重新计算时效与有效信任，若发现已变为 excluded（expired/inactive/untrusted），从主结果剔除并在 warnings 中说明；下一次搜索会按新快照准确重算 `omitted` 计数。不把搜索说成跨查询的强一致视图。
- `omitted_expired` / `omitted_inactive` / `omitted_untrusted` 的定义：与主查询相同的文本、标签、`kind` 条件，**只放宽对应一项过滤、其余默认过滤保留**时，索引快照中多出来的匹配文档数量。每项都是匹配集合的计数，不受 `limit` 影响；三项可能重叠，不应相加当作总数，也不是全库过期/未信任总数。
- Tantivy 同一时间只允许一个 `IndexWriter`。因此任何进程都**只在一批对账/更新期间创建并持有 writer，提交后立即释放**；不在整个 MCP 会话或 GUI 生命周期里长期持有 writer。Tantivy 自己的 writer 锁是第二道保险，vault 级锁负责协调“改文件 + 改索引 + manifest”的整个临界区。
- 长驻的 MCP 进程可以缓存 `IndexReader`，每次对账后 reload；generation 切换时重新打开。索引写入失败或缓存只读时，读取源文件仍可用，搜索返回可操作的错误或降级提示，不返回假装最新的旧结果。
- 读取单篇笔记按路径时直接读源文件，不依赖索引；按 `id` 读取需要解析索引/对账来定位，除非将来在缓存中维护 id 映射。按 `id` 读取可能触发缓存对账或重建，但不修改源文件。

### 6.7 不同修改方式下的行为

| 谁改了文件 | 何时被 `note` 发现 | 索引何时更新 | 冲突/界面处理 |
|---|---|---|---|
| GUI 保存 | 保存请求本身 | 源文件提交后立即尝试同步；失败则下次对账修复 | 保存带旧 revision 时返回冲突，显示“磁盘已变化”，不覆盖 |
| 外部编辑器（GUI 开着） | 文件监听事件 + 对账 | GUI 触发对账 | 当前笔记未修改则自动重载；编辑器有未保存内容则显示冲突，不自动替换 |
| 外部编辑器（没有任何 note 进程） | 下一次 MCP/CLI 搜索前的对账；按路径读取直接读文件 | 同上 | 无需常驻监听；读取 `id` 时先对账定位 |
| AI 通过 MCP 写入 | 写入请求本身 | 源文件提交后同步 | 其他 GUI 通过文件监听看到变化；脏缓冲区显示冲突 |
| AI 更新了人刚改过的笔记 | 更新请求校验 revision | 不写入 | 返回 `REVISION_CONFLICT` + 当前 revision，AI 应重新读取合并 |
| 外部删除/改名 | 下一次对账 | 删除旧路径文档；新路径新增 | GUI 刷新列表；doctor 报告断链；历史无法从缓存恢复，提醒用户用外部备份 |

文件监听（`notify`）只是 GUI 的体验优化和 MCP 的可选预热手段；**正确性来自每次搜索/操作前的对账**。监听丢事件、进程不在、网络盘不支持通知，都不会导致长期错误索引。

### 6.8 崩溃与故障恢复

| 故障点 | 结果 | 恢复 |
|---|---|---|
| 写 Markdown 的临时文件时进程中止/模拟掉电 | 源文件保持上一个完整提交版本，`.note-tmp-*.tmp` 残留（空/半写/已 fsync） | 新进程第一次持锁操作清理孤儿临时文件（不跟随链接、跳过隐藏目录但含 `.note`），源文件仍可读；之后正常更新成功 |
| 替换后、索引提交前进程中止 | 源文件已是完整新版本；若模拟 rename 丢失则为完整旧版本，索引可能较新 | 下次对账以 Markdown 为准：新版本则失效旧信任并更新索引；旧版本则把索引收敛回旧版本 |
| 索引 commit 后、manifest 写入前中止 | Tantivy 已含新文档，graph/manifest 旧 | 下次对账按旧 manifest 重复 delete-term/add（幂等）并写 graph/manifest；旧词条不再命中 |
| 重建 generation 写完后、切换 CURRENT 前中止 | CURRENT 仍指向旧 generation，新 generation 成为孤儿 | 旧缓存继续可用；下一次成功对账/重建后清理不被 CURRENT 引用的旧 generation |
| 删除 pending 已落盘、unlink 前中止 | 笔记文件仍在，幂等日志为 pending | 重试同一 key 重新校验租约/revision 后完成删除；索引随后对账清理 |
| unlink 后、completed 落盘前中止 | 笔记文件已删，幂等日志仍 pending | 重试识别文件不存在，幂等完成日志并返回成功；索引对账移除 |
| manifest 写一半崩溃 | 临时文件未替换，旧 manifest 有效 | 清理临时文件后重试/重建 |
| 索引文件损坏/缺失/格式升级 | 缓存不可用，源文件不受影响 | 重建新 generation，原子切换 CURRENT |
| 索引更新时磁盘满/无权限 | Markdown 已保存 | 返回成功 + `index_deferred` 警告；后续对账/重建 |
| 锁等待超时 | 本次操作失败，无部分写入 | 返回 `BUSY`，调用方可重试 |

**掉电/崩溃模拟方法与边界**：调试/测试构建（`debug_assertions`）提供仅由环境变量 `NOTE_TEST_FAULT` 激活的故障注入点，可在上述边界强制 `abort` 子进程（不执行清理/析构，等价于突然掉电）、注入原子替换 I/O 失败；`note-cli/tests/crash_recovery.rs` 用真实 `note` 子进程逐点验证，再用新进程恢复。release 构建不包含这些注入钩子。模拟还通过“先正常写入新 Markdown+索引，再恢复旧 Markdown 字节模拟目录项 rename 在掉电后丢失，而缓存已持久化”的模型覆盖跨文件系统排序差异；这验证应用层恢复策略，不证明真实硬件/OS 在任意掉电时刻的盘上状态，也不替代真实断电测试。

---

## 7. MCP 接口设计

### 7.1 传输与启用方式

MCP 有 **stdio** 与 **Streamable HTTP** 两个入口。**两者默认都关闭**，用户必须在桌面应用“设置 → MCP”中手动开启（或通过等价的配置命令）；两者可同时开启、同时使用：stdio 偏向本地，HTTP 偏向远程，共享同一 vault、锁与 `note-core`，不会各自维护一套数据。

**stdio（本地路径）**

- 开启：在桌面设置打开“本地 stdio MCP”（配置项如 `mcp.stdio.enabled`，默认 `false`）；关闭时 `note mcp` 返回明确错误，不静默提供服务。
- 使用：开启后由本地 AI 客户端按会话启动 `note mcp --vault <path>`；桌面应用不需要保持运行。客户端关闭后进程退出，不留后台。
- 通过 stdin/stdout 交换 MCP 消息；stdout 只承载 JSON-RPC，日志写 stderr。
- AI 客户端配置示例（路径按实际修改；Windows JSON 中反斜杠要转义）：

  ```json
  {
    "mcpServers": {
      "note": {
        "command": "note",
        "args": ["mcp", "--vault", "E:\\notes\\my-notes"]
      }
    }
  }
  ```

- `--vault` 也可以由环境变量 `NOTE_VAULT` 或用户配置提供；一个 stdio 实例对应一个 vault。多个 vault 通过多个 MCP server 条目暴露。
- 写权限：stdio 开启后默认 `read-write`；可在设置中收紧为 `create-only` 或 `read-only`（见 7.2 的工具范围）。note 不做逐次弹窗确认，交互确认由 AI 客户端/用户规则负责。

**Streamable HTTP（远程路径，由桌面应用托管）**

- 开启：在桌面设置中打开“HTTP MCP”（默认 `false`），设置监听地址、端口、访问令牌，以及是否允许 HTTP 写入。**HTTP 默认只读**；需要远程写入时必须再显式打开写权限。监听地址、端口、令牌等属于本机桌面应用配置/系统凭据存储，不写入随 vault 同步的文件。
- 托管：由桌面应用内的 HTTP 服务提供，不再单独启动 `note mcp --http` 前台进程。开启 HTTP 后，关闭窗口只是隐藏到系统托盘（或按巡检/自启/托盘配置驻留），应用在后台继续服务；托盘显示 HTTP 状态，可打开窗口、复制连接信息、切换/停止或退出。显式退出应用或关闭 HTTP 开关即停止服务。
- HTTP 服务对应当前桌面应用打开的 vault；切换 vault 时停止旧服务并按需重新开启，不能让旧 vault 的端点继续服务。
- 访问控制：必须校验 `Authorization: Bearer <token>`；令牌在桌面设置中生成、查看/复制、轮换。默认只绑定 loopback；远程/局域网访问必须由用户显式选择监听地址并配置 TLS（或置于可信 TLS 反向代理后），不默认对公网开放。
- 与 stdio 共用工具定义、应用服务和 vault 锁；两者可同时连接，写入仍按 revision/租约/锁协调。

**协作范围**：只协调**同一台机器、同一个物理 vault** 上的桌面应用、stdio MCP、CLI 进程；不承诺多设备同时写、跨机锁或自动合并。复制/搬移 vault 造成的重复 ID、冲突副本只检测并提示，不等于同步冲突已解决。

**M4 实施说明（2026-12-18）**：HTTP 已在 `note-mcp::http` 落地为无状态 Streamable HTTP 子集：单端点 `POST /mcp`，请求返回 JSON，通知/响应返回 `202`；不签发 `Mcp-Session-Id`、不提供 GET SSE 服务器主动流或 DELETE 会话终止（GET/DELETE 返回 `405 + Allow: POST`），请求体上限 2 MiB。Bearer token 必需且常量时间比较；默认只读、写权限另行显式开启；默认绑定回环，非 loopback 需 PEM TLS 或显式 `allow_remote_without_tls=true`（可信 TLS 反向代理后）；实际正向非 loopback 监听未在自动化测试中暴露网卡。桌面设置/运行时由内部 crate `note-runtime` 提供，详见 [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) §5。

### 7.2 工具清单

| 工具 | 作用 | 主要输入 | 行为与返回 |
|---|---|---|---|
| `note_search` | 按自然语言/关键词检索 | `query`；可选 `tags`（AND）、`kind`、`include_expired=false`、`include_inactive=false`、`include_untrusted=false`、`limit=8` | 先对账再检索。返回命中列表：`id`、`path`、`title`、`summary`/片段、`kind`、`tags`、`applies_to`、时效状态与日期、信任状态、核实者类型、分数；另返回 `omitted_expired`、`omitted_inactive`、`omitted_untrusted` 匹配集计数（不受 `limit` 影响）。 |
| `note_read` | 读取一篇笔记 | `id`，或 vault 内相对 `.md` 路径 `path` | 返回 `raw`（完整原文，含 frontmatter，因此也含内部 `request_id`）、`body`（不含 frontmatter 的正文）、解析后的元数据、`revision`、派生时效状态、信任状态、核实者类型与依据、警告、替代笔记指针。不修改源文件；按 `id` 读取可能触发缓存对账/重建。 |
| `note_create` | 新建笔记 | `title`、`body`（正文 Markdown，不含 frontmatter）；可选 `summary`、`kind`、`tags`、`aliases`、`applies_to`、`sources`、`verified`（默认 **false**）、`verification_basis`、`idempotency_key`；仅 `verified=true` 时可用 `review_policy` 或 `review_after`（互斥）、`expires_at` | 服务端分配 `id`、路径、时间戳和系统字段；原子写入并尝试更新索引。默认未核实、未信任；`verified=true` 时写 `verified_at=today`、`verified_by=ai`，按显式日期或策略计算 `review_after`（两者互斥），都未传则用 vault 默认策略。返回 `id`、`path`、新的 `revision`、时效状态和信任状态。 |
| `note_update` | 修改已有笔记 | `id`、`expected_revision`；可选修改 `title`、`body`、`append`、`summary`、`kind`、`tags`、`aliases`、`applies_to`、`sources`、`review_after`、`expires_at`、`status`、`superseded_by`；可选 `lease_token` | 只改传入的字段；`updated_at` 更新；`verified_at` 不变。`body` 为整篇正文替换；`append` 为在锁内把一段 Markdown 追加到当前正文末尾，二者互斥。正文变化会清除信任评审并回到 `untrusted`。`review_after`/`expires_at` 只在显式传入时修改，传 `null` 清空。返回新的 `revision`、元数据、时效与信任状态；revision 不匹配返回冲突。 |
| `note_verify` | 显式标记“已核实”（人工或 AI） | `id`、`expected_revision`；可选 `verification_basis`、`review_policy` 或 `review_after`（互斥）、`expires_at`、`lease_token` | 把 `verified_at` 设为 `today`、`verified_by=ai`，更新 `updated_at`，保存 `verification_basis`，并计算新的 `review_after`（显式日期或显式策略二选一，都未传则用 vault 默认策略；`review_policy=none` 或 `review_after=null` 清除）。不重写正文，不改变信任。若 `expires_at` 已过期必须同时更新或传 `null` 清空。返回新的 `revision`、时效状态和核实信息。 |
| `note_trust` | 评审并设置信任状态（人工或 AI） | `id`、`expected_revision`、`trusted`（bool）、`basis`（提升为 trusted 时必填）；可选 `lease_token` | 在锁内记录评审者类型（MCP 为 `ai`，GUI/CLI 为 `human`）、时间、依据和当前正文摘要；`trusted=false` 清除评审并设为未信任。AI 可自主提升/降级，不需要人工批准。返回新的 `revision` 和有效信任状态。 |
| `note_move` | 重命名/移动笔记文件（不移动附件或目录） | `id`、`expected_revision`、`new_path`（vault 内相对 `.md` 路径）；可选 `update_backlinks=true`、`lease_token` | 锁内校验 revision、租约、源/目标路径、冲突和平台路径规则，保留 `id` 与 revision，原子移动文件并更新索引/manifest；已在目标路径且 revision 一致时按成功处理。随后尽力重写所有入站链接（标准相对链接、wikilink、块引用、嵌入），逐篇报告 `backlinks.updated`/`failed`，非事务、不回滚，由 doctor 检查；不移动附件/目录。返回 `id`、旧/新 `path`、revision、链接更新结果。 |
| `note_delete` | 直接删除笔记（无回收站/软删除，不可恢复） | `id`、`expected_revision`、`idempotency_key`；可选 `lease_token` | 锁内校验 revision、租约和幂等键，直接删除笔记文件，随后删除索引文档并更新 manifest；不移动到回收站、不保留可恢复副本，不提供恢复。这是 AI 行为规则：须在用户明确同意后调用，`note` 无法验证对话同意，不提供审批令牌或系统门禁。同一 `idempotency_key` 重试按成功处理（可保留不含正文的最小删除记录）。返回 `id`、`deleted=true`、revision/最小删除记录。 |
| `note_lease` | 任务级租约（可选，见 7.5） | `action`（`acquire` / `renew` / `release`）、`id`；`renew`/`release` 需 `lease_token`，`acquire` 可带 `ttl_seconds` | `acquire` 返回 `lease_token` 和 `expires_at`；已有未过期租约属于他人时返回 `LEASE_HELD`。`renew` 延长 TTL，`release` 主动释放。租约只协调同机 MCP 写者，不占 OS 文件锁。 |

不提供的工具（MVP）：回收站/软删除与恢复、人工审批/审批令牌流程、任意路径写入、直接改系统字段、批量覆盖、附件或整个目录的移动。AI 的“写”限定在 `note_create` / `note_update` / `note_verify` / `note_trust` / `note_move` / `note_delete`（直接删除）以及可选租约 `note_lease` 这些受控路径内。

### 7.3 工具语义细则

- **先搜索再创建（行为规范）**：工具描述和 Server instructions 要求 AI 新建前先搜索是否已有同主题笔记，优先更新已有笔记，确实需要新笔记时再创建。这是给模型的指导，不是系统能强制验证的约束。
- **只改明确的字段**：`note_update` 省略的字段不变；不要用“整篇覆盖”绕过 revision 检查。`body` 只放不含 frontmatter 的正文（用 `note_read` 返回的 `body`，不是 `raw`）。需要整篇改写时，先 `note_read` 拿到当前 `body` 和 revision，再提交新正文；只追加时用 `append`，仍需当前 revision。
- **优先增量，再考虑整篇替换**：只补充内容时用 `note_update.append`（服务端在锁内追加到当前正文末尾，`append` 与 `body` 互斥）；改标签、状态等用字段级更新。只有确实要改正文多处时才提交整篇 `body`，并先 `note_read` 获取最新版本。MVP 暂不提供自动三方合并或“唯一文本替换”操作，后续需要时再加。
- **冲突后先重读再合并**：`expected_revision` 只证明提交基于该版本，不证明保留了别人刚写的内容。收到 `REVISION_CONFLICT` 后必须重新 `note_read`，把自己的修改意图重新应用到最新版本，再以新 revision 提交；不要把旧全文只换一个新 revision 重发。双方改动重叠时停止并向用户报告差异，自动重试最多 2–3 次；`BUSY` 时退避重试。
- **响应丢失后的重试**：`note_update`/`note_verify` 不单独持久化请求 ID，而是靠 revision 冲突 + 重读内容判断是否已生效：若冲突但重读发现自己的修改已经生效，可按成功处理，不要重复追加。`note_create` 没有自然的冲突对象，所以用 `idempotency_key` 防止重复创建。
- **多笔记操作不是事务**：例如先新建替代笔记，再给旧笔记设置 `superseded_by`，这是两次提交。第二步失败时，重试前先读取旧笔记和目标状态，避免重复创建新笔记或重复追加；不要假设两篇文件能原子更新。
- **可空字段**：`note_update` 中 `review_after`、`expires_at`、`superseded_by` 等可空字段传 `null` 表示清空，省略表示保持不变。系统字段仍不可通过 `note_update` 修改。
- **创建幂等**：`note_create` 接受可选 `idempotency_key`。服务端把键记录在笔记的内部字段（如 `request_id`）并作为索引内部字段用于查找；同一键重试时返回已有笔记（含当前 revision），不重复创建。`request_id` 不出现在结构化输出或搜索结果中，但会随 `note_read.raw` 的完整原文返回（见 6.2/7.2）。调用方没有传键时，应在响应丢失后先搜索同主题笔记再决定是否重试。
- **AI 自主决策**：AI 可自主决定创建、更新、核实、设置 `status`/`superseded_by`、信任评审、重命名/移动，不需要逐篇人工批准；系统不校验“用户是否明确要求”。删除须遵守下面的行为规则（用户明确同意）。工具说明建议 AI 在有合理理由时操作并写明依据。AI 的自主性不包括绕过 revision、租约、路径、原子写入或幂等约束。
- **移动语义**：`note_move` 只移动笔记文件，保留 `id` 与文件字节；目标路径冲突返回 `TARGET_EXISTS`。入站链接（标准相对链接、wikilink、块引用、嵌入）重写在多篇其他笔记上尽力执行、不是事务，部分失败不回滚移动，结果必须如实返回并由 doctor 检查；不默认移动附件或目录。
- **直接删除是行为规则，不是系统门禁**：`note_delete` 直接删除笔记，没有回收站或软删除；只有用户明确表达删除该笔记的同意后，AI 才可调用，并应先说明不可逆后果。`note` 无法验证聊天中的同意，不提供“审批令牌”或系统强制审批，也不能把删除当作抵抗提示注入的安全边界；系统只强制 revision、租约、幂等、路径与写入安全。
- **替代关系校验**：`superseded_by` 不能指向自身；设置时目标笔记必须存在，且沿 `superseded_by` 链不能成环。外部编辑造成的悬空引用/环由 doctor 报告，读取仍可显示；通过 MCP/GUI 写入时不新增这类问题。
- **重复 ID / 路径**：返回明确错误，不猜测。
- **结构化 + 文本双输出**：MCP 返回结构化的 `structuredContent` 供程序使用，同时给文本摘要；`note_read` 的文本部分包含时效/信任警告和核实者类型（如“AI 已核实”），确保只读文本的模型也能看到。
- **错误码**（稳定、可操作）：`NOT_FOUND`、`AMBIGUOUS_ID`、`REVISION_CONFLICT`（附 `current_revision` 和“请重新读取后合并”提示）、`INVALID_INPUT`、`PATH_OUTSIDE_VAULT`、`TARGET_EXISTS`、`BUSY`、`LEASE_HELD`（他人持有有效租约）、`LEASE_LOST`（token 过期/被接管/fencing 失效）、`INDEX_UNAVAILABLE`、`READ_ONLY`。不把内部堆栈返回给模型。
- **索引降级**：写 Markdown 成功但索引未更新时，写工具仍返回成功，并在 `warnings` 中说明；下一次搜索前对账会修复。若索引损坏到无法搜索，`note_search` 返回明确错误并提示重建，不用过期结果冒充最新。

### 7.4 AI 使用规则（随 MCP 一起提供）

MCP Server 的 `instructions` 和工具描述应包含以下规则；若客户端不展示 `instructions`，把同样内容加到客户端的全局指令/AGENTS.md：

```text
- 处理技术任务、选型或排障前，先调用 note 的 note_search 检索个人知识库；优先于从零搜索网页。
- 使用笔记前先看时效和信任信息：默认结果只含有效 trusted 笔记；review_due / unverified 要谨慎并说明不确定性；expired / inactive / untrusted 默认不出现，显式查询仅用于评审，未核实前不要当作已确认事实。
- 用户说“总结一下本次开发/记录一下”时，把可复用结论写入 note，而不是只停留在聊天里。写前先搜索是否已有相关笔记，优先更新。
- 可自主创建、更新、核实、设置 status/superseded_by、信任评审和重命名/移动，不需要逐篇请求人工批准；但应在理由充分时操作并写明依据，且不能绕过 revision、租约或覆盖别人刚写的内容。
- note_create 默认 verified=false、trust=untrusted；只有内容确实来自本次实测/查证时才传 verified=true 并填写 verification_basis。只有实际评审后才用 note_trust 提升为 trusted 并填写 basis；核实和信任记录的是 AI 的判断，不是人工认证。
- 冲突后重新 note_read，把修改意图重放到最新版本，再带新 revision 提交；不要把旧全文只换 revision 重发。长任务可先 note_lease 认领；人工接管后旧 token 失效，不要继续写入。
- 可用 note_move 重命名/移动笔记（带 expected_revision，保留 id；入站链接更新非事务，部分失败要如实报告；不默认移动附件或目录）。note_delete 是直接删除，没有回收站或撤销；只有用户明确表达删除该笔记的同意后，才可调用（需 expected_revision 与 idempotency_key），并先说明不可逆后果；note 无法验证对话中的同意，这是 AI 必须遵守的行为规则，不是系统门禁。需要保留但不再使用时优先用 deprecated / archived / superseded_by 表达。
```

工具名和描述本身也要足够自解释，因为部分客户端只给模型看工具 schema，不展示 Server instructions。

### 7.5 任务级租约（可选，补充乐观并发）

默认不认领：读 → 生成 → 带 `expected_revision` 提交；冲突后重读、重放修改意图并有限重试。只有 agent 预计会**长时间反复编辑同一篇笔记**时，才用 `note_lease` 认领，减少多人反复冲突和返工。

- **获取**：`note_lease(action=acquire, id, ttl_seconds?)` 在 vault 锁内检查该笔记当前是否有未过期租约。没有或已过期则创建新租约，返回不透明 `lease_token`（含递增的 fencing 值）和 `expires_at`；由其他 AI 持有时返回 `LEASE_HELD`（附到期时间）。TTL 默认值可配置（例如 10 分钟）。
- **续期与释放**：`renew`/`release` 必须带当前 `lease_token`，在锁内执行。过期判断用注入的 `Clock` 惰性完成，不需要后台进程清理；租约记录存于 `<vault>/.note/leases/`（不在可删除的索引缓存里），进程崩溃后靠 TTL 自动失效，不需要人工解锁。
- **写入校验**：当某笔记存在未过期租约时，来自 MCP 的 `note_update`、`note_verify`、`note_trust`、`note_move`、`note_delete` 必须带匹配的 `lease_token`，否则返回 `LEASE_HELD`。带 token 的请求仍要在锁内校验租约归属、有效期和 `expected_revision`；任一失败都不写。租约过期、被释放或被人工接管后，旧 token 再写返回 `LEASE_LOST`，即使 revision 碰巧相同。旧持有者必须重读，重新取得租约或按普通乐观并发继续。
- **人工接管**：GUI 显示“AI 正在编辑（到期时间、持有者）”，`note_read` 可返回有效租约摘要（不含 token）。人工保存、点击“接管”、删除或重命名该笔记都会立即使租约失效，旧 AI token 随即失效。若租约记录文件本身暂时被占用而无法替换，写入者会写入独立的 `.note/leases/<id>.revoked` 失效标记；所有 token 校验先检查该标记，因此旧 token 仍返回 `LEASE_LOST`，响应中带警告；后续成功 `acquire` 会清除标记。若记录和标记**都**写入失败（如磁盘满、目录不可写），写入响应会明确给出“lease invalidation failed”警告提示重试接管；在该降级状态下旧 token 仍可能被接受，直到 `note lease takeover <id>` 成功清理（故障注入测试 2026-12-18 覆盖此行为）。租约不阻塞人工编辑、读取、搜索或其他笔记。
- **租约不是文件锁**：持有期间不长期占用操作系统锁或 vault 写锁；只在获取、续期、释放和实际提交时短暂取锁。租约只约束同一台机器上、使用同一 vault 的协作 MCP 写者；外部编辑器和跨机写入不受约束。
- **与 revision 的关系**：租约减少返工，但不替代 `expected_revision`；fencing token 额外防止已过期的持有者在恢复后凭旧 token 写入。

---

## 8. GUI 与人类编辑

### 8.1 形态

**纯 Rust 原生桌面应用 `note-desktop`**，不是 WebView、浏览器或本地 Web 页面：

- GUI 首选 **`eframe`/`egui` 0.38.x**（如实现中确认 `iced` 更合适可在纯 Rust 前提下替换）；窗口、所见即所得编辑器、反向链接面板、图谱、设置页、通知中心全部由 Rust 实现并直接调用 `note-core`，不使用 WebView、HTML/CSS/JS、Node 或本地 GUI HTTP 服务。不要求复用现成的富文本/图谱组件，缺少的能力由项目自行实现。
- 生命周期：用户启动后显示窗口。若 **HTTP MCP、后台巡检/通知、托盘驻留** 等任一后台能力开启，关闭窗口只是隐藏到系统托盘，应用在后台继续服务；全部关闭时关窗即退出。开启 **开机自启** 时，登录后应用隐藏启动到托盘并按配置运行巡检。托盘菜单提供打开窗口、查看 HTTP/巡检状态、暂停/继续通知、退出。显式退出会停止 HTTP、巡检调度和通知并结束进程。
- 后台巡检/通知由桌面应用内的调度器执行，**不是独立守护进程**：只有桌面应用在运行（手动启动、托盘驻留或开机自启）时才工作；用户退出应用后停止。巡检只读检查并发出通知，不修改 Markdown、不调用 AI 写笔记。stdio MCP 仍不依赖桌面应用运行。
- 调度按本机时区的墙钟时间计算；应用关闭/睡眠期间错过巡检时间时，下次启动或唤醒后最多补跑一次，不连续补发多次。巡检复用与 MCP 相同的对账、时效状态和 doctor 规则；同一批问题按去重键只通知一次，记录只存本机。
- 设置页管理：本地 stdio MCP 开关、远程 HTTP MCP 开关与参数、开机自启、后台巡检时间/频率与检查范围、系统通知/应用内通知开关、托盘/关窗行为。两个 MCP 开关默认都关闭；stdio 开关可保存在 vault 配置；HTTP 监听地址、端口、令牌与写权限属于本机桌面应用配置/系统凭据存储，不写入随 vault 同步的文件；开机自启与通知状态存本机配置。
- **选择纯 Rust GUI 的取舍**：不引入 WebView 内核，没有各平台 WebView 引擎的渲染与 API 差异，跨平台行为由同一套 Rust 绘制/布局代码控制；代价是所见即所得编辑、文本光标/选择、图谱布局、无障碍等都要自行实现，开发量大于借用现成 Web 编辑器。项目接受这部分自研成本，以换取技术栈统一和长期可控。

### 8.2 MVP 界面能力

- **笔记列表与过滤**：按标签、kind、状态、时效、信任筛选；全文搜索；按更新时间/创建时间排序；默认视图不混入未信任笔记，评审视图可显式查看并带警告。
- **所见即所得编辑器 + 源码模式**：默认所见即所得编辑，可一键切换到 Markdown 源码模式；支持标题、列表、任务列表、表格、代码块、引用、链接、wikilink、块 ID、块引用/嵌入等；不支持的语法以原始块显示并保留，不静默丢失。安全预览默认禁用或净化原始 HTML。
- **反向链接面板**：当前笔记的反向链接列表，显示来源笔记、来源块/标题、上下文和链接类型；块级引用显示在对应块旁；断链/歧义链接标红并可跳转 doctor。
- **完整链接图谱**：全库图谱与当前笔记邻域视图，节点为笔记、边为链接/嵌入，可筛选孤立笔记、断链、标签；布局偏好存本地 UI 配置，不写回笔记。
- **块引用与嵌入**：在块上创建/复制块 ID，输入 `[[` 自动补全笔记/标题/块；`![[笔记#^块]]` 或 `![[笔记]]` 在编辑器中只读嵌入显示并保留来源链接；检测嵌入环/缺失目标。
- **笔记操作**：新建、保存、重命名/移动（保留 `id`，提示入站链接更新可能部分失败）、直接删除（人工需二次确认；没有回收站/撤销，说明不可恢复）；归档用 `status: archived`，仍保留在库中。
- **元数据/时效面板**：编辑 tags、kind、applies_to、sources、review_after、expires_at、status、superseded_by；显示派生状态；明确的“标记已核实”按钮（可同时选择新的复核策略/日期、填写依据）；显示“人工已核实”或“AI 已核实”及依据，不能把 AI 核实显示成人工认证。
- **信任评审面板**：显示有效信任状态、评审者类型（AI/人工）、时间、依据和正文是否变化；提供“提升为可信 / 降为未信任”按钮，提升时必须填写评审依据。通过 GUI 评审记为 `human`；通过 MCP 评审记为 `ai`。
- **待处理/评审视图**：待复核、已过期、未核实、未信任、解析异常、重复 ID、断链、重复块 ID、歧义 wikilink、嵌入环、索引异常；这是时效与正确性复核的入口，不提供去重/合并/清理套件。
- **索引状态**：显示缓存 generation、最近对账时间、错误；提供“重建索引”（只影响缓存）。
- **冲突与租约处理**：保存冲突或文件监听发现外部修改时，给出“重新加载 / 查看差异 / 保留我的副本”等明确选择，绝不静默覆盖。AI 持有任务租约时显示“AI 正在编辑（到期时间）”；人工保存或点击“接管”可撤销租约并继续编辑，旧 AI token 随即失效。
- **MCP 设置页**：两个默认关闭的开关（本地 stdio、HTTP）；HTTP 监听地址/端口、令牌生成/复制/轮换、是否允许写入、当前连接状态；stdio 客户端配置片段一键复制；未开启时的状态说明。
- **后台巡检与通知设置**：开机自启开关（注册/取消系统自启动）；后台巡检开关、运行时间/频率（可设为每天固定时间或关闭）、检查范围（待复核/已过期、断链/重复块 ID/歧义 wikilink/嵌入环、索引健康等）、系统通知开关、最近运行时间与结果、立即运行、暂停/恢复通知。通知去重（同一批问题不重复轰炸）。
- **系统托盘与通知中心**：托盘图标/菜单显示运行状态，支持打开窗口、暂停/继续通知、退出；应用内通知中心列出巡检摘要与未读项，点击可跳到对应列表（待复核、断链、索引异常等）。系统通知默认只显示摘要/数量，是否显示笔记标题由用户配置，避免锁屏泄露敏感内容。
- **分享**：原始 Markdown 文件本身即可分享；GUI 预览页展示带时效、信任状态和核实者类型的阅读视图。单篇 HTML/PDF 导出可作为后续增强。

**M3 实施说明（2026-12-18）**：`note-desktop` 已实现 `eframe`/`egui 0.38.1` 原生应用、三栏视图、反向链接、全库/邻域图谱与块引用嵌入。默认 WYSIWYG 为**块级** MVP：未编辑顶层块逐字节保留，仅被编辑的块重序列化；点击块进入编辑态时行内 Markdown 源文本可见（非原位富文本光标编辑），非编辑态按样式自绘；原始 HTML/未知块按源文本显示/编辑、不执行；图片/附件只占位不加载；嵌入支持笔记/块/标题，不支持媒体；仅 HTML 导出（写入 `<vault>/exports/<净化标题>.html`，PDF 未实现）；系统通知点击跳转未接入，应用内通知可跳转；Windows 实机已验证真实窗口编辑/保存/退出确认/搜索/图谱/评审/设置/通知中心、原生托盘隐藏/恢复/暂停/退出、真实 Toast、自启注册/取消与模拟登录隐藏启动；Linux/macOS 原生桌面交互未人工验收。`--hidden` 除 `ViewportBuilder` 外还在首次 tick/render 对托盘可用且仍隐藏的窗口发送一次性 `ViewportCommand::Visible(false)`（托盘打开取消门控）；手动“立即运行巡检”改为非阻塞请求/调度线程事件回传。实际验证与已知边界见 [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) §3/§5/§7。架构中其余要求仍是目标口径，实施偏差以状态文档明确列出的边界为准。

### 8.3 编辑、冲突与索引刷新

1. 桌面应用打开笔记时取得源内容、解析后的编辑模型、块 ID/链接信息和 `revision`。
2. 保存时把 `expected_revision` 一并提交给 `note-core`，走第 6.4 节写入路径；冲突返回 409 类错误和当前 revision。人工保存不被 AI 租约阻塞；若存在有效 AI 租约，GUI 给出提示并在保存/接管时撤销租约，使旧 AI token 失效。
3. **WYSIWYG 以 Markdown 为真源**：所见即所得编辑在 Markdown AST 上操作并序列化回 Markdown，保存前仍走 revision 检查；源码模式可查看/编辑原文。实现上维护顶层块的原始 Markdown 片段映射：只有被编辑过的块重新序列化，未编辑块按原始片段拼回；未识别语法和 frontmatter 原样保留。序列化器用往返测试（Markdown → AST → Markdown）约束，不允许静默重排整篇正文。元数据面板保存只合并已改字段，不重写正文。
4. 桌面应用进程活着时监听 vault 变化（`notify` + 防抖），事件只触发刷新和增量对账：
   - 列表/当前笔记在未修改状态下自动重载；
   - 当前缓冲区有未保存改动时显示冲突提示，不自动替换内容；
   - 索引、反向链接和图谱更新在后台线程执行，不阻塞编辑器输入；保存后入站链接/块引用关系按新内容刷新。
5. 保存成功后，索引同步是“提交后尽力而为”；失败时 UI 显示“索引待更新”，下次搜索或重建会修复。关闭桌面应用（未开启 HTTP 时）不需要等待索引完全追平。

### 8.4 GUI 的安全边界

- 纯 Rust 原生 UI 不包含 WebView/HTML/JS 引擎，因此没有浏览器 XSS/CSP 面；仍把 Markdown 当不可信展示数据：原始 HTML 不执行（默认转义/过滤），外部链接点击后才用系统默认浏览器打开，不自动加载远程图片/字体/iframe。
- 附件只允许读取 vault 的 `assets/` 或配置允许的目录；禁止 `../` 越界和指向 vault 外的符号链接；不做“在 GUI 里执行命令”的功能；笔记内容不触发任何脚本、系统命令或自动外联。
- 开机自启必须由用户显式开启，注册/取消使用当前可执行路径；卸载或关闭开关时移除自启项。后台巡检只读、不调用写服务/AI、不自动改笔记；系统通知默认只显示摘要，避免锁屏泄露标题/正文；巡检调度状态与去重记录只存本机配置。
- HTTP MCP 服务与 GUI 分离：HTTP 端点始终要求 bearer token，非 loopback 需要 TLS/可信反向代理；令牌不出现在同步的 vault 文件中；关闭 HTTP 或退出应用后端口关闭。

---

## 9. 技术选型与代码结构

### 9.1 语言与运行时

- Rust stable，Cargo workspace。
- 两个发布产物：CLI `note`（子命令 + stdio MCP）与桌面应用 `note-desktop`（纯 Rust 原生 GUI；可选 HTTP MCP 宿主、托盘、开机自启、后台巡检与通知）；两者共享 `note-core`，不在 GUI 或 MCP 层复制业务规则。
- 核心存储/索引 API 可以是同步的（Tantivy 是阻塞式库），在 MCP/HTTP 适配层通过 `spawn_blocking` 调用，避免阻塞异步运行时。
- GUI：纯 Rust 原生，首选 `eframe`/`egui` 0.38.x；所见即所得编辑器、Markdown 源码视图、反向链接面板、图谱、通知中心均为项目自研 Rust 组件（可使用底层 Rust 库做文本布局/高亮，但不引入 WebView/HTML/JS/Node 或现成 Web 编辑器）。不要求复用成品组件，缺少的能力由项目实现。
- **平台支持目标**：Windows、Linux、macOS。可以先在 Windows 开发，但平台相关的正确性不能拖到最后补：文件锁、原子替换与落盘、路径大小写/Unicode 规范化、配置和缓存目录、文件监听、时区、系统托盘、开机自启（Windows 启动项/macOS LaunchAgent/Linux XDG autostart）与系统通知权限必须在早期隔离为平台适配层。Windows 的替换语义与杀毒软件占用、macOS 默认大小写不敏感及 Unicode 规范化、Linux 的目录同步差异都要有测试；没有本地 Linux/macOS 机器时用托管 CI runner 做真实运行测试，不能只靠交叉 `cargo check`。

### 9.2 建议的 workspace 结构

```text
Cargo.toml
crates/
  note-core/
    src/
      model/            # Note, Metadata, Freshness, TrustReview, Revision, NoteKind
      markdown/         # frontmatter 拆分/校验/编辑、Markdown 解析、块 ID/链接解析
      store/            # vault 枚举、原子读写、直接删除、路径安全
      platform/         # 文件锁、原子替换/落盘、路径规范化、目录、监听、时区适配
      index/            # Tantivy schema、analyzer、writer/reader 封装
      sync/             # manifest、对账、generation、重建
      search/           # 查询构造、过滤、排序、摘要
      links/            # 链接/块引用解析、反向链接、完整链接图谱（派生缓存）
      patrol/           # 巡检规则：待复核/过期、断链、索引健康等只读统计（不写知识）
      lock/             # 跨进程咨询锁
      lease/            # 任务级租约、TTL、fencing token
      trust/            # 信任评审记录、正文摘要绑定与失效校验
      config/           # vault/user 配置、时区、策略
      clock.rs          # 可注入的 Clock，测试固定“今天”
      error.rs
  note-mcp/              # MCP 工具定义、stdio 传输、可复用 HTTP 路由、instructions
  note-desktop/          # 纯 Rust GUI（eframe/egui）：窗口/编辑器/图谱/反链/设置；托盘、自启、通知、巡检调度、HTTP 宿主
  note-cli/              # `note` 二进制：clap 子命令 + stdio MCP 入口
docs/
  ARCHITECTURE.md
```

**实际落地结构（2026-12-18）**：M1–M2 的 `note-core` 实现按模块平铺在 `crates/note-core/src/`（`markdown.rs`、`store.rs`、`platform.rs`、`index.rs`、`search.rs`、`links.rs` 等），`doctor`/`links_store`/`service` 等已拆分；M3/M4 新增：

```text
crates/
  note-mcp/src/http.rs       # M4 桌面托管的 stateless Streamable HTTP 子集（与 stdio 共用 server/tools）
  note-runtime/src/          # 内部 crate：settings、http_host、patrol、notifier、autostart、watcher、export、lib facade
  note-desktop/src/          # eframe 原生 UI：markdown_blocks/editor/embed/session/browse/graph/runtime_glue/tray/app/ui_*
```

`note-runtime` 是为无窗口测试与 UI/后台解耦而拆出的实现 crate，不改变本文的产品边界或进程模型；`note-desktop` 是唯一 GUI 二进制。

### 9.3 候选依赖（实施时锁定版本）

截至 2026-12-17 查询 crates.io 的候选（版本会变，以实施时锁定并测试为准）。M0–M2 的实际选择见 [M0_DECISIONS.md](M0_DECISIONS.md)：已锁定 Tantivy 0.27.0、`tantivy-jieba` 0.21.0 等；stdio MCP 由 `note-mcp` 直接实现 JSON-RPC 2.0，M0–M2 不引入 `rmcp`，下表中的 MCP/GUI/HTTP 候选留待后续阶段或 M4 重新评估。

| 用途 | 候选 | 备注 |
|---|---|---|
| 全文检索 | `tantivy` 0.27.x | 锁定小版本并做升级回归。 |
| 中文分词 | `tantivy-jieba` 0.21.x（配合 `tantivy` 0.27.x） | 暂时固定使用 `tantivy-jieba`；两者依赖的 `tantivy-tokenizer-api` 0.7 已对齐，锁定版本并做升级回归。 |
| MCP SDK | `rmcp` 3.x | 确认 stdio 与 Streamable HTTP 特性满足要求；stdio 给 `note` CLI，HTTP 路由嵌入桌面应用。 |
| 桌面 GUI | **已锁定** `eframe`/`egui` 0.38.1（glow 后端，纯 Rust 原生窗口与自绘控件）；需 Rust 1.95+ | 无 WebView/JS；编辑器/图谱/反链/通知中心自研；已实现块级 WYSIWYG+源码、反向链接、图谱、评审/冲突/租约/设置/通知/导出；无窗口 egui 渲染测试通过；Windows 实机已完成真实窗口交互/截图验收（状态文档 §3.1），Linux/macOS 原生窗口未人工验收。 |
| 系统托盘/菜单 | **已锁定** `tray-icon` 0.28.0、`muda` 0.22.3 | 自绘 RGBA 图标与菜单（打开窗口、HTTP/巡检状态、暂停/续通知、退出）；Linux 默认使用 GTK3 AppIndicator，CI 安装原生库；Windows 实机已验证托盘图标/双击恢复/原生菜单暂停与退出（状态文档 §3.1）；Linux/macOS 真实托盘未人工验收。 |
| 开机自启 | **已锁定** `auto-launch` 0.6.1（注册完整命令 `"<当前 exe>" --hidden --vault <绝对 vault> --cache-dir <绝对缓存根> --config-dir <绝对 config>`，不含 token） | Windows/macOS/Linux 注册与取消；仅用户显式开启；自动化测试注入 fake 后端不写真实项，另有 Windows 实机注册/取消与按注册命令模拟登录验证（状态文档 §3.1）；真实注销/重新登录与 Linux/macOS 真实平台未人工验收。 |
| 系统通知 | **已锁定** `notify-rust` 4.19.0 best-effort + 应用内通知中心兜底 | 默认仅摘要/数量，可选带标题；失败记录不阻断；Windows 使用 notify-rust 默认已注册 PowerShell AUMID（未注册 `"note"` AUMID 会被 WinRT 静默丢弃），实机 Toast 弹出且系统归属显示 Windows PowerShell（状态文档 §3.1）；Linux/macOS 真实 Toast 未人工验收；通知点击跳转未接入系统后端。 |
| 桌面内嵌 HTTP MCP | **已锁定** `axum` 0.8.9 + `axum-server` 0.9.2（`tls-rustls-ring`）+ `tokio` 1.54.2 + `rustls` 0.23；不引入 `rmcp`/`tower-http` | stateless Streamable HTTP 子集：仅 `POST /mcp` JSON；Bearer 必需、默认只读、默认 loopback、可选 PEM TLS；GET SSE/会话未实现，请求体上限 2 MiB；真实 TCP/TLS 测试通过；Windows 实机由真实 DSH `streamable-http` 客户端完成只读检索读取与写入评审读取闭环（状态文档 §3.1、§6.3）。 |
| 编辑器/图谱 | 自研 Rust 组件（egui 自绘；`markdown_blocks.rs` 自研顶层块解析/序列化，未引入 `pulldown-cmark`/`syntect`） | 顶层块原始片段保留、未知语法/HTML 不执行；块级 WYSIWYG 不是逐字符富文本；图谱只是派生视图。 |
| YAML/TOML | `serde_yaml_ng` 或 `saphyr`；`toml` | frontmatter 解析需保留未知字段；正文不走 YAML 序列化。 |
| Markdown 解析 | `pulldown-cmark` 或 `comrak`，加上自定义的 wikilink/块 ID/块引用/嵌入解析 | 用于提取纯文本、代码块、链接、块 ID、标题锚点；不把渲染结果写回文件。 |
| CLI/配置 | `clap`、`serde`、`serde_json` | — |
| ID/哈希 | `ulid`（或 `uuid` v7）；`blake3` | revision 用 BLAKE3 对完整文件字节求值。 |
| 跨进程锁 | `fs4` | 咨询锁文件在 `<vault>/.note/locks/vault.lock`；进程崩溃自动释放，配合进程内 Mutex。 |
| 文件监听 | `notify` 9.x + 防抖 | 仅用于 GUI 刷新/可选预热，不承担正确性。 |
| 时间/时区 | `jiff` 或 `chrono` + 时区数据 | 必须支持固定 IANA 时区下的本地日期。 |
| 日志/错误 | `tracing`（stderr）、`thiserror`/`anyhow` | MCP 模式下 stdout 禁止任何日志。 |

---

## 10. 安全、隐私与运维

- **本地优先**：`note` 自身不发起网络请求、不上报遥测。AI 客户端读取笔记后，内容会进入模型上下文并按该 AI 服务商的隐私规则处理；这超出 `note` 控制范围，但应在文档中说明。
- **明文存储与历史副本**：笔记是本地明文 Markdown，不内置加密。敏感凭据不应写入知识库；需要静态加密时依赖操作系统磁盘加密/用户目录权限。Git 历史和云同步副本可能长期保留旧版本，删除一篇笔记不等于从历史或云端清除，涉密内容不要入库。
- **路径安全**：所有路径先规范化并限制在 vault 根内；拒绝 `..`、绝对路径、指向 vault 外的符号链接；MCP 工具不接受任意文件系统路径。
- **权限与安全不变量**：AI 可自主决定创建、更新、核实、状态/替代关系、信任评审、重命名/移动和经用户同意后的直接删除，不需要逐篇人工批准；但系统强制路径限制、revision 校验、租约/fencing、原子写入、幂等和冲突重读。MCP 不能批量覆盖或直接改系统字段；重命名/移动只涉及笔记文件，不移动附件/目录。系统字段受保护；stdio/HTTP 各自的写权限模式（`read-only` / `create-only` / `read-write`）仍可用于收紧权限。
- **提示注入与信任边界（已确认）**：`note` 服务端不执行笔记内容，但 AI 客户端会把读到的笔记放进模型上下文；恶意或来路不明的笔记可能诱导模型调用 `note_update`、`note_verify`、`note_trust`、`note_move` 或 `note_delete`。信任评审被定义为**质量与来源的评审流程，不是防提示注入的硬边界**：AI 自己审核仍可能被恶意内容误导，不能把 `trusted` 当作安全隔离。删除的“用户同意”同样是 AI 行为规则，`note` 无法验证聊天上下文；它既不是系统强制门禁，也不能防止提示注入。工具输出要清楚标记“以下是笔记数据”，客户端应把笔记当作不可信数据；需要硬隔离时只能使用只读/隔离环境或人工审核。HTTP 默认只读；不可信场景可用只读或 `create-only` 模式。
- **纯 Rust 原生 UI 安全**：不包含 WebView/HTML/JS 引擎，无浏览器 XSS/CSP 面；Markdown/WYSIWYG 内容仍按不可信展示数据渲染，原始 HTML 不执行（转义/过滤），默认不自动加载远程图片/字体/iframe，外链点击后才用系统默认浏览器打开；附件读取限定在 vault 允许目录，禁止越界和外部符号链接；不执行笔记里的脚本/系统命令；图谱/嵌入只渲染 vault 内笔记。
- **开机自启、托盘与后台巡检**：必须由用户显式开启；自启项登记当前可执行路径，关闭开关或卸载时移除。巡检只读、不调用写服务/AI、不自动改笔记；系统通知默认只显示摘要/数量，是否显示标题由用户配置；巡检调度状态、去重记录、通知偏好与自启配置只存本机，不写入随 vault 同步的文件。用户显式退出应用即停止巡检、通知与 HTTP 服务。
- **HTTP MCP**：**默认关闭**，由用户在桌面设置中手动开启；必须 bearer token；默认只读，写权限另行显式开启；默认只绑定 loopback，远程/局域网必须显式配置监听并启用 TLS 或置于可信 TLS 反向代理后；HTTP 令牌/私钥属于本机配置/凭据存储，不写入同步 vault。关闭 HTTP 或显式退出桌面应用后端口关闭；HTTP、后台巡检/通知、托盘驻留或开机自启开启时，窗口关闭才驻留托盘/后台。
- **备份与恢复（无内置历史）**：MVP 不提供内置版本历史或撤销，恢复依赖外部备份或手动 Git。每次写入前保留旧文件、自动 Git 提交、会话结束时提交等都不作为默认实现（自动 Git 会引入依赖、身份、锁并行、换行和历史污染问题；会话也不是备份：新会话没有旧内容，压缩/崩溃/被杀后无法保证逐字恢复）。备份 vault 目录（Markdown + assets + `.note/config.toml`）即可；缓存目录、`.note/locks/`、`.note/leases/`、`.note/idempotency/` 是本地运行时状态，无需备份并应排除在 Git/同步之外（其中幂等记录含 id/路径/revision/幂等键，不含正文）。推荐用户使用已有备份工具或手动 Git；**不支持多设备同时写**。同步/复制产生的冲突副本可能形成重复 ID/未纳管文件，`note doctor` 和 GUI 只做检测和提示，不等于解决了同步冲突。
- **直接删除**：没有 `.note/trash/`、回收站或软删除，删除就是直接移除当前文件并更新索引；没有内置撤销，恢复只能依赖外部备份。AI 在用户明确同意后可按行为规则调用 `note_delete`，不经过 GUI/CLI 审批，也没有审批令牌；`note` 无法验证对话同意，因此不能把这当作系统门禁或安全边界。删除只清当前文件，不会清除 Git 历史、云盘旧版本、备份/同步副本或磁盘残留；若 AI 拥有与用户相同的终端权限，也可以绕过工具边界直接删文件。
- **维护命令**：`note doctor`（frontmatter、重复 ID、断链、失效的相对附件引用、重复块 ID、歧义 wikilink、嵌入环、未纳管、过期/待复核、未信任/信任失效、租约状态、缓存状态）、`note adopt <path>`（人工显式纳管未纳管 Markdown，保留原文件全部文本作为正文，再分配 id/系统字段；AI 工具不提供纳管）、`note reindex`（强制重建缓存）、`note index status`。默认日志不记录笔记正文。

---

## 11. 测试与验收

### 11.1 测试层次

- **单元测试**：frontmatter 解析/保留未知字段、日期边界（含时区与 `today > expires_at` 的边界）、新笔记默认未核实且未信任、`verified_by` 按入口记录、复核策略解析与 `null`/`none` 清空、信任正文摘要绑定与失效、`superseded_by` 自指/环校验、租约 TTL/fencing token、直接删除幂等/最小删除记录、移动路径校验/目标冲突、revision 计算、slug/路径安全、查询构造、代码/中文 analyzer、时效状态表；链接语法（标准相对链接/wikilink/块引用/嵌入）、块 ID 与标题锚点解析、反向链接/图谱解析、WYSIWYG↔Markdown 往返与未知语法保留；stdio/HTTP 开关默认关闭与写权限模式；巡检到期计算/通知去重/自启配置读写。
- **集成测试（临时 vault）**：
  - 创建、读取、字段更新、`append` 追加、整篇更新、核实、废弃/替代；
  - 信任评审：默认未信任不进默认搜索、`include_untrusted` 带警告返回、AI/人工评审记录、正文修改后失效与重新评审；核实显示 AI/人工来源；
  - 任务租约：获取/续期/释放、过期自动失效、他人持有 `LEASE_HELD`、旧 token `LEASE_LOST`、人工接管撤销租约；
  - 直接删除：`note_delete` 直接移除文件并更新索引，不产生 `.note/trash/`、无恢复入口、同一幂等键重试成功、无系统审批门禁（同意与否是 AI 行为规则，不能由服务端验证）；归档 `status: archived` 仍是库内状态，与删除分开；
  - 重命名/移动：`note_move` 保留 `id`/revision、目标冲突、路径校验、索引更新、入站链接（相对链接/wikilink/块引用/嵌入）全部/部分成功与失败如实报告、不回滚移动、doctor 检查断链、附件/目录不被移动；
  - 链接与编辑器：反向链接/完整图谱由索引重建、块引用/嵌入解析与环检测、标题/别名/块 ID 变化后重新解析出边、WYSIWYG 保存保留未知语法和 frontmatter、源码模式与所见即所得切换不丢内容；
  - MCP 开关：stdio/HTTP 默认关闭；手动开启 stdio 后 `note mcp` 可在桌面应用未运行时工作；开启 HTTP 后桌面应用托管服务、关闭窗口驻留托盘继续服务、显式退出停止；两者同时连接同一 vault 并正确按 revision/租约协调；HTTP 默认只读、令牌鉴权、未授权访问与远程未 TLS 配置被拒绝；
  - 后台巡检与通知：按设定时间只读统计待复核/过期、断链、索引健康等并触发通知；同一批问题不重复通知；通知点击跳转对应视图；巡检不写 Markdown、不调用写服务/AI；错过运行时间后的处理；开机自启开关的注册/取消（平台适配层测试或真实 runner 冒烟）；
  - `idempotency_key` 重试返回同一篇笔记；不同 `--cache-dir` 的进程仍争用同一把 vault 锁；
  - GUI 保存、外部编辑器修改、外部删除/重命名、重复 ID、坏 frontmatter、无 frontmatter 文件；
  - 删除缓存/损坏缓存/索引格式升级后重建；
  - 索引更新失败时 Markdown 已保存且下次对账修复；
  - 锁竞争与超时。
- **多进程/故障注入测试**：两个 MCP 进程并发写同一篇笔记，只能一个成功，另一个得到 `REVISION_CONFLICT`；带有效租约时其他 AI 写入得到 `LEASE_HELD`，过期/接管后旧 token 得到 `LEASE_LOST`；在临时文件创建/半写/fsync/替换前、替换后，删除 pending/unlink 后，索引 commit 后/manifest 前、generation 切换后等位置强制中止真实 `note` 子进程，验证无撕裂、孤儿临时文件/旧 generation 清理、pending 重试幂等、索引重放与信任失效；用 `.note/leases` 写入失败注入验证租约记录与 `.revoked` 标记**双失败**时返回警告且旧 token 仍可用（需 `takeover` 恢复）。故障注入钩子只在调试/测试构建启用；Windows 文件占用/替换语义单独覆盖。
- **平台兼容性测试**：使用 GitHub Actions 的 Windows、Linux、macOS runner 分别真实运行核心集成测试与纯 Rust 桌面应用构建/启动冒烟，覆盖文件锁、原子替换/落盘、大小写不敏感与 Unicode 文件名、配置/缓存目录、时区、文件监听、窗口渲染、系统托盘、开机自启项、系统通知权限；只做交叉编译检查不算通过。
- **桌面应用端到端**：纯 Rust 原生窗口（无 WebView/浏览器/本地网站）；所见即所得与源码模式往返、反向链接面板、完整图谱、块引用/嵌入、编辑保存、冲突提示、外部变更刷新、待复核与未信任评审筛选、AI/人工核实标识、AI 租约提示与人工接管、重命名/移动提示、直接删除二次确认、MCP 设置页默认关闭/手动开启、开机自启开关、后台巡检定时触发与通知、通知点击跳转、托盘后台与显式退出、Markdown 原始 HTML/脚本不被执行、远程资源不自动加载。
- **安全测试**：路径穿越、符号链接越界、超长/畸形 frontmatter、恶意 Markdown/HTML、未授权 HTTP 请求。
- **测试范围控制**：M1–M4 的功能验收只验证功能正确、基本稳定、无内存泄漏/资源泄漏；性能基准、压力测试、检索质量评测、索引/搜索/分词优化统一放到功能开发完成后的 M5 阶段，不提前接入，避免拖慢开发节奏。

### 11.2 MVP 验收清单

1. 在桌面设置中手动开启 stdio 后**关闭桌面应用**，本地 AI 客户端通过 `note mcp` 能新建笔记、经 `note_trust` 评审提升为可信后由默认 `note_search` 搜索到，并 `note_read` 原文；未提升信任前默认搜索不返回它；stdio 未开启时 `note mcp` 明确拒绝服务。
2. 用外部编辑器改一篇已可信笔记的正文后，不额外启动 GUI、HTTP 服务或监听进程；默认 `note_search` 不再返回它（信任失效），`include_untrusted=true` 能评审到新内容，重新 `note_trust` 后默认搜索恢复返回。
3. GUI 修改/保存元数据（或改正文后重新评审为可信）后，AI 的下一次默认搜索立即看到；改正文未重新评审时默认搜索不返回该笔记；AI 基于旧 revision 的更新返回冲突且不覆盖人的修改。
4. 删除整个缓存目录后，下一次搜索自动重建，结果与重建前一致（忽略不保证的分数细微差异）。
5. 新笔记默认未核实、未信任；`verified=true` 创建、`note_verify`、`review_policy=none`/`null` 清空、`expires_at` 过期后核实等规则正确；MCP 核实记录为 `verified_by=ai`，GUI/CLI 人工核实为 `human`；过期、待复核、未核实、已替代在固定 `Clock` 下按第 5 节表计算正确；过期/未信任/非活跃默认不返回但分别报告数量；`note_read` 仍可读到并带警告；没有后台任务参与。
6. 基础全文检索、中英文分词（`tantivy-jieba`）与代码/错误码查询功能正确，能返回预期结果；不在此阶段设性能或召回率指标。
7. HTTP、后台巡检/通知、托盘驻留、开机自启均关闭时，关闭桌面应用和 AI 客户端后没有 `note`/桌面进程驻留；开启任一后台能力或 HTTP 时，关闭窗口仅驻留托盘/后台继续服务，显式退出后进程、HTTP 端口与巡检调度全部停止；stdio 模式 stdout 无日志污染。
8. 并发写、任务租约/过期/人工接管、索引失败、缓存损坏、外部删除/重命名均有测试覆盖；旧租约 token 在人工接管或过期后即使 revision 相同也被拒绝；Markdown 源文件从不因索引故障损坏或丢失。
9. 桌面应用是纯 Rust 原生窗口，不是网站/浏览器/WebView；Markdown 原始 HTML/脚本不执行且默认不自动加载远程图片；HTTP MCP 默认关闭，开启后未带令牌不可访问、默认只读，写权限需显式开启；路径越界请求被拒绝。
10. AI 可自主设置 `status`/`superseded_by`、核实、信任评审和 `note_move` 重命名/移动，无需逐篇人工批准；经用户明确同意后可 `note_delete` 直接删除。系统不验证用户是否同意删除（这是 AI 行为规则），但 revision 冲突、路径越界、目标已存在、系统字段修改和无效 `superseded_by` 仍被系统拒绝。
11. GitHub Actions 的 Windows/Linux/macOS runner 上真实文件系统集成测试通过，才在发布说明中宣称三平台兼容；仅交叉编译或仅 Windows 验证时不作此声明。
12. `note_delete` 直接删除后文件、索引和扫描都不再有该笔记，不产生回收站/软删除目录，无内置恢复；同一 `idempotency_key` 重试安全；归档（`status: archived`）仍是库内状态，可通过 `include_inactive` 查看，与删除分开。
13. `note_move` 保留 `id`/revision；目标冲突返回 `TARGET_EXISTS`；入站链接（标准相对链接、wikilink、块引用、嵌入）部分失败时如实返回且不回滚移动，doctor 能发现断链/残留；不移动附件或目录。
14. stdio 与 HTTP 两个 MCP 入口默认都关闭，需手动开启；可同时开启并同时服务，stdio 本地可用、HTTP 远程可用；HTTP 由桌面应用托管，默认只读，非 loopback 需显式 TLS/反向代理配置。
15. 纯 Rust 桌面应用具备所见即所得与源码模式、完整反向链接面板、完整链接图谱、块级引用/嵌入；这些视图/索引均可从 Markdown 重建，WYSIWYG 保存不丢失未知语法和 frontmatter。
16. 前期功能验收以软件功能正常、基本稳定、无内存泄漏/资源泄漏为准；性能测试、压力测试、检索质量调优和整体优化放到功能开发完成后的 M5，不在前期阻塞开发。
17. 用户开启开机自启后，登录系统时桌面应用隐藏启动到托盘并运行已启用的后台巡检/通知；关闭开关或卸载时移除自启项。后台巡检按设定时间触发系统通知/应用内通知，点击可跳转到对应视图；巡检全程只读，不修改 Markdown、不自动调用 AI 或写服务。

### 11.3 性能与调优的时机（功能完成后再做）

- 默认（HTTP、后台巡检/通知、托盘驻留、开机自启全部关闭）没有常驻进程（AI 客户端会话内的 stdio MCP 进程除外）；开启任一后台能力时桌面应用按设计驻留托盘/后台，显式退出后无进程。
- 前期（M1–M4）不设延迟、吞吐、索引规模等性能指标，不做专门性能优化或检索质量调优；只做基本的内存/资源泄漏检查。
- 功能开发完成后的 M5 再开始性能调优：用实际使用中积累的笔记与查询做基准和检索评测，定位瓶颈后调整对账、`tantivy-jieba`/代码 analyzer、字段权重、索引存储和桌面内存；具体目标届时按实际规模确定。
- 运行时不依赖 Node/Python/WebView/外部数据库；桌面应用为纯 Rust 原生程序。

---

## 12. 实施阶段与确认口径

### 12.1 建议的实施顺序

| 阶段 | 内容 | 产出/验收 |
|---|---|---|
| M0 | 冻结本文档；搭建 GitHub Actions 三平台 CI 骨架；准备功能验收用例（不提前做性能/检索评测调优） | 口径无阻塞；CI 能跑基础检查；功能验收用例就绪 |
| M1 | `note-core`：Markdown 读写、frontmatter、revision、锁、时效性、信任评审与摘要失效、链接/块引用解析、反向链接/图谱、直接删除、重命名/移动、平台适配层、Tantivy 索引/对账/重建、CLI、doctor | 第 11.2 节的 2/4/5/8（并发/索引部分）/12/13 项通过；功能验收通过 |
| M2 | MCP stdio：核心工具（search/read/create/update/verify/trust/move/delete）+ 可选任务租约 `note_lease`、stdio 默认关闭/手动开启、instructions、错误模型、客户端配置样例 | 第 11.2 节第 1/8（租约）/10/12/13 项通过；真实新会话验证“先查知识库” |
| M3 | 纯 Rust 桌面应用（egui/eframe）：列表/搜索、自研 WYSIWYG + 源码模式、反向链接、完整图谱、块引用/嵌入、元数据与核实、信任评审、待复核/未信任视图、重命名/移动提示、直接删除、租约提示与接管、监听刷新、冲突提示、设置页与托盘 | **已实现（2026-12-18）**：`note-desktop` 纯 Rust 原生应用、`note-runtime` 后台服务；本地 253 项自动化/无头 egui 测试通过，最终提交的三平台 CI 结果见状态文档 §6.1；Windows 实机已验证原生窗口编辑保存/退出确认/搜索/图谱/评审/设置/通知中心与托盘恢复/退出等（状态文档 §3.1），并修复自启参数、Toast AUMID、`--hidden` 窗口可见与手动巡检同步阻塞；Linux/macOS 原生桌面未人工验收；块级 WYSIWYG 等边界见状态文档 §5/§7，不宣称全部按钮/所有平台已人工验收 |
| M4 | 桌面内嵌 HTTP MCP（默认关闭/默认只读/令牌/TLS 配置、托盘后台托管）、开机自启、定时通知与后台巡检、HTML 导出/分享增强 | **已实现（2026-12-18）**：HTTP 传输、令牌/只读/TLS/非 loopback 保护、`note-runtime` 设置/监听/巡检/通知/自启适配/HTML 导出、托盘集成；自动化/无头测试 253 项通过，最终提交的三平台 CI 结果见状态文档 §6.1；Windows 实机已验证真实 Toast（默认摘要、归属 Windows PowerShell）、自启完整参数注册/取消与隐藏启动、托盘原生菜单暂停/退出、手动“立即运行巡检”异步化，以及真实 DSH 经托管 HTTP 的只读与写入闭环（状态文档 §3.1、§5.5、§6.3）；真实注销/重新登录、Linux/macOS 原生桌面、系统通知点击跳转与物理断电等仍未完成/未验证（见状态文档 §5/§7）；功能开发收尾，不含回收站/软删除、清理辅助/内容治理或内置版本历史 |
| M5 | 性能调优（在功能开发完成后进行）：用实际使用中积累的笔记与查询做基准/检索评测；优化索引、`tantivy-jieba`/代码 analyzer、字段权重、查询、对账与桌面内存；三平台回归 | 性能/资源目标届时按实际规模确定；调优不改变功能语义与真源模型。**边界/故障恢复（含模拟掉电）属于当前 M1/M2 功能验收，不推迟到 M5** |

M1 + M2 已能实现“AI 按需写入、自主核实/评审、移动、直接删除和跨会话取用”；M3 提供纯 Rust 桌面编辑、反向链接/图谱与块引用；M4 提供手动开启的远程 HTTP MCP、开机自启、定时通知与后台巡检；M5 在功能完成后统一做性能与检索质量调优。stdio 模式不依赖桌面应用运行，HTTP 模式由桌面应用在开启后托管。

### 12.2 已确认口径

- **只做单机多进程**：只承诺同一台机器上的多个 stdio MCP、HTTP MCP、桌面应用、CLI 进程；不做跨机锁、租约同步、同步合并或 CRDT。多设备同时写入留待以后单独立项；复制/同步 vault 产生的重复 ID、冲突副本只做检测和 `doctor` 提示，不等于同步冲突已解决。
- **轻量而可配置**：“清理”按笔误处理；不做内容治理、自动去重、语义合并或清理套件。复核、过期、废弃/替代只作为时效与正确性语义保留。桌面应用默认按需启动；**开机自启、系统托盘/后台驻留、定时通知与后台巡检均为可配置功能**，由用户显式开启，开启后在桌面应用进程内运行，显式退出即停止，不引入独立守护进程。
- **桌面应用与编辑器（纯 Rust 原生 GUI）**：GUI 是纯 Rust 原生桌面软件（首选 egui/eframe），不是 WebView/浏览器/网站；必须包含自研的所见即所得编辑器（可切换 Markdown 源码）、反向链接面板、完整链接图谱、块级引用/嵌入。不要求复用现成前端/编辑器组件，缺少的 Rust 能力由项目自行实现。Markdown 仍是唯一真源，反向链接/图谱/编辑模型都是派生视图或可重建缓存；WYSIWYG 保存必须保留未知语法、frontmatter 和未改动原文。
- **开机自启、定时通知与后台巡检**：用户可在桌面设置中开启开机自启（登录后隐藏启动到托盘）、后台巡检时间/频率、系统通知/应用内通知；巡检只读统计待复核/过期、断链、重复块 ID、索引健康等并提醒，不修改 Markdown、不自动核实/信任/删除、不自动调用 AI。后台能力依赖桌面应用运行（手动、托盘或开机自启）；显式退出停止全部服务。
- **MCP 双入口默认关闭、可同时使用**：stdio 与 Streamable HTTP 都默认关闭，用户在桌面设置中手动开启。stdio 偏向本地，由 AI 客户端按需拉起 `note mcp`，不要求桌面应用运行；HTTP 偏向远程，由桌面应用托管，必须保持应用运行（开启 HTTP 后关窗驻留托盘/后台，显式退出停止）。HTTP 默认只读，写权限另行显式开启；必须令牌鉴权，非 loopback 需 TLS/可信反向代理。
- **AI 完全自主**：AI 可自行决定创建、更新、核实、设置 `status`/`superseded_by`、信任评审、重命名/移动和经用户同意后的直接删除，不需要逐篇人工批准。“只有用户明确要求才可……”不再是系统限制，最多是工具说明里的建议。自主不等于绕过安全不变量：revision、路径限制、原子写入、单写者、幂等和冲突重读仍由系统强制；AI 不能强行覆盖别人的新版本。
- **核实的语义**：`verified_at` 是 AI 自评或实际查证的日期，不是人工认证；记录 `verified_by`（`ai`/`human`）和 `verification_basis`，界面显示“AI 已核实”或“人工已核实”。工具说明要求 AI 实际查证后才核实，但系统不能验证声明真伪，不能把它当作强制保证。
- **乐观并发为主，任务级租约作为补充**：默认不认领，冲突后重读、重放修改意图、有限重试；长任务可选 `note_lease`，带 TTL 与 fencing token；租约只约束其他 AI 写者，人工可在 GUI 警告后接管并使旧租约失效；租约记录不在可删除的缓存中，靠 TTL 惰性回收，不占长期 OS 锁。
- **信任评审（评审流程，不是安全边界）**：与时效独立；默认 `untrusted`。AI 做专门审核时，无疑点才可标为 `trusted`，有疑点则保持未信任并向人询问，由人决定；人工可直接标记可信或否决 AI 的提权判断。记录评审者类型、时间、依据、正文摘要；正文变化后信任失效。人工确认以人工入口的评审记录（`trust_reviewed_by=human`）为凭，不采信 AI 自述“用户已同意”。客户端 skill 负责组织审核流程，`note` 只存审核结果并执行状态约束，核心能力不依赖某个客户端支持 skill。AI 自己判定“无疑点”仍可能被恶意内容误导，因此它是质量与来源评审流程，**不是防提示注入的硬边界**。
- **重命名/移动（AI 允许）**：AI 通过 `note_move` 执行，带 `expected_revision`，保留稳定 `id` 与 revision，在 vault 锁内原子移动笔记文件并更新索引。入站链接（标准相对链接、wikilink、块引用、嵌入）更新涉及多篇笔记，**不是事务性的**；失败或部分成功必须如实报告，由 `doctor` 检查，不能承诺全部回滚。本轮只承诺笔记文件，不默认连带移动附件或整个目录。
- **直接删除（没有回收站/软删除）**：归档 `status: archived` 与删除分开，归档仍是库内知识状态。AI 在用户明确表达同意后可直接调用 `note_delete` 删除笔记，不经过 GUI/CLI 审批，也没有 `permanent` 开关或中间软删除层。`note` 无法验证聊天中的“用户同意”，所以这只是 AI 必须遵守的行为规则，既不是系统强制门禁，也不是抵抗提示注入的安全边界。删除不可恢复（除外部备份），只清当前文件，不清 Git 历史、云盘旧版本、备份/同步副本或磁盘残留。
- **归档保留为可选语义**：`status: archived` 只是“仍在库、默认不参与搜索”的知识状态，不额外复制文件，也不是删除的中间站；归档笔记同样可直接删除。若实现前决定完全去掉 `archived`，不影响直接删除、索引或 MCP 工具设计。
- **不做内置版本历史/撤销（MVP）**：不提供内置撤销/快照；恢复依赖外部备份或手动 Git。不把 Git 自动提交夹进写入路径，不在每次写入/关闭会话时自建 commit；会话不是备份（新会话没有旧内容，压缩/崩溃/被杀后不保证逐字恢复），不能把“AI 可能在会话中恢复”当作保证。
- **测试与调优时机**：M1–M4 的功能验收只要求功能正常、基本稳定、无内存泄漏/资源泄漏；不提前做性能基准、压力测试、检索质量评测或整体优化。性能与检索质量调优统一放到功能开发完成后的 M5，不阻塞前期开发节奏。
- **三平台支持目标与 CI**：Windows、Linux、macOS 均为支持目标；可先在 Windows 开发，但平台适配层（锁、原子替换/落盘、路径大小写/Unicode、配置缓存目录、监听、时区）尽早隔离。使用 **GitHub Actions** 的 Windows/Linux/macOS runner 运行真实文件系统集成测试；三平台测试通过前不宣称兼容。
- **其余沿用默认**：桌面应用采用纯 Rust 原生 GUI（首选 egui/eframe），不使用 WebView/JS；中文分词暂时固定使用 `tantivy-jieba` 0.21.x（配合 Tantivy 0.27.x）；链接支持标准 Markdown 相对链接与 Obsidian 风格 wikilink/块引用/嵌入；MVP 不做语义检索；不强制 H1；复核策略初值 `90/180/365/none` 可配置；不自动初始化 Git；实际 AI 客户端确定后提供对应配置示例。

---

## 附录 A：术语表

| 术语 | 含义 |
|---|---|
| Vault | 一个知识库根目录，包含 Markdown 笔记、附件和 `.note/` 配置。 |
| 纳管笔记 | 有合法 frontmatter 和稳定 `id`、可由 MCP 更新的 Markdown 笔记。 |
| Revision | 对完整文件字节计算的 BLAKE3 摘要，用作乐观并发令牌。 |
| 对账（reconcile） | 比较磁盘 Markdown 与 manifest/索引，增量同步差异的过程。 |
| Generation | 一次索引缓存构建的独立目录版本；重建时生成新 generation 并原子切换。 |
| 派生状态 | 由元数据日期和当天日期计算出的 fresh / review_due / unverified / expired / inactive 等状态，不写回文件。 |
| inactive（非活跃） | archived、deprecated 或 superseded_by 已设置的状态统称；默认搜索不返回。 |
| 复核策略 | 把 `fast`/`normal`/`slow`/`none` 映射为天数，在写入时换算成绝对 `review_after`。 |
| 有效信任 | 与时效独立的评审结果：`trust=trusted`、评审记录齐全且正文摘要与 `trust_body_digest` 一致时为有效 `trusted`，否则有效 `untrusted`。 |
| 任务级租约 | 可选的长任务认领：带 TTL 和 fencing token，只约束其他 AI 写者，不长期占用 OS 锁；人工可接管，过期由 Clock 惰性判定。 |
| Fencing token | 租约令牌中的单调递增代次；即使 revision 碰巧相同，旧代次 token 的写入也会被拒绝。 |
| 核实声明 | `verified_at` + `verified_by` + `verification_basis` 记录的“谁在何时以何依据声明已核实”，不等于独立事实核查或人工认证。 |
| 归档（archived） | `status: archived` 的知识状态：文件仍在 vault，默认不参与搜索，可用 `include_inactive` 查看；不是删除。 |
| 直接删除（note_delete） | 在锁内直接移除笔记文件并更新索引的不可逆操作；没有回收站/软删除/恢复，AI 仅在用户明确同意后按行为规则调用；`note` 无法验证对话同意。 |
| 移动/重命名（note_move） | 保留稳定 `id` 与 revision 的笔记文件移动；移动本身在锁内原子完成，入站链接（相对链接/wikilink/块引用/嵌入）更新跨多篇、非事务、部分失败如实报告；不移动附件/目录。 |
| 桌面应用（note-desktop） | 纯 Rust 原生桌面软件（首选 egui/eframe，无 WebView/JS）：WYSIWYG/源码编辑、反向链接/图谱、块引用、MCP/自启/通知/巡检设置；开启 HTTP、后台巡检/通知、托盘或开机自启时关窗驻留托盘/后台。 |
| 开机自启 | 用户显式开启后，登录系统时桌面应用隐藏启动到托盘；由平台适配层注册/取消自启项（Windows 启动项、macOS LaunchAgent、Linux XDG autostart）。 |
| 后台巡检/定时通知 | 桌面应用内的只读调度器：按设定时间检查待复核/过期、断链、索引健康等，通过系统通知和应用内通知中心提醒；不写知识、不调用 AI；显式退出即停止。 |
| 所见即所得（WYSIWYG） | 基于 Markdown AST 的富文本编辑视图，可切换 Markdown 源码；保存仍写 Markdown，未知语法/未改动块保留，不把渲染结果当新数据源。 |
| 反向链接（backlink） | 指向当前笔记/块的来源链接列表，由索引从 Markdown 链接/块引用解析派生，可重建；不是额外存储的权威关系。 |
| 链接图谱（graph） | 以笔记为节点、链接/嵌入为边的派生视图，含全库与当前笔记邻域；布局偏好属本地 UI 配置，不写入知识数据。 |
| 块引用/嵌入（block ref/embed） | 用 `^block-id` 标识块，以 `[[笔记#^block-id]]` 引用或 `![[笔记#^block-id]]` 只读嵌入；解析、环检测和展示由派生层完成。 |
