# note — 个人 AI 知识库

> **当前状态（2026-12-19）：M0–M4 已实现并完成 Windows 实机验收；桌面界面已按设计稿重构；M5 完成合成基准首轮性能优化（未发布生产版本）。** 纯 Rust 原生桌面应用 `note-desktop`（eframe/egui 0.38.1）、后台运行时 `note-runtime` 与 HTTP MCP 传输均已落地。桌面端已按 [深色单色设计稿](design/note-editor/README.md) 重做为「墨台」主题（自绘顶栏与窗口按钮、多标签、分组书库、两级评审筛选、720px 连续 Live Markdown 富文本编辑与阅读态脉络、自动保存、3D 星图、无遮罩通知/设置弹窗等，见下方「桌面 UI 重构」与 [实施与验证状态](docs/IMPLEMENTATION_STATUS.md) §8）。本地 Windows 自动化测试 **278 项**通过（原 M0–M2 的 56 项 + HTTP 11 项 + note-runtime 85 项 + note-desktop 121 项 + note-bench 2 项 + note-core 3 项新增；另有 1 项 `#[cfg(unix)]` 租约路径测试不在 Windows 运行；分布见 [M5 性能与检索调优](docs/M5_PERFORMANCE.md) §5）。此前实际在原生窗口中完成编辑保存/退出确认/搜索/图谱/评审/通知中心操作，实测托盘隐藏与恢复/暂停与退出、真实 Windows Toast、开机自启注册/取消与模拟登录隐藏启动，并用真实 DeepSeek Harness 经桌面托管 HTTP 完成只读检索与写入评审检索读取闭环。**M5 首轮**已有可复现合成基准、固定检索质量门槛与核心/桌面热点优化；**尚无真实个人库/查询样本，真实规模标定仍未完成，不宣称 M5 最终验收**。按用户安排，**不发布生产版本**；变更正常提交并推送 GitHub Actions，最终代码提交 `e5a0a0e` 的 [run 50450483369](https://github.com/sorbte/note/actions/runs/50450483369) 三平台全部 success（Windows 278 passed / macOS 277 / Ubuntu 277，0 failed；详见 [实施与验证状态](docs/IMPLEMENTATION_STATUS.md) §6.1）。M3/M4 最终提交的三平台 CI 结果见同节；Linux/macOS 的真实桌面交互/托盘/Toast 未做人工验收，边界见状态文档 §3、§5–§8。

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
- **M3 原生桌面应用 `note-desktop`**：eframe/egui 0.38.1 纯 Rust 原生窗口与自绘控件。操作图标全部采用设计稿原始 SVG：`assets/icons.svg` 是 `design/note-editor/icons.svg` 的逐字节副本，`assets/inline_icons.svg` 收集设计 HTML/JS 中内联的 spark、quote、panel、plus、chevron 等符号，由 `resvg` 光栅化并按当前色 tint（不再自绘图标路径）。三栏界面：笔记列表/搜索/标签·kind·状态·时效·信任筛选/排序、评审与待处理视图（待复核、过期、未核实、未信任、断链/歧义/块/嵌入环、索引异常）、**连续 Live Markdown 富文本编辑 + 源码模式**（单一无边框编辑表面实时解析标题/段落/列表/任务/代码/引用/行内格式，再加阅读态表格/分隔线/嵌入渲染；未识别语法与原始 HTML 按原文保留）、反向链接面板、完整/邻域链接图谱、块引用只读嵌入与环/缺失诊断、元数据/时效编辑与人工核实、信任评审（AI 与人工来源明确区分）、保存冲突/外部修改检测（不静默覆盖，支持重新加载/查看差异/保留我的副本/取消）、AI 租约提示与接管、移动回链报告、直接删除二次确认并明确不可恢复、归档、HTML 导出按钮、通知中心与设置页。
- **桌面 UI 重构（2026-12-19）**：按 [design/note-editor](design/note-editor/README.md) 把原生 egui 界面重做为深色单色「墨台」主题：去掉系统标题栏，自绘 34px 顶栏（图标导航、标签栏、最小化/最大化/关闭按钮与拖动/双击标题栏）、多标签栏（笔记/链接图谱/空标签页、标签管理、右键关闭菜单、拖拽排序、关闭/重开）、可拖拽调宽/收起/双击复位的分组书库与两级「筛选笔记」评审分类（方向键/Enter/Esc/Home/End）、居中 720px 连续富文本编辑与阅读态脉络、650ms 防抖自动保存、全幅自由链式 3D 星图（无固定中心节点）、无遮罩通知与设置弹窗、个人核实与笔记信息弹窗、带关键词高亮的搜索弹层；笔记树始终按库内原始顺序显示，点击同组笔记只改变高亮，不再把选中项移到组首。原有信任评审、冲突保护、移动/归档/删除、后台设置等能力仍可达；设计稿同步记录了原生扩展与剩余差异（完整测试与截图口径见实施状态 §8）。
- **M4 桌面后台能力**：
  - **HTTP MCP（桌面托管）**：`note-mcp::http` 实现 Streamable HTTP 单端点 `POST /mcp`（stateless；GET/DELETE 返回 405），复用同一套工具与 `note-core`；Bearer token 必需且常量时间比较、错误与日志不泄露；默认绑定 `127.0.0.1`、默认只读，写权限需在设置中显式开启；支持 rustls PEM TLS，非 loopback 绑定必须配置 TLS 或显式声明位于可信 TLS 反向代理后；令牌可生成/查看/复制/轮换，HTTP 启停/重启失败回滚到旧设置与服务。
  - **后台运行时 `note-runtime`**：本机设置与巡检状态存放在用户配置目录（**不写入 vault 的 `.note/config.toml`**）；`notify` 文件监听与防抖（忽略 `.note`/缓存）；后台巡检按本机时区墙钟调度（每日固定时间或间隔）、错过调度最多补跑一次、按稳定 finding key 去重、恢复后可重新通知、可暂停系统通知、可按范围开关；系统通知默认仅摘要/数量，可选包含标题；应用内通知中心持久化；开机自启适配（`--hidden`）与托盘驻留判断；HTML 导出为自包含安全文档（转义原始 HTML、CSP 禁止脚本、不加载远程资源，显示时效/信任/核实者）。
  - **桌面集成**：系统托盘（`tray-icon` + `muda`，自绘 RGBA 图标）提供打开窗口、HTTP/巡检状态、暂停/续通知、退出；后台能力开启时关窗隐藏驻留，全部关闭时关窗退出；显式退出停止 HTTP、巡检线程与监听；`--hidden` 支持自启隐藏启动到托盘；设置页管理 stdio/HTTP、令牌、地址端口、TLS 路径、写权限、自启、巡检、通知与应用内偏好。
- **M5 性能与检索调优（2026-12-19 首轮）**：新增可复现合成基准 `note-bench`（默认 2000 篇、约 4.96 MiB、release profile、固定质量用例 18 项）与追溯记录；在保持检索结果/过滤/排序/信任/时效/源文件权威语义不变的前提下，优化广命中搜索（候选按原始分/path 排序后提前终止，只回源 Top-K 必要候选；候选级诊断只覆盖预检或回源的候选并以回归测试锁定）、链接图谱索引化、增量对账仅在图输入变化时重建/重写图谱、全量重建 add-only 与状态复用、桌面搜索复用核心命中且保持原警告文本与租约摘要、base 刷新复用同一图谱。合成基准中位数为：核心广命中端到端 737.43→197.68 ms（3.73×）、`search_in_generation` 534.29→5.71 ms、`reindex` 1905.86→660.56 ms（2.89×）、单篇增量对账 1094.87→244.47 ms（4.48×）、桌面 base 刷新 2698.35→1354.14 ms（1.99×）、桌面 `search_notes` 宽命中 1316.59→767.22 ms（1.72×），低命中/无变更路径无实质回退。详见 [M5 性能与调优](docs/M5_PERFORMANCE.md)。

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

- 目标平台：Windows、Linux、macOS。核心三平台文件系统 CI 已真实验证（历史运行记录见状态文档 §6.1）；M3/M4 新增 GUI/托盘/HTTP/后台运行时后，三平台最终结果见状态文档 §6.1；Windows 原生桌面/托盘/Toast/自启/HTTP 真实 DSH 已实机验收，Linux/macOS 真实桌面交互未人工验收（详见状态文档 §3.1、§5、§7）。
- 当前运行时不依赖外部数据库、Node、Python 或 WebView；GUI、托盘、后台运行时和 HTTP 传输均为 Rust 实现。
- 默认按需运行；后台驻留、开机自启与巡检由用户显式开启；后台能力只存在于桌面应用进程运行期间，显式退出全部停止。

## 当前不做什么 / 已知实现边界

- 不做内容治理、自动去重、语义合并或清理套件。
- 不做内置版本历史/撤销，不自动 Git 提交，不把会话当备份；恢复依赖外部备份或手动 Git。
- 不做多用户协作、云端同步、跨设备同时写入或 CRDT。
- 不做向量检索、知识图谱数据库、自动事实核查或移动端 App。
- 不做回收站、软删除或恢复；删除是直接删除。
- **M5 首轮边界**：本轮只做固定合成基准、检索质量回归与有测量依据的热点优化，不修改检索 OR 口径/权重、不做压力测试、未测峰值 RSS、未对真实个人库标定；桌面 base 仍由列表与 doctor 各自读取全库一次，搜索弹层仍在 UI 线程同步执行，其他逐帧/空闲轮询热点未处理。真实库标定、三平台 CI 回归与生产发布均待后续安排。
- **桌面 MVP 边界**：编辑态为连续 Live Markdown 富文本所见即所得（单一 `TextEdit` 保留原始 Markdown，自绘 layouter 实时隐藏语法标记并渲染标题/段落/列表/任务/引用/代码/行内样式；不是独立编辑器控件库）；复杂表格尚无专用实时控件，编辑态保留原始 Markdown 竖线语法，阅读态按块完整渲染；图片/附件只显示占位不加载、不打开；嵌入支持笔记/块/标题，不支持媒体嵌入；同笔记标题链接不自动滚动；仅 HTML 导出，无 PDF；系统通知的真实点击跳转未接入，应用内通知点击可跳转；Windows 上的 Toast 因未注册安装包 AUMID，系统归属显示为 Windows PowerShell（标题仍为 note 巡检，正文默认仅摘要/数量）。列表/全文搜索/体检/图谱/反向链接/重建索引与手动“立即运行巡检”均走后台线程，不阻塞 UI；搜索弹层内联查询为同步调用；托盘被 OS 静默移除的极端情况无法感知。Windows 原生窗口/托盘/Toast/自启已实机验收；Linux/macOS 真实桌面交互未人工验收。完整清单见 [IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) §5、§7。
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
| [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) | M0–M4 实施与验证状态（含 M5 首轮）：M3/M4 阶段 271 项、当前 278 项本地测试、Windows 实机验收与修复、三平台 CI、真实 DeepSeek Harness 证据、验收对照与已知限制、§8 桌面 UI 重构验证及 §9 M5 首轮 |
| [docs/M5_PERFORMANCE.md](docs/M5_PERFORMANCE.md) | M5 首轮性能与检索调优：合成基准 `note-bench`、基线/复测中位数、核心与桌面改动、278 项本地验证及剩余边界（无真实库样本、未发布生产版本；最终代码提交 `e5a0a0e` 的三平台 CI 全绿，见状态文档 §6.1） |
| [design/note-editor/README.md](design/note-editor/README.md) | 桌面端深色单色设计稿：交互原型说明、最新一轮原生实现同步、回写到设计图的扩展与仍未实现的差异。 |
| [docs/MCP_CLIENT_SETUP.md](docs/MCP_CLIENT_SETUP.md) | stdio 与桌面托管 HTTP MCP 手动开启、客户端配置、规则模板、协议版本、TLS 与错误恢复 |
| [docs/M3_M4_INTERFACES.md](docs/M3_M4_INTERFACES.md) | M3/M4 实施期内部接口契约（note-mcp HTTP、note-runtime、note-desktop）与实现偏差记录 |
| [docs/mcp-client-config.example.json](docs/mcp-client-config.example.json) | MCP 客户端配置占位示例 |
| [AGENTS.md](AGENTS.md) | 面向 AI agent 的通用协作规则，以及指向 `docs/` 的渐进式加载索引 |

## 开发状态与验证

- **M5 首轮前本地验证（2026-12-19，Windows；`rustc`/`cargo 1.100.1`，历史口径）**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 通过；当时 **271 项测试通过**（核心 38、CLI 12（CLI/MCP 5 + 崩溃/故障注入 7）、MCP 17（协议 6 + HTTP 传输 11）、`note-runtime` 85（单元 53 + 集成 32）、`note-desktop` 119（单元 95 + 桌面逻辑/集成 6 + 无窗口 egui 渲染 1 + 审查/实测修复回归 17））；诊断详见 [IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) §3、§8。其中 watcher 防抖突发合并用确定性 worker 通道回归，真实 OS 监听测试只要求实际收到事件，不再依赖 macOS FSEvents 的批次时序。
- **三平台 CI**：实机修复后最终提交 `abbe0ec` 的 [run 50194697534](https://github.com/sorbte/note/actions/runs/50194697534) **Windows、Ubuntu、macOS 全部 success**（fmt、clippy、全部测试；Windows 254 passed / Ubuntu 252 / macOS 252；此前 `50192220250` 三平台成功为 253/251/251）。期间 macOS CI 曾暴露 watcher 防抖单测假定 FSEvents 批次时序而偶发失败，已改为确定性 worker 突发合并测试，真实 OS 监听只断言收到事件；最终纯文档提交由同一 CI 继续验证，详见状态文档 §6.1。
- **M5 首轮与 watcher 测试稳定化的三平台 CI（2026-12-19）**：提交 `5e3336c` 的 [run 50449586677](https://github.com/sorbte/note/actions/runs/50449586677) 中 Windows、Ubuntu success，macOS 在 `note-runtime` 的 `watcher::tests::dot_note_cache_and_temp_writes_are_ignored` 失败：真实 FSEvents 会把被忽略的子写入合并为目录级/迟到事件，不能假设 900 ms 内绝无事件。修复提交 `e5a0a0e` 把“忽略写入不产生事件”的严格断言移到确定性 `worker_loop` 测试，真实 OS watcher 测试只要求收到相关写入事件（与既有突发合并测试同一方案）；其 [run 50450483369](https://github.com/sorbte/note/actions/runs/50450483369) **Windows、Ubuntu、macOS 全部 success**：Windows 278 passed、Ubuntu 277、macOS 277，三平台 0 failed（非 Windows 少 2 个 Windows 专属测试、多 1 个 Unix 专属租约路径测试）。本地基准与真实窗口验收仍只在 Windows；最终文档提交由同一 CI 继续验证。
- **桌面 UI 重构验证（2026-12-19，Windows）**：以真实 eframe 窗口（非无头 mock）渲染并截取 1440×900、1280×800 与 1000×640 截图，逐屏对照 [设计稿](design/note-editor/README.md) 的 editor / graph / notifications / settings 及扩展的筛选、搜索高亮、标签右键菜单、侧栏调宽等状态；设计稿经 `look_design` 与 `check_design` 在 1440×900、1280×800 的 4 屏 × 2 尺寸复核无溢出/遮挡。图标替换后再次抓取 editor/read/graph/notifications/settings/filter/search/tab-context/resized/more 十屏，确认使用设计原稿齿轮、铃铛、盾牌、文件夹、Tabler 箭头及自绘风格的 `ic-note-spark` 等原始符号；`ui_icons` 2 项单测覆盖全枚举映射符号均可从原 SVG 光栅化且非空。第四轮按用户实窗反馈补齐所有启用可点击控件的指针手型（`PointingHand`）与按下反馈：全局 `interact_cursor` 覆盖 egui 标准 Button，统一 `hand_cursor`/`press_feedback` 覆盖自绘行与按钮（`text_button` 去掉会压掉 hover 的显式 fill 写法），并在真实 eframe 窗口中用 Win32 鼠标移动、按下/松开和 `GetCursorInfo` 对比系统手型句柄，实测顶栏图标/标签/窗控/筛选弹层/搜索结果/书库行等目标显示手型、悬停与按住时背景亮度不同；`ui_theme` 2 项单测回归手型仅在指针悬停于响应区域时生效及主题开启 `interact_cursor`。`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 通过（269 passed，第四轮当时口径）。第五轮按用户提供的参考 3D 知识星图将图谱从固定的单中心 hub 布局改为无中心、按标签锚点聚类的自由链式力导向星图：`ui_graph.rs` 对 `GraphLayout::Circle`（设置持久化键沿用 `circle`，菜单显示「自由链式」）用确定性 3D 力导向求解（标签组 3D 锚点 + 节点高度展开 + 节点排斥 + 链接弹簧 + 组锚点拉回，按质心归一化并按结构签名缓存）；`hub_index`/「中心节点」/「回到中心」与所有单中心放大、标签特权全部移除，节点大小与光晕按实际链接数；详情卡只列真实邻居；缩放范围扩为 0.5–3.0 并移除节点到画布边缘的硬夹取，拖动/倾斜/放大时节点可自然移出视口；网格布局也不再把某个节点放在原点。`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 全部通过（271 passed，`note-desktop` 119 = 单元 95 + 桌面逻辑/集成 6 + 无头 1 + 回归 17；`ui_graph` 7 项测试覆盖无中心、顺序无关、安全区、标签聚类、链接参与布局、单/双节点与 35 节点、缓存签名等）。真实 eframe 窗口重开图谱并用真实鼠标拖动验证，截图见 `target/ui-qa-v5/`（`graph-open.png`、`graph-dragging.png`、`graph-rotated.png`），中心为空、无固定中心星、拖动可 3D 旋转，详见状态文档 §8.8。截图仅为临时视觉验收产物，不进入版本库。
- **Windows 实机验证**：在隔离临时 vault 上用真实 `note-desktop` 原生窗口完成编辑/保存/退出确认、搜索/图谱/评审、HTTP 启用与令牌/写入、巡检通知、托盘隐藏/恢复/暂停/退出、真实 Windows Toast、开机自启注册/取消、按注册命令模拟登录的隐藏启动（`--hidden` 真实窗口不可见后由托盘恢复）；期间发现并修复 4 个真实缺陷（自启丢失 vault/cache/config 参数、未注册 AUMID 导致 Toast 被系统静默丢弃、`--hidden` 未真正隐藏窗口、手动“立即运行巡检”同步阻塞 UI）；详见状态文档 §3.1、§5.4–§5.5。
- **真实 AI 客户端验证**：DeepSeek Harness（`@deepseek-ai/dsh-mcp-client`，真实 `deepseek-flash`）stdio 会话验证检索/读取、**未点名工具时自主先调用 `note_search`** 与 create→verify→trust→search→read；另通过桌面托管 `streamable-http` 完成只读检索（`session-7a9b1452-09fe-4ff1-bdd0-eaf0651ae464`，回答 `beta-token`）与写入评审读取闭环（`session-27232ac9-0138-49e2-801b-55ffc9804123`，独立 CLI 核对 `id=01MA350FMTB911CXW0WYZBA009`、trusted、verified_by=ai）；详见状态文档 §6.2–§6.3。
- **M5 首轮本地验证（2026-12-19，Windows，release；未发布生产版本）**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 通过，**278 passed / 0 failed / 0 ignored**（`note-core` 41、`note-bench` 2、`note-desktop` 121、`note-runtime` 85、`note-mcp` 17、`note-cli` 12；另有 1 项 `#[cfg(unix)]` 租约路径测试不在 Windows 运行）；`target/release/note-bench.exe --notes 2000 --repeats 7 --rebuild-samples 3` 质量用例 18/18、Top-1 12/12、MRR 1.0000，前后完整结果与限制见 [M5_PERFORMANCE.md](docs/M5_PERFORMANCE.md) §3–§6。未执行真实库标定或 RSS 采样；不发布生产版本，变更正常提交并由 GitHub Actions 三平台 CI 验证（结果见状态文档 §6.1）。
- **尚未完成/验证**：M5 真实个人库/查询标定、峰值内存/压力测试、三平台 CI 回归及已识别的剩余热点（见 [M5_PERFORMANCE.md](docs/M5_PERFORMANCE.md) §6，如 base 单次快照、搜索弹层后台化）；Linux/macOS 原生桌面窗口/托盘/Toast/自启的真实桌面交互未人工验收（对应自动化/无头测试在 CI 运行）；真实外链浏览器打开、真实登出/重新登录系统、系统通知点击跳转未验证/未实现；PDF 导出、附件/图片内联渲染、表格专用实时富文本编辑控件未实现（属后续增强或已知边界；编辑态表格保留 Markdown 源文本）；模拟掉电不等同物理断电测试；真实模型未单独调用 move/delete/lease。UI 重构仍在后续迭代的设计稿能力：自定义悬浮滚动条、筛选二级约 180ms 离开延迟与左栏拖拽超限时 50% 调光/提示文案、左栏分隔条键盘 Home/End/Enter、按标签/kind/状态/时效/信任的高级筛选排序入口。本轮真实窗口截图已覆盖自绘顶栏/连续富文本编辑/阅读/图谱/通知/设置/筛选/搜索高亮/侧栏调宽/标签右键菜单；第四轮对主要可点击区域做了真实鼠标指针/按住抽查，仍未对每个按钮逐一录制点击回放。

欢迎在遵守 [AGENTS.md](AGENTS.md) 与项目文档的前提下参与贡献；提交前请确保不包含本地路径、个人信息、密钥、个人数据或临时生成物。
