# 实施与验证状态（M0–M4，含 M5 首轮）

> 更新日期：2026-12-19（§8 桌面 UI 重构）。对应口径：[ARCHITECTURE.md](ARCHITECTURE.md)、[M0_DECISIONS.md](M0_DECISIONS.md)、[ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md)、[M3_M4_INTERFACES.md](M3_M4_INTERFACES.md)、[桌面设计稿](../design/note-editor/README.md)。
>
> **范围声明**：已完成 M0（口径冻结、CI、验收用例映射）、M1–M2（`note-core`、`note` CLI、stdio MCP）、M3（纯 Rust 原生桌面应用 `note-desktop`）与 M4（桌面托管的 HTTP MCP、`note-runtime` 后台设置/监听/巡检/通知/自启适配、托盘集成、HTML 导出）。M3/M4/UI 重构阶段本地 Windows 自动化测试 **271 项**通过（M3/M4 交付时 254 项；2026-12-19 桌面 UI 重构、四轮反馈修复与自由链式图谱调整后新增 17 项；历史 §3 的 254 项记录保持当时口径）；加入 M5 首轮 7 项后**当前 278 项**通过（另有 1 项 `#[cfg(unix)]` 租约路径测试不在 Windows 运行）。M5 已完成可复现合成基准、固定检索质量门槛与首轮核心/桌面热点优化（本地 278 项测试通过，详见 §9 与 [M5_PERFORMANCE.md](M5_PERFORMANCE.md)），尚无真实个人库/查询样本，不宣称 M5 最终验收；不发布生产版本，代码与文档正常提交并推送 GitHub Actions 验证（三平台结果见 §6.1）。2026-12-18 在 Windows 隔离临时 vault 上完成了**真实原生窗口**编辑/保存/退出确认/搜索/图谱/评审/设置/通知中心操作，实测托盘隐藏/恢复/暂停/退出、真实 Windows Toast、开机自启注册/取消与按注册命令模拟登录的 `--hidden` 启动，并用真实 DeepSeek Harness 经桌面托管 HTTP 完成只读检索与写入评审读取闭环。2026-12-19 依据 [桌面设计稿](../design/note-editor/README.md) 完成深色单色界面重构，并以真实 eframe 窗口截图与设计稿对照（§8）；同日第二轮按用户实窗反馈去掉重复的系统标题栏、把编辑改为连续 Live Markdown 富文本并补齐侧栏拖拽/标签右键与拖拽/筛选键盘/搜索高亮；第三轮按用户反馈把全部操作图标改为设计原稿原始 SVG 并经 `resvg` 光栅化，并移除笔记树的选中项置首重排（点击只改变高亮，同文件夹行序保持不变，见 §8.6）；第四轮按用户反馈补齐所有启用可点击控件的鼠标手型与悬停/按住反馈（见 §8.7）；第五轮按用户提供的参考星图把 3D 图谱从固定单中心 hub 改为无中心、按标签聚类的自由链式力导向布局（见 §8.8）。仍未人工验收/未实现：Linux/macOS 的真实桌面窗口、托盘、系统 Toast 与真实登录会话；真实外链浏览器打开；系统通知点击跳转；物理断电硬件测试；真实模型单独调用 move/delete/lease。详见 §3.1、§5、§7、§8。

## 1. 已实现内容

| 范围 | 实现位置 | 说明 |
|---|---|---|
| 领域模型、配置、时钟 | `crates/note-core/src/{model,config,clock,error}.rs` | 笔记元数据、三态字段补丁、IANA 时区下的 `today`、可注入 `Clock`、稳定错误码。 |
| Markdown 与存储 | `crates/note-core/src/{markdown,store,path_safety,platform,lock,fault}.rs` | frontmatter 拆分/校验/未知字段保留、正文 BLAKE3 摘要与整文件 revision、CRLF 保留、路径与链接/reparse point 约束、跨进程锁（超时 `BUSY`）、原子替换与直接删除；Windows `MoveFileExW(REPLACE_EXISTING \| WRITE_THROUGH)`；Unix `rename` 后 best-effort fsync 父目录；首次持锁清理孤儿 `.note-tmp-*.tmp`。 |
| 应用服务 | `crates/note-core/src/service.rs` | `create/read/update/append/verify/trust/move/delete`、人工入口 `adopt`、创建与两阶段删除幂等、pending 恢复重验租约/revision、`superseded_by` 环检测、人工写使租约失效；幂等日志在 `<vault>/.note/idempotency/`。 |
| 链接与图谱 | `crates/note-core/src/{links,links_store}.rs` | 标准相对链接、wikilink、块引用、嵌入、标题/块 ID、反向链接、图谱、歧义/缺失/嵌入环诊断；`note_move` 尽力改写入站链接并逐篇报告失败；doctor 检查相对附件引用。 |
| 检索与缓存 | `crates/note-core/src/{index,search}.rs` | Tantivy 0.27.0 + `tantivy-jieba` 0.21.0；独立代码 analyzer；generation + `CURRENT`；增量对账、严格全量哈希、缓存删除/损坏重建；成功对账/重建后清理孤儿/旧 generation；搜索命中回源校验路径仍在 vault 内；默认过滤、`omitted_*` 独立计数、源文件再校验；返回时效、核实者及信任评审信息。 |
| 租约 | `crates/note-core/src/lease.rs` | TTL 惰性过期、fencing token、`LEASE_HELD`/`LEASE_LOST`、人工接管/保存/移动/删除使旧 token 失效；`.note/leases/`；记录不可写时 `.revoked` fail-closed 标记并警告。 |
| 维护命令 | `crates/note-core/src/doctor.rs`、`crates/note-cli` | `note doctor`/`doctor --check`、`reindex`、`index status`、`graph`、`backlinks`、`adopt`、配置/租约/人工入口命令；`doctor` 报告相对附件引用失效。 |
| MCP stdio | `crates/note-mcp`、`note mcp` | 行分隔 JSON-RPC 2.0；`initialize`/`notifications/initialized`/`tools/list`/`tools/call`；9 个 `note_*` 工具；`instructions` 与双输出；默认关闭、`read-only`/`create-only`/`read-write`；`note_create` 拒绝 `path`，省略 `--mode` 保留已有模式。 |
| MCP HTTP（M4） | `crates/note-mcp/src/http.rs`、`crates/note-mcp/tests/http_transport.rs` | 桌面托管的 stateless Streamable HTTP 单端点 `POST /mcp`；复用 `server::handle_message` 与全部工具/权限语义；必须 `Authorization: Bearer <token>`，常量时间比较，401 带 `WWW-Authenticate`，错误/日志不泄露令牌；请求 `200` JSON、通知/响应 `202`、GET/DELETE/其他方法 `/mcp` `405 + Allow: POST`、其他路径 `404`、坏 JSON `400`、错误 Content-Type `415`、body > 2 MiB `413`；默认只读由调用方传 `ReadOnly`，写开启传 `ReadWrite`；rustls PEM TLS；非 loopback 无 TLS 且未显式 `allow_remote_without_tls` 拒绝且不监听；`HttpServerHandle::{start,local_addr,is_running,shutdown}` 同步就绪、shutdown 等端口释放。 |
| 后台运行时（M4） | `crates/note-runtime/src/{lib,settings,http_host,patrol,notifier,autostart,watcher,export,error}.rs` | `DesktopRuntime` facade；本机配置 `desktop-settings.toml` 与巡检状态 `patrol-state.json` 存在本机配置目录（测试可 `--config-dir`），不写 vault `.note/config.toml`；设置原子读写、未知字段保留、校验；HTTP 启动/停止/重启、失败回滚旧设置/旧服务与状态事件；文件监听防抖、忽略 `.note`/缓存、优雅关停；巡检复用 `doctor`/派生时效规则，按本机时区每日/间隔调度，错过最多补跑一次，finding key 去重、恢复后可重新通知，范围开关、暂停、最近运行、应用内通知中心；系统通知默认仅摘要/数量，`include_titles_in_notifications` 才带标题，失败不阻断运行；自启后端 `auto-launch`（当前可执行文件 + `--hidden`）；安全 HTML 导出（转义原文 HTML、CSP、不加载远程资源、显示时效/信任/核实者/来源）。 |
| 桌面应用（M3 + M4 UI） | `crates/note-desktop/src/**`、`tests/{desktop_logic,headless_ui}.rs` | eframe/egui 0.38.1 原生应用（glow，无 WebView）。三栏 UI：列表/搜索/筛选/排序；评审视图（待复核/过期/未核实/未信任/链接与块/索引异常）；块级 WYSIWYG + 源码模式（标题/段落/列表/任务/代码/引用/表格/分隔线/链接/wikilink/块 ID/块引用与嵌入；原样保留未编辑块与未知语法/原始 HTML）；反向链接面板；全库/邻域图谱（自由链式/网格、孤立/断链/标签过滤）；嵌入只读展开与缺失/环诊断；元数据/时效/核实/信任评审（人工入口 `human`，AI 来源独立展示）；保存/核实/信任/归档/移动/直接删除/纳管；冲突检测与重新加载/差异/保留副本/取消；AI 租约提示与接管；设置页（stdio 模式、HTTP 地址端口令牌写入/TLS/可信代理确认/状态错误、自启、托盘驻留、巡检时间/间隔/范围、系统/应用内通知、标题开关、暂停恢复、立即运行、最近运行）；通知中心与跳转；托盘（`tray-icon`/`muda`，RGBA 自绘）与关窗驻留/显式退出；HTML 导出到 `<vault>/exports/<净化标题>.html`；`--vault/--cache-dir/--config-dir/--hidden`。 |
| 桌面 UI 重构（2026-12-19） | `crates/note-desktop/src/{ui_theme,ui_icons,ui_live_edit,ui_shell,ui_search,ui_workspace,ui_notes,ui_rich,ui_right,ui_overlays,ui_graph,ui_notifications,ui_settings}.rs`、`crates/note-desktop/assets/{icons.svg,inline_icons.svg,README.md}`、`design/note-editor/` | 「墨台」深色单色主题（色阶/系统字体族；全部操作图标为设计原稿 SVG 经 `resvg` 光栅化）；自绘 34px 顶栏（含窗口按钮与拖动）+ 一体化三标签工作区 + 分组书库（顺序稳定、点击不重排）+ 两级评审筛选（键盘可用）；720px 连续 Live Markdown 编辑/阅读纸面；右侧脉络/反向链接；真实 650ms 防抖自动保存（仅窗口应用启用，空标题/冲突/弹窗时禁用）；全幅 3D 透视自由链式星图（无固定中心节点、3D 力导向聚类、旋转/缩放/详情卡、旧筛选收纳菜单）；通知/设置/笔记信息/个人核实/信任评审/移动/删除弹窗与更多菜单；原能力通过新入口仍可达。 |
| CI | `.github/workflows/ci.yml` | 三平台 Windows/Ubuntu/macOS fmt、clippy、test；Ubuntu 增装 eframe/tray-icon 原生库后编译整个 workspace（含 GUI crate）。 |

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
cargo run -p note-desktop -- --vault "<VAULT_PATH>"
```

- 桌面应用入口：`note-desktop [--vault <DIR>] [--cache-dir <DIR>] [--config-dir <DIR>] [--hidden]`；缺省 vault 为 `NOTE_VAULT` 或当前目录。`--hidden` 以隐藏窗口启动以驻留托盘；如果当前环境托盘不可用，程序自动显示窗口以免成为不可操作的后台进程。
- 首次启动全部后台与 HTTP 开关默认关闭，关闭窗口即退出；在设置页显式开启 HTTP、巡检/通知、自启或托盘驻留后关窗隐藏到托盘驻留；顶栏或托盘“退出”调用 `DesktopRuntime::shutdown` 停止 HTTP、巡检调度、监听/通知并退出进程。
- 缓存默认位于操作系统用户缓存目录；`--cache-dir "<CACHE_ROOT>"` 或 `NOTE_CACHE_DIR` 覆盖缓存根目录。`--vault` 可用 `NOTE_VAULT`。
- stdio MCP 默认关闭。手动开启（CLI `config set-stdio` 或桌面设置页）后由 AI 客户端启动 `note mcp --vault "<VAULT_PATH>"`，不要求桌面应用运行；`--mode` 关闭再开启不会重置已有模式。
- HTTP MCP 默认关闭且默认只读，仅在桌面设置页开启并需要非空 Bearer 令牌；监听地址默认 `127.0.0.1:8790`，可改端口/地址，写权限需显式开启；桌面设置页可生成/复制/轮换令牌并查看状态。HTTP 需桌面应用运行；当前单进程对应一个 `--vault`，没有应用内切换 vault 的 UI，换 vault 请退出后以新 `--vault` 重启（退出会停止旧服务）。
- 本机桌面配置默认在操作系统用户配置目录（`directories` 的 `ProjectDirs` 路径；测试/隔离用 `--config-dir`），包含 `desktop-settings.toml` 与 `patrol-state.json`。**令牌以本机设置文件形式保存**（Unix 设 0600；Windows 依赖用户配置目录 ACL），不在 vault 中，不是操作系统密钥链；请保护该配置目录，不要把令牌/设置文件提交或同步。stdio 开关属 vault 配置 `.note/config.toml`。
- 桌面设置页的 “HTML 导出” 写到 vault 下 `exports/<净化标题>.html`（覆盖同 slug 文件；不写任意路径）。只有应用内通知的点击跳转；系统通知只是摘要提醒。
- 运行时状态目录 `.note/locks/`、`.note/leases/`、`.note/idempotency/` 与 vault 内 `exports/`（如使用导出）均不应作为需要同步的笔记内容；`.note/` 已被 `.gitignore` 忽略，`exports/` 是否纳入版本管理由用户自行决定。

## 3. 本地实际验证记录

验证环境：本地 Windows，`rustc 1.100.1`、`cargo 1.100.1`；时间 2026-12-18（Asia/Shanghai）。以下为本地执行记录，不等同于三平台 CI 或真实桌面人工验收。

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过（无告警；移除未使用 workspace 依赖后复核） |
| `cargo test --workspace --all-targets` | **通过：254 个测试，0 失败、0 忽略** |

测试分布（Windows；下表和 §3 其余记录为 2026-12-18 M3/M4 交付时 **254 项**的历史口径；2026-12-19 桌面 UI 重构、反馈修复及自由链式图谱调整后为 **271 项**，分布见 §8.8；§8.3 为第二轮时的 267 项、§8.7 为第四轮时的 269 项口径；加入 M5 首轮 7 项后当前为 **278 项**（另有 1 项 `#[cfg(unix)]` 测试在 Windows 跳过），分布与验证见 §9）：

| Crate/测试 | 数量 | 覆盖概要 |
|---|---:|---|
| `note-core` | 38 | 存储/锁/原子替换、Markdown/模型、链接图谱、服务与 adopt、搜索/缓存对账/外部编辑、移动/删除/租约；含 2 个 Windows 专项与 1 个 Unix 专项目标。 |
| `note-cli`：`cli_and_mcp`(5) + `crash_recovery`(7) | 12 | CLI/真实子进程 stdio、外部编辑/信任失效、租约、冲突；7 项 debug-only 模拟掉电/故障注入（临时文件、替换、模拟丢 rename、删除 pending/unlink、移动前后、索引 commit/generation 切换、租约双写失败）在新进程恢复并清理孤儿。 |
| `note-mcp`：`protocol`(6) + `http_transport`(11) | 17 | 原 M2 协议/权限/错误；真实 TCP/TLS HTTP：401 无/错令牌、错误 scheme/篡改、只读全部写工具 READ_ONLY、写开启 create/update 与 revision 冲突、initialize 版本回退、tools/list、通知 202、未知方法/工具、GET/DELETE/PUT 405、非 /mcp 404、Content-Type 415、>2MiB 413、空 token/TLS 畸形/非 loopback 无 TLS 拒绝、rcgen 自签 HTTPS 握手、shutdown 后端口释放、与直接 core/stdio 共用 vault、6 并发写恰 1 成功。 |
| `note-runtime` | 85 | 单元 53 + `settings_runtime` 13 + `http_hosting` 4 + `patrol_flow` 10 + `export_html` 4 + `watcher_runtime` 1：设置原子/未知字段/校验/不写 vault、令牌 Debug 脱敏、巡检只读/范围/去重/恢复重报/补跑一次/暂停/标题不泄/通知失败/持久化/调度线程、请求式手动巡检（非阻塞/合并/串行/shutdown）、真实 TCP HTTP 启停/令牌轮换/只读→写入/失败回滚/端口释放、监听防抖（worker 突发合并确定性测试）/忽略 `.note`/shutdown、HTML 注入转义/CSP/来源信息/精确目标路径、自启完整参数（`--hidden --vault --cache-dir --config-dir` 绝对路径/空格/无 token/缓存根往返）与 Windows 通知不设未注册 AUMID。 |
| `note-desktop`：单元 78 + `desktop_logic` 6 + `headless_ui` 1 + `review_fixes` 17 | 102 | 块解析/原样保留/未知语法与 raw HTML/任务/表格对齐/往返、源码⇄块切换；冲突/外部修改/保留副本、租约/人工保存/接管、元数据/核实/信任 human、筛选/评审/图谱偏好、设置/HTTP 状态/导出；无窗口驱动真实 `egui::Context::run_ui` 渲染 `NoteApp::render_ui` 全视图/模式/冲突/租约/设置/通知/归档；`review_fixes` 覆盖未保存保护、冲突副本保留元数据、代码围栏、删除幂等键、托盘不可用降级、跨日派生刷新、后台刷新 worker、设置草稿保留、异步手动巡检（请求立即返回、结果经 poll_events）与 `--hidden` 首次 `Visible(false)` 门控（只发一次、托盘不可用不隐藏、托盘打开取消门控）。 |

- 原 M0–M2 非 Windows 差异：2 个 `#[cfg(windows)]` 锁/目录联接测试在非 Windows 跳过，7 个崩溃测试仅 `debug_assertions` 构建包含（CI 三平台 debug 均运行）；其余原 56 项分布在三平台真实运行。M3/M4 新测试的跨平台计数见 §6.1。
- **桌面二进制进程级冒烟**（lead 实际运行，2026-12-18）：`note-desktop --help` 退出 0；不存在 vault 的启动退出 1 且不创建目录/配置；早期冒烟以 `--hidden` 启动存活 5 秒无 stderr（后来真实桌面测试发现其窗口其实可见，已修复并在 §3.1 复测为真正不可见）。

### 3.1 Windows 桌面、托盘、自启、Toast 与 HTTP 真实客户端实机验收（2026-12-18）

环境：Windows 桌面会话解锁，使用临时隔离 vault/cache/config 与单独构建的测试笔记；`note-desktop` 为本仓库 debug 二进制；驱动用自编 Win32 窗口助手（仅操作本次启动的测试窗口）与截图/注册表/CLI/HTTP 检查，证据截图保存在临时目录，不提交仓库。以下均为实际执行结果，不是无头模拟：

- **真实窗口编辑与保存**：打开测试笔记“Alpha 项目计划”（含标题、列表、任务、表格、代码块、wikilink、块 ID）；真实点击“阅读预览”和“Markdown 源码”切换成功；在源码编辑框点击、Ctrl+End、输入 `real gui save token gui-real-save-742`，确认磁盘尚未变化且界面显示“有未保存修改”；点击“退出应用”弹出“确认退出应用”对话框（保存并退出/放弃修改并退出/取消），点击“取消”后应用仍运行、修改与磁盘未覆盖；重新点击“保存”后磁盘文件包含该 token、CLI `note search --include-untrusted` 命中同一笔记且因正文变更回到 untrusted；退出确认、取消与真实保存链路成立。
- **搜索/图谱/评审/通知中心**：在真实搜索框输入 `beta-token` 后列表返回 Beta 研究记录与匹配片段；点击“链接图谱”显示 5 个笔记节点与链接边、布局/过滤；评审视图显示索引摘要及过期/未信任/未解析（未纳管）条目；外部新建未纳管文件后 watcher 在运行中刷新，待处理计数从 3 增至 7、通知中心未读数变化；通知中心列出每次巡检摘要、已读/全部已读、继续通知等控件，真实点击“继续通知”后配置 `notifications_paused=false`。
- **HTTP 启用与真实 DSH**：在真实设置页开启 HTTP、点击生成令牌、保存，配置写入本机 `config/desktop-settings.toml`、日志无令牌，`127.0.0.1:8790` 开始监听，页面/顶栏显示“HTTP MCP 运行中”；勾选“允许 HTTP 写入工具”并保存后配置 `write_enabled=true`。随后用 DeepSeek Harness `0.3.0-rc.3` 的 `@deepseek-ai/dsh-mcp-client` 以 `transport: streamable-http`、`url: http://127.0.0.1:8790/mcp`、Bearer 头连接**真实运行中的桌面 HTTP 服务**（临时 overlay，不改持久 profile；令牌不进入仓库/文档）：
  - 只读会话 `session-7a9b1452-09fe-4ff1-bdd0-eaf0651ae464`：真实模型未点名工具，自主调用 `mcp__note__note_search` → `mcp__note__note_read`，最终只回复 `beta-token`；DSH exit 0。
  - 写入会话 `session-27232ac9-0138-49e2-801b-55ffc9804123`：真实模型经 HTTP 调用 `note_search` → `note_create`（title“HTTP 真实模型写入验收”，body“cedar-walnut-8391 来自真实 DSH HTTP 写入”）→ `note_read` → `note_verify` → `note_trust` → `note_search` → `note_read`，最终回复“完成 cedar-walnut-8391”，exit 0。独立 CLI `note read --id 01MA350FMTB911CXW0WYZBA009` 确认 path `notes/http-真实模型写入验收.md`、正文一致、`trust=trusted`、`verified_by=ai`，默认 `note search cedar-walnut-8391` 命中 1；重启桌面后该笔记仍在真实列表中显示 trusted/AI 核实。
- **后台巡检/系统 Toast/托盘/退出**：真实设置页勾选启用后台巡检、系统通知、应用内通知并保存；触发两次新 finding 期间 `patrol-state.json` 的最近运行显示 `notified_system=true`、`system_notification_error=null`，应用内通知计数与通知中心更新，且默认摘要不含笔记标题。**修复前**虽然 `notified_system=true` 但桌面右下/右上均未出现 Toast（见 §5.4 缺陷）。修复 AUMID 后在新构建点击通知中心“立即运行巡检”，新 finding（total 6, new 1）完成后真实截图捕获 Windows Toast：归属“Windows PowerShell”，标题“note 巡检”，正文“巡检完成：共发现 6 个问题，其中新增 1 个。”；只发摘要、未带笔记标题。
- **托盘真实菜单**：在运行中窗口按 Alt+F4，Win32 `IsWindowVisible` 变 false、进程存活、HTTP 8790 仍可连接；从 Windows 系统托盘溢出面板识别到 note 自绘蓝底白纸图标；双击图标后窗口重新可见，状态栏/顶栏显示已恢复；右键图标捕获原生菜单：打开窗口 / HTTP MCP：运行中：http://127.0.0.1:8790/mcp / 后台巡检：已启用（每天 09:00）·最近… / 暂停通知（或继续通知）/ 退出。点击“暂停通知”后配置 `notifications_paused=true`；重新通过通知中心“继续通知”恢复；重新右键点击“退出”后进程退出、HTTP 端口关闭。旧构建与新构建均实测了托盘隐藏/恢复/暂停/退出。
- **开机自启注册/取消/模拟登录**：真实设置页勾选开机自启并保存：Windows `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 出现 `note` 值。**修复前**值为 `"…\note-desktop.exe" --hidden`（丢参数，见 §5.4）；修复后新构建实机保存得到 `"…\note-desktop.exe" --hidden --vault \\?\<TEMP_VAULT> --cache-dir <TEMP_CACHE_ROOT> --config-dir <TEMP_CONFIG>`；真实 GUI 取消勾选并保存后该注册项被移除。以同一注册命令用 `Start-Process` 模拟登录启动：**修复前**窗口实际可见（app 却自认隐藏）；修复 `--hidden` 门控后重建实测，进程存活、`winharness windows` 对该 pid 的可见窗口数为 0（真实窗口不可见）、HTTP 8790 在监听、同一 vault/config 生效；随后双击托盘图标，窗口变为可见并保持显示（不再被隐藏命令覆盖）。未执行真实的 Windows 注销/重新登录；以读取注册表完整命令并按其启动来模拟登录项行为。

## 4. 验收口径对照（详见 [ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md) §3–§4）

| 口径 | 当前结论 |
|---|---|
| A01、A02、A04、A05、A06、A10、A12 | M1/M2 自动化通过（stdio + 核心/CLI）；M3 桌面逻辑/无头测试覆盖人工核实/信任/评审/归档/新建/纳管/删除等流程（见 `desktop_logic.rs`/`headless_ui.rs`），Windows 实机已实际在原生窗口打开/编辑保存/搜索/图谱/评审/设置/通知中心（§3.1），但未对每一项按钮逐一人工点验；Linux/macOS 原生界面未人工验收。A01/A05 等真实 AI 会话证据见 §6.2；A12 的 GUI 删除二次确认/幂等键逻辑由测试覆盖。 |
| A03 | 核心/stdio 信任可见性与旧 revision 冲突通过；GUI 保存元数据/正文后下一次搜索可见、旧 revision 不覆盖人的修改由 `desktop_logic` 真实临时 vault 集成测试覆盖；Windows 实机源码编辑+保存已实测（§3.1），但元数据表单保存、旧 revision 冲突对话框、外部修改冲突选择等未逐项在真实窗口人工点验。 |
| A07 | 无后台能力关闭即退出、后台能力开启关窗隐藏、显式退出停止 HTTP/巡检/监听、`--hidden` 已由 **Windows 实机**验证（§3.1：Alt+F4 隐藏驻留、HTTP 端口继续监听；原生托盘双击恢复；托盘退出停止进程与端口；`--hidden` 真实窗口不可见后由托盘恢复；自启注册/取消）。真实 Linux/macOS 托盘/窗口与真实系统注销/重新登录未人工验收；stdio stdout 纯净由原测试覆盖。 |
| A08、A09、A13、A14、A15 | 原覆盖 + M3/M4 新增：HTTP 401/只读/写入/TLS/非 loopback 拒绝/并发；运行时巡检只读/去重；桌面块往返/未编辑原文保留/原始 HTML 不执行/外链协议校验/图片不加载/嵌入环诊断/冲突不静默覆盖；三平台 CI 结果见 §6.1；Windows 实机已验证原生窗口预览/源码切换、真实保存、搜索/图谱/评审、真实 DSH HTTP 只读与写入评审检索读取（§3.1）。A13 的 Windows 共享锁部分失败与 MCP 进程层 `failed` 非空分支限制仍在；Linux/macOS 原生桌面未人工验收。 |
| A11、A17 | A11 三平台 CI 记录见 §6.1；A17 的巡检调度/只读/去重/通知摘要/暂停/自启适配/托盘逻辑已自动化测试，并在 **Windows 实机**验证真实 Toast、自启注册/取消、按注册命令模拟登录的隐藏启动、托盘菜单暂停/恢复/退出（§3.1）。真实系统注销/重新登录、Linux/macOS 真实桌面环境、系统 Toast 点击跳转（未接入）与真实系统浏览器打开未人工验收。 |
| A16 | M5 首轮已引入可复现合成基准 `note-bench` 与固定检索质量门槛（18 项全通过），并完成核心检索/图谱缓存/桌面刷新与搜索映射的首轮优化；仍无真实库样本标定、压力测试与 RSS 采样，详见 §9 与 [M5_PERFORMANCE.md](M5_PERFORMANCE.md)。 |

## 5. M3/M4 已验证实现边界（必须如实向用户说明）

### 5.1 桌面编辑器与界面

- **连续 Live Markdown 富文本编辑**（2026-12-19 按用户实窗反馈替换原块级编辑框）：编辑态是单一无边框 `TextEdit`，底层保留原始 Markdown 文本，`ui_live_edit.rs` 的 layouter 每次重排都重新解析：标题/段落/引用/无序与有序列表/任务项/围栏代码块/分隔线/粗体/斜体/删除线/行内代码/链接/wikilink 直接以样式显示，Markdown 标记在视觉上隐藏（光标与选区仍按原生字符索引工作）；任务方框、列表圆点、引用竖线、标题发丝线与分隔线按 galley 实测位置自绘；Ctrl+B / Ctrl+I 可包选/解包强调标记；任务框点击改写源码 `[ ]/[x]`。阅读态继续用块渲染（表格/嵌入等完整富文本）；表格与未知/原始 HTML 在编辑态尚无专用实时控件（表格保留 `|` / 分隔行源文本，HTML 以源文本显示，不执行）。源码模式仍可编辑整篇正文，并与编辑/阅读往返；仅保存时按块模型重序列化，未改内容保持原文语义。
- **HTML/嵌入安全**：原始 HTML 与未知语法只按源文本显示/编辑，不执行；远程与本地图片都只显示占位，不自动加载、不读取附件；嵌入支持笔记/块/标题（基于已保存链接图，编辑后需保存刷新），不支持媒体嵌入；行内 `![[...]]` 仅为可点击占位，不内联展开；缺失/歧义/缺块/缺标题/嵌入环/深度上限有提示。外链仅 `http/https` 在点击后交给系统默认浏览器打开，其他 scheme 拒绝；真实外链打开未人工验收。本地链接依赖 core 解析；同笔记标题链接只状态提示不滚动；跨笔记标题/块引用打开笔记但不自动滚动到标题位置。
- **元数据/评审/操作**：人工核实/信任评审走 human 入口，依据必填规则由 core/表单校验；AI 核实与 AI 评审始终显示为 AI。保存/核实/信任/移动/删除等遇未保存正文或元数据修改会先要求保存或放弃，避免覆盖；归档可与待保存正文/元数据一起保存为 `archived`；直接删除需界面二次确认并明确不可恢复。存在有效 AI 租约时显示到期信息，支持接管，人工保存/接管使旧 token 失效（core 验证）。保存冲突提供重新加载/查看差异/保留我的副本（另存新笔记）/取消，不静默覆盖；干净缓冲外部变更自动重载，脏缓冲不替换。
- **列表/搜索/性能**：空搜索词通过 graph + 逐篇读取枚举全部笔记；非空搜索走 core `search`（桌面 `SEARCH_LIMIT = 2000`）。M5 首轮已让桌面搜索直接由核心命中映射，不再逐条二次回读，并让 base 刷新复用同一图谱（详见 §9）；仍未做列表虚拟化/增量 UI、单次快照或搜索弹层后台化，每次保存/外部事件仍会触发刷新，折叠/嵌入展开每帧按需读取（无缓存）。
- **未纳管笔记**：无有效 frontmatter/ID 的笔记可读取展示并显示评审/导出限制；桌面提供人工“纳管（adopt）”按钮（保留原文为新笔记正文，不自动修复旧 YAML）；纳管前不能当普通笔记保存/核实/信任/移动/删除/导出。MCP 不提供纳管；真实 GUI 纳管点击未人工验收，逻辑测试覆盖。

### 5.2 托盘、后台与通知

- **Windows 实机已验收；Linux/macOS 原生桌面与系统级登录未人工验收**：`tray-icon`/`muda` 托盘图标/原生菜单、关窗隐藏到托盘与恢复、显式退出、`--hidden` 真正不可见后由托盘恢复、Windows Toast、自启注册/取消与按注册命令模拟登录均按 §3.1 实际验证（真实窗口/菜单/截图、注册表、HTTP 端口、进程状态）。Linux/macOS 真实桌面窗口/托盘/Toast/自启未人工验收；真实 Windows 注销/重新登录未执行（以注册命令启动模拟）；真实外链浏览器打开与系统通知点击跳转未验收/未接入。托盘初始化失败时仍自动显示窗口，避免不可操作后台进程。
- **系统通知**：`notify-rust 4.19` 作为平台后端 best-effort（Linux XDG、macOS Notification Center；Windows 不再设置未注册的 `"note"` AUMID，改用 notify-rust 默认已注册的 PowerShell AUMID；实机截图确认 Toast 实际弹出，系统归属显示 **Windows PowerShell**，标题“note 巡检”，正文默认摘要/数量，不带笔记标题，见 §3.1）。失败记录在巡检运行/错误事件中，不影响应用内通知/去重状态。通知点击跳转未接入系统后端；应用内通知中心支持点击跳转对应视图/设置。系统通知默认只发摘要/数量，只有设置 `include_titles_in_notifications=true` 才追加最多 5 个新 finding 标题；`notifications_paused` 只抑制系统通知，应用内仍按 `in_app_notifications` 记录。
- **巡检语义**：调用 `doctor` 只读检查（不改写 Markdown、不调用写服务/AI）；范围按 `review_expired`（待复核/过期/信任失效）、`link_structure`（断链/歧义/块/嵌入环/重复 ID/非法 superseded_by/附件/unmanaged 等 doctor issue）、`index_health` 归组；普通未核实/未信任不产生 finding。仅当本轮有**新出现**的 finding 才发通知（每轮最多一条应用内通知，最多保留 200 条，最新在前）；持续存在的问题不重复通知，恢复后从已通知集合移除，以后重新出现可再通知。调度按本机墙钟；错过多轮最多补跑一次；调度线程以真实 UTC 计时（记录时间用 `NoteService::now`）；自动化测试用 fake notifier，真实 Windows Toast 见 §3.1。`shutdown` 可能等待当前巡检完成（含锁超时上限）。手动“立即运行巡检”已改为非阻塞请求：见 §5.4、§5.5。
- **开机自启**：仅用户显式切换时应用 `auto-launch`，注册完整命令 `"<当前 note-desktop.exe>" --hidden --vault "<绝对 vault>" --cache-dir "<绝对缓存根>" --config-dir "<绝对 config 目录>"`（参数顺序稳定、路径绝对化/含空格转义、不含任何 token；`--cache-dir` 注册的是缓存根而非派生后的每库目录，按注册命令重新 `open` 得到同一 `cache_dir`，测试验证）。Windows 实机已确认注册表值含完整参数、GUI 取消后注册项移除、按该命令模拟登录时真实窗口不可见、HTTP 监听且托盘可恢复（§3.1）；Linux/macOS 的真实 XDG/LaunchAgent 注册未人工验收，真实系统注销/重新登录未执行。失败返回错误/事件，不静默声称成功。托盘驻留、自启、巡检、HTTP 任一开启时关窗保留后台；全部关闭则关窗退出。
- **本机配置与令牌**：`desktop-settings.toml`、`patrol-state.json` 在用户配置目录（`--config-dir` 可隔离）；不写入 vault `.note/config.toml`。设置保存为临时文件+fsync+rename 原子写，未知字段保留；Unix 0600，Windows 依赖用户目录 ACL。Bearer token 保存于本机设置文件（明文，非 OS 密钥链）；不会进入日志/错误文本/仓库，但请保护配置目录。设置更新先校验/持久化再应用，HTTP 启动失败回滚旧设置和旧服务并显示错误。
- **stdio 设置**：桌面设置页通过克隆的 `NoteService` 调 `set_stdio_config` 写 vault `.note/config.toml`；runtime 内部保存的 `NoteService` 克隆不会热更新该配置，但 runtime 不读取 stdio 配置，stdio 客户端独立启动，因此无功能影响；此细节作为实现注记保留。
- **文件监听**：`notify` 递归监听 vault 并防抖合并；忽略 `.note` 与缓存；只触发 UI 刷新/对账信号，不承担正确性，事件丢失时保存/搜索仍按 core 对账。真实 Linux/macOS 文件监听由 CI 测试运行（若平台事件可用）；本机 Windows 测试通过。

### 5.3 HTTP MCP 与 HTML 导出

- **HTTP 协议边界**：stateless Streamable HTTP 子集：单端点 `POST /mcp`，请求返回 `application/json`，通知/响应 `202`，不提供 GET SSE 主动流、不签发 `Mcp-Session-Id`/不实现 DELETE 会话终止（GET/DELETE 返回 405 + `Allow: POST`）；工具请求/响应与现有 MCP 语义一致并支持四个协议版本回退。请求体上限 2 MiB；只做 Bearer token，不提供 CORS 浏览器登录/多用户/配额/审计；默认仅绑定 loopback；非 loopback 必须配置 TLS PEM 或显式 `allow_remote_without_tls=true`（用于可信 TLS 反向代理后的显式确认）；非 loopback 正向实际监听（带 TLS 或显式 allow）未在测试中做（避免暴露本机网卡），loopback TLS 真实握手与非 loopback 无 TLS 拒绝已测试。桌面设置页 TLS 路径经 runtime 映射传给 HTTP handle；TLS 端到端握手在 note-mcp 测试中验证，runtime 自身仅覆盖映射/错误，不重复 TLS 测试。
- **令牌生成**：`generate_bearer_token` 为 `note_` + 4 个 ULID（独立随机部分共 320 位）；`HttpServerConfig` Debug 以 `<redacted>` 隐藏令牌，错误不泄露 token。轮换后旧令牌立即 401（真实 TCP 测试覆盖）。
- **HTML 导出**：`note_runtime::export_note_html(note,id,dest)` 的 `dest` 是完整目标文件路径（自动创建父目录，若 dest 已是目录报错）；额外 `export_note_html_path` 返回最终路径。GUI 导出 `<vault>/exports/<净化标题>.html`，固定覆盖同 slug 文件；读磁盘已保存版本（有未保存修改时状态栏提示）。生成自包含 HTML，转义原始 Markdown/HTML、禁止脚本执行、CSP 限制远程资源；测试覆盖 `<script>`/`<img onerror>` 注入转义。**无 PDF 导出**；HTML 仅单篇，不是站点/全库发布器。Markdown→HTML 为自研基础渲染（标题/段落/列表/代码/引用/链接等），不承诺完整 CommonMark 扩展。

### 5.4 独立审查后的修复与仍保留的限制（2026-12-18）

- 独立只读审查覆盖 `note-mcp::http`、`note-runtime` 与 `note-desktop`；HTTP 鉴权/TLS/绑定/请求体边界、设置原子与回滚、巡检只读/去重、watch 与导出转义未发现可复现绕过。审查确认的主要问题已修复并补回归测试（`note-desktop/tests/review_fixes.rs` 14 项 + 模块单测）：关窗/顶部退出/托盘退出/重新加载的未保存确认（保存失败不退出、取消保留内容）；冲突“保留我的副本”携带并保留本地元数据草稿；代码块安全围栏长度/字符与 info 冲突处理、重新解析校验；删除确认态生成并跨失败/冲突重试复用同一幂等键（成功或明确取消才清空）；副本已保存但原笔记重载失败时保留冲突/缓冲并如实报错；托盘不可用（或工具提示更新报告失败）时不隐藏成无入口进程；同 revision 刷新派生时效/`today`/警告而不碰脏缓冲；后台刷新 worker 承接全库列表/搜索/体检/图谱/反向链接/重建索引；后台设置保存失败保留用户草稿；`HttpSettings`/`DesktopSettings`/`HttpForm` Debug 脱敏；巡检范围标签改为“待复核/已过期/信任失效”。
- **手动“立即运行巡检”已异步化（实机测试发现后修复）**：`DesktopRuntime` 新增 `request_patrol_now(&mut self) -> Result<()>`，只把请求置位并唤醒既有后台调度线程后立即返回；调度线程串行执行并合并突发请求（`patrol.enabled=false` 时也执行），结果经 `PatrolCompleted`/`NotificationAdded`/`Error{source:"patrol"}` 事件回传，UI 以 `patrol_requested_at` 显示“巡检进行中…（后台）”直到收到结果/错误。`run_patrol_now` 保留为同步直接调用接口供测试/嵌入使用，GUI 两处“立即运行巡检”按钮均已改为 `request_patrol_now`；`note-runtime` 新增 3 项与 `note-desktop` 新增 1 项回归测试验证非阻塞、合并/串行、disabled 场景、完成/失败/关闭路径。无头 UI 测试断言请求后 mirror 尚未更新且随后经 `poll_events` 收到结果；不再有“手动巡检阻塞 UI 线程”的未完成项。
- **托盘运行期静默失效不可完全感知**：仅在 `tray-icon`/tooltip 更新返回错误时丢弃托盘并降级；若 OS 不报错地移除图标，应用无法感知。`--hidden` 启动且初始化失败时会显示窗口；正常启动后托盘被静默移除的极端情况没有额外恢复入口，属已知边界。
- **“保留我的副本”语义**：副本标题为本地草稿标题 + “（冲突副本）”（空标题回退磁盘标题+后缀），正文/可编辑元数据来自当前本地草稿；aliases 不在表单中编辑、沿用原笔记；副本始终 `verified=false/untrusted`，不伪造核实/信任；对 `CreateInput` 不支持的字段（如 archived/deprecated/复核/过期/`superseded_by`）在创建后经人工更新补齐，补齐失败如实返回“副本已建但元数据不完整”并保留冲突/草稿。
- **刷新 worker 单 vault 假设**：应用生命周期内 vault 固定（`--vault` 启动）；worker 崩溃/启动失败会显式记录 `refresh_error` 并退回同步一次，不静默假装异步；空搜索词过滤在 UI 纯内存完成，旧 `ListQuery` 的全文搜索与全库读取在 worker。M5 首轮已优化该链路与 base 图谱复用（§9）；当前新版侧栏/弹层不依赖旧 `ListQuery` 后台搜索链，搜索弹层仍在 UI 线程同步执行且只消除了二次命中回读。
- **测试层次与实机验收范围**：自动化/CI 的 `headless_ui` 通过 `egui::Context::run_ui` 渲染多帧但 `RawInput` 不含真实鼠标键盘事件，`review_fixes` 驱动 `NoteApp` 状态机/临时 vault/runtime；它们不能替代真实窗口操作。2026-12-18 已另行在 Windows 实机用 Win32 输入/截图完成 §3.1 的交互验收（编辑/保存/退出确认/搜索/图谱/评审/设置/通知中心/托盘/Toast/自启/HTTP DSH），但未对每个按钮/每种冲突选择/真实外链打开做人工点验，也未在 Linux/macOS 原生桌面做人工验收；这些宽泛项目不宣称全部人工验收。

### 5.5 2026-12-18 实机测试发现并修复的问题

下列问题不是无头测试/审查发现，而是在真实 Windows 窗口、注册表、Toast、托盘、自启与 HTTP 客户端测试中暴露的；均已修复、重建并实测或由回归测试覆盖（真实证据见 §3.1）：

1. **开机自启丢失当前 vault/缓存/配置参数**：旧实现注册 `"note-desktop.exe" --hidden`；以 `--vault/--cache-dir/--config-dir` 启动时，登录后会使用默认 vault/config，HTTP/巡检不服务当前库。修复为注册完整命令 `"<exe>" --hidden --vault "<abs vault>" --cache-dir "<abs cache root>" --config-dir "<abs config>"`，且 `--cache-dir` 注册缓存根而非派生每库目录（重新 `open` 验证得到同一 `cache_dir`），路径绝对化/含空格转义/不含 token；GUI 取消后注册项移除。修复后真实注册表值已核实包含完整参数（§3.1），`note-runtime` 新增 6 项自启单测及 2 项集成断言。
2. **Windows Toast 被系统静默丢弃**：旧实现调用 `notify_rust::Notification::app_id("note")`，使用未注册 AUMID；WinRT `show()` 返回 Ok、`notified_system=true`、无错误，但桌面实际没有 Toast。修复为 Windows 不设置未注册 `"note"` AUMID，使用 notify-rust 默认已注册 PowerShell AUMID；重建后实机触发新 finding，截图确认真实 Toast 弹出，归属“Windows PowerShell”，标题“note 巡检”，正文仅摘要/数量（默认不含笔记标题）。Windows 上这也意味着系统归属不是 note 应用；属已知限制。
3. **`--hidden` 并未真正隐藏 OS 窗口**：旧实现仅依赖 `ViewportBuilder::with_visible(false)` 并设置内部 `window_hidden=true`，模拟登录启动时真实窗口可见（应用顶栏却显示“窗口隐藏中（托盘）”）。修复为在首次 tick/render 对“托盘可用且仍应隐藏”的窗口发送一次性 `ViewportCommand::Visible(false)`（`HiddenStartGate`；tray open/退出/关窗驻留会取消/不重复发送；无托盘时不隐藏并显示窗口）。重建后按自启命令实机启动：`winharness windows` 对进程可见窗口数为 0、HTTP 端口监听；双击托盘图标后窗口可见并保持显示。新增 2 项无头视口命令回归测试并加强原隐藏测试。
4. **手动“立即运行巡检”阻塞 UI 线程**：旧 GUI 直接调用阻塞 `run_patrol_now`。新增非阻塞 `request_patrol_now` 入队/唤醒后台调度线程（请求立即返回、串行/合并、完成后事件回传），GUI 两处按钮改用并显示后台进行中徽标；`note-runtime` +3、`note-desktop` +1 回归测试，`headless_ui` 断言请求后 mirror 未同步更新且 worker/事件路径生效。原同步 `run_patrol_now` 保留作直接 API。

修复后全量自动化测试从 237 项增加到 **253 项**（runtime 84、desktop 102）；随后 macOS CI 暴露的 watcher 防抖单测时序不稳定也修复并增加确定性 worker 回归，测试总数升至 **254 项**（runtime 85、desktop 102）；最终提交的三平台 CI 见 §6.1。

**watcher 防抖测试时序修复（2026-12-18，macOS CI 发现）**：文档提交 `bfc88ce` 的 run `50192948605` 中 Windows、Ubuntu 成功，而 macOS 在 `note-runtime` 的 `watcher::tests::write_inside_vault_emits_one_debounced_change` 失败（期望突发写入只产生 1 次 `VaultChanged`，FSEvents 延迟分批导致多收到 1 次）。实现按设计每批静默期防抖，但真实 OS 后端可把一个逻辑突发拆成多批迟到事件，测试不应假定底层批次。修复：真实 OS 监听测试改名为 `write_inside_vault_emits_change`，只断言能收到真实 `VaultChanged` 且无异常错误；新增不使用 OS 事件的确定性测试 `worker_coalesces_burst_into_single_debounced_event`，向 worker 通道发送同一突发 5 条路径，断言只收到一次事件且之后无追加事件。该改动不改变生产 watcher 行为，`note-runtime` 85 项、全量 254 项本地通过；最终提交的 CI 结果补记于 §6.1。

## 6. 真实 CI 与真实 AI 客户端验证记录（2026-12-18）

### 6.1 GitHub Actions 三平台 CI

仓库 `sorbte/note` 的 master 分支已实际触发 GitHub Actions（`.github/workflows/ci.yml`，每平台执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`；Ubuntu 增装 eframe/tray-icon 所需原生库）：

- **M0–M2 历史成功运行**：[CI #50104476882](https://github.com/sorbte/note/actions/runs/50104476882)，提交 `f38efaa`；Windows 55 passed / Ubuntu 53 / macOS 53，三平台全部 success。后续 `4e5ad6b`（新增第 7 项移动崩溃测试与文档）的运行 `50109498661` 也三平台全部 success：Windows 56 / Ubuntu 54 / macOS 54 passed。
- **M3/M4 初始最终代码提交（独立审查修复后）**：[CI #50175931589](https://github.com/sorbte/note/actions/runs/50175931589)，提交 `f15511a`（含独立审查修复与 Unix watcher clippy 修复）：**Windows、Ubuntu、macOS 三个 job 全部 success**（fmt、clippy、全部测试）。实际测试数：**Windows 237 passed；Ubuntu 236 passed；macOS 236 passed；三平台 0 failed**。差异来源：原 M0–M2 的 2 个 Windows 专属锁/目录联接测试在非 Windows 跳过，而 `note-runtime` 新增 1 个 `#[cfg(unix)]` 设置文件权限专项测试在 Windows 跳过，净差为 Windows +1。
- **M3/M4 首次运行** `50174176943`（提交 `2fbb988`）：Windows job 成功，但 Ubuntu 在 Clippy 阶段因 `watcher.rs` 的 `#[cfg(unix)]` 分支触发 `clippy::needless_bool` 失败（-D warnings），未作为通过证据；随后在 `f15511a` 将 `is_under` 的 Windows/Unix 实现按 `cfg` 拆分修复并重跑，上一条最终运行三平台全绿。此后本次文档同步提交的纯文档变更由同一 CI 工作流再次验证，最新运行见仓库 Actions 页面。
- **实机修复后的三平台成功运行（2026-12-18，254 项前）**：提交 `d62df1e`（修复与测试）+ 文档提交 `5ae6b61` 的 [run 50192220250](https://github.com/sorbte/note/actions/runs/50192220250)：**Windows、Ubuntu、macOS 三个 job 全部 success**（fmt、clippy、全部测试；三平台 0 failed）。实际测试数：**Windows 253 passed、Ubuntu 251 passed、macOS 251 passed**（非 Windows 少 2 项来自平台专属测试）；本地 Windows 253 项与 Windows CI 一致。此前同一修复代码的 run `50189990534` 在 Windows 253/Ubuntu 251 success 后，因新 push 触发更新 run、macOS 仍在排队而被取消，不作为三平台通过证据。
- **文档提交暴露 macOS watcher 测试时序不稳定并修复**：文档提交 `bfc88ce` 的 [run 50192948605](https://github.com/sorbte/note/actions/runs/50192948605) 中 Windows 253 passed / Ubuntu 251 passed 均 success，macOS 在 `watcher::tests::write_inside_vault_emits_one_debounced_change` 失败（FSEvents 延迟分批，详见 §5.5）；修复测试后全量 254 项本地通过，最终提交见下一条。
- **watcher 测试稳定性修复后的最终提交（2026-12-18）**：提交 `abbe0ec`（watcher 确定性防抖测试 + 文档；包含 `d62df1e` 实机修复与 `5ae6b61`/`bfc88ce` 文档）的 [run 50194697534](https://github.com/sorbte/note/actions/runs/50194697534)：**Windows、Ubuntu、macOS 三个 job 全部 success**（fmt、clippy、全部测试；三平台 0 failed）。实际测试数：**Windows 254 passed、Ubuntu 252 passed、macOS 252 passed**；本地 Windows 254 项与 Windows CI 一致。最终提交之后仅文档/测试稳定性说明的纯文档提交由同一 CI 继续验证，最新结果见仓库 Actions 与最终答复。
- **桌面 UI 重构 + M5 首轮三平台 CI（2026-12-19）**：提交 `5e3336c` 的 [run 50449586677](https://github.com/sorbte/note/actions/runs/50449586677) 中 Windows、Ubuntu 成功，macOS 在 `note-runtime` 的 `watcher::tests::dot_note_cache_and_temp_writes_are_ignored` 失败（`ignored writes must not emit events, got Ok(VaultChanged)`）：真实 FSEvents 可能把被忽略的子写入合并成目录级/迟到事件，测试却假设真实后端 900 ms 内绝不产生事件；与既有突发合并测试一样，严格负断言不应放在真实 OS 事件时序上。修复提交 `e5a0a0e` 将该严格断言移到确定性的 `worker_loop` 测试（直接投递原始路径消息：忽略路径不发事件、真实笔记路径仍产生 `VaultChanged`），真实 OS watcher 测试只要求收到相关写入事件。其 [run 50450483369](https://github.com/sorbte/note/actions/runs/50450483369) **Windows、Ubuntu、macOS 三个 job 全部 success**（fmt、clippy、全部测试；三平台 0 failed）：**Windows 278 passed、Ubuntu 277、macOS 277 passed**（非 Windows 少 2 个 Windows 专属测试、多 1 个 Unix 专属租约路径测试）。本地基准与真实窗口验收仍只在 Windows；最终纯文档提交由同一 CI 继续验证。
- 首次历史运行 `50100686273` 因 macOS 排队取消未作为通过证据；通过证据仅取成功完成的三平台运行。

### 6.2 DeepSeek Harness 真实 AI 客户端（stdio MCP）

客户端：本机安装的 DeepSeek Harness `0.3.0-rc.3`，使用其官方 `@deepseek-ai/dsh-mcp-client`（stdio，serverName=`note`，命令为构建的 `note.exe mcp --vault <临时测试 vault>`）。通过 `dsh --profile headless --patch <临时 overlay>` 在真实模型 `deepseek-flash`（DeepSeek account 路由）上运行；overlay 只位于临时目录，未写入仓库或持久修改用户 Desktop profile。测试 vault 为临时目录，不在仓库内。

| DSH 会话（真实模型） | 用户提示性质 | 实际工具调用序列 | 结果与独立核对 |
|---|---|---|---|
| `session-df633c74-53af-4f49-a244-779d0a61dab9` | 明确要求检索并读取 | `mcp__note__note_search` → `mcp__note__note_read` | 模型回答口令 `蓝鲸-4721`、标题、`trust.effective=trusted`、`freshness=fresh`，与测试 vault 一致；会话最终 `completed`。 |
| `session-ad49ddf8-0d1c-4abb-b7fc-136d78bfc17c` | **未点名任何工具**，只问“记忆里…验证口令…只回复口令” | 仅 `mcp__note__note_search` | 模型自主先查知识库并只回复 `蓝鲸-4721`；证明 `instructions`/工具描述在真实 DSH 会话中被接收并触发先检索行为（单次会话证据，不是对所有提示的统计保证）。 |
| `session-d22f543e-d62e-4db4-af4d-2ac6338d3236` | 要求完成新建→核实→信任→默认搜索→读取 | `mcp__note__note_create` → `mcp__note__note_verify` → `mcp__note__note_trust` → `mcp__note__note_search` → `mcp__note__note_read` | 模型逐步使用上一步返回的 revision；最终 `note id=01MA2E4DFVHTSED4QYZZ7TMH8N`、`revision=blake3:e050a56a56d4b1f69729d32414f29d9f9871f513b0bc913640d39c0ff37cd8fc`、默认搜索命中 1、`trust=trusted`、`verified_by=ai`、`freshness=fresh`。独立 CLI `note read` 核对正文为 `handwritten-walnut-6042 来自真实 DSH 会话的写入`、`trust=trusted`、`verified_by=ai`。 |

限制：真实模型会话覆盖 stdio 的读路径、自主先检索和 create/verify/trust/search/read 写流程；`note_move`、`note_delete`、`note_lease` 的真实模型调用未单独执行（由 stdio 子进程自动化覆盖）。**HTTP 入口已在 2026-12-18 另行用真实 DSH `streamable-http` 客户端在运行中的桌面服务上实测（见 §6.3）**；未测试 DSH Web/Desktop 交互界面配置持久化。MCP 客户端 SDK 的版本协商由 Harness 处理；本次未抓包记录协商出的协议版本。这些 stdio 会话执行于 M3/M4 提交之前，MCP 工具实现未变；M3/M4 后未重跑 stdio 会话；HTTP 真实会话为 2026-12-18 在实机桌面服务上执行。

### 6.3 DeepSeek Harness 真实 AI 客户端经桌面托管 HTTP MCP（2026-12-18）

在真实 `note-desktop` 窗口设置页开启 HTTP（loopback `127.0.0.1:8790`、生成令牌、保存、确认端口监听）后，用本机 DSH `0.3.0-rc.3` 的 `@deepseek-ai/dsh-mcp-client` 以 `transport: streamable-http`、`url: http://127.0.0.1:8790/mcp` 及 Bearer 头连接运行中的桌面服务；overlay 在临时目录，令牌未出现在仓库、文档或命令输出中。真实模型为 `deepseek-flash`：

| DSH HTTP 会话（真实模型） | 权限/提示 | 实际工具调用序列 | 结果与独立核对 |
|---|---|---|---|
| `session-7a9b1452-09fe-4ff1-bdd0-eaf0651ae464` | HTTP 默认只读；未点名工具，只问 Beta 研究记录关键结论 | 模型自主调用 `mcp__note__note_search` → `mcp__note__note_read`（notes/beta.md） | 最终只回复 `beta-token`；真实 DSH 进程 exit 0；检索命中 1、`omitted_untrusted=1`（只读默认隐藏未信任 Alpha），结果与独立测试数据一致。 |
| `session-27232ac9-0138-49e2-801b-55ffc9804123` | 在设置页显式开启 HTTP 写入工具后，要求 create→verify→trust→search→read | 模型先 `note_search` 查重，再 `note_create` → `note_read` → `note_verify` → `note_trust` → `note_search` → `note_read`；全部实际调用为 `mcp__note__*`，逐步使用返回 revision | 最终回复“完成 cedar-walnut-8391”，exit 0；创建 `id=01MA350FMTB911CXW0WYZBA009`。独立 CLI `note read --id …` 核对 `path=notes/http-真实模型写入验收.md`、正文 `cedar-walnut-8391 来自真实 DSH HTTP 写入`、`trust.effective=trusted`、`verified_by=ai`；默认 `note search cedar-walnut-8391` 命中 1；重启桌面后列表仍显示该笔记 trusted/AI 已核实。 |

这两次会话证明：桌面托管的 stateless Streamable HTTP 子集可与真实 DSH streamable-http 客户端完成初始化/工具发现、默认只读检索读取以及显式写权限下的真实多工具写入流程；不依赖 SSE 会话流。仍未验证：其他真实客户端（版本/行为可能不同）、真实非 loopback TLS 网络部署、HTTP 并发压力/性能（M5 范围之外不做压力评测）、真实模型单独调用 move/delete/lease。

## 7. 仍未完成 / 未人工验证

- **M5 首轮已落地但最终验收未完成**：详见 §9 与 [M5_PERFORMANCE.md](M5_PERFORMANCE.md)。已引入可复现合成基准和固定检索质量门槛并优化核心搜索/图谱/增量对账/桌面命中映射与 base 图复用；仍没有真实使用中积累的笔记与查询、峰值 RSS/压力测试；base 仍由列表与 doctor 各自读全库一次，搜索弹层仍同步执行，每帧派生列表/图谱、空闲 900 ms 当前笔记全读、嵌入每帧读盘与重复事件触发 base 等热点未处理。不发布生产版本；代码与文档正常提交并推送 GitHub Actions 三平台 CI，结果见 §6.1。边界/故障恢复测试已完成于既有阶段。
- **真实桌面人工验收范围**：已完成 Windows 实机（§3.1）的真实窗口编辑/保存/退出确认/搜索/图谱/评审/设置/通知中心、原生托盘菜单隐藏/恢复/暂停/退出、真实 Toast、自启注册/取消与按注册命令模拟登录的隐藏启动、真实 DSH HTTP 只读/写入。仍未人工验收：Linux/macOS 原生窗口、托盘、Toast 与真实自启平台注册；真实 Windows 注销后重新登录全过程（仅按注册表完整命令启动模拟）；真实系统浏览器打开外链；真实 Toast 点击跳转（未接入系统后端，应用内通知点击可用）；未对每个按钮、全部冲突选择或每种编辑器操作逐一人工点验（由自动化/无头测试覆盖）。
- **真实系统定时触发与登录流程未完整守候**：实机通过“立即运行巡检”触发新 finding 与 Toast；每日/间隔调度、错过多轮补跑一次由运行时单元/线程测试与无头 UI 测试验证，未实际等到墙钟 09:00 定时点；自启是真实写入/移除 Windows Run 注册项并按注册命令启动验证，未执行注销/重新登录，Linux/macOS 的 XDG/LaunchAgent 真实注册未人工验证。当前实现在无桌面/权限失败时 best-effort 记录错误，不崩溃。
- **HTTP 真实客户端与远程绑定**：已用真实 DSH `streamable-http` 客户端在回环 HTTP 上验证只读与写入（§6.3）；其他客户端对 SSE/会话的期望未测试（本服务为无状态 JSON 子集）；非 loopback 正向 TLS 监听不在本地测试范围（避免暴露网卡）；建议先在回环/受信网络使用，远程部署前按自身环境验证 TLS 证书/防火墙/反向代理。
- **桌面编辑器功能边界**：见 §5.1（块级 WYSIWYG、图片/附件仅占位、嵌入限制、无 PDF、无全功能富文本/CommonMark 扩展；Windows 实机已实际验证部分交互，但未逐一人工点验全部编辑器操作）。
- **原 M0–M2 限制仍保留**：物理断电仅为调试注入模拟，不等同硬件断电；真实模型未单独调用 move/delete/lease；幂等日志不自动清理（仅 id/路径/revision/幂等键，无正文）；adopt 将旧文件全部文本保留为正文，不自动迁移旧 YAML；移动不移动附件/目录，入站链接改写跨多篇非事务；附件相对引用失效仅 doctor 报告，HTML `<img>` 等不检查；`trusted` 是质量/来源评审不是提示注入硬边界，删除“用户明确同意”是行为规则；MCP 不支持 `2026-07-28` 版本；租约双失败旧 token 暂可用需 `takeover`（已注入测试）。
- **跨平台**：核心三平台 CI 已真实验证；M3/M4 的 Linux 原生库安装、编译与测试结果见 §6.1。Windows 专属锁/目录联接和 Unix 符号链接测试不会互相替代；大小写不敏感/Unicode 规范化等价尚无专项全量验证。真实桌面环境（显示器、托盘、通知守护进程、窗口管理器）行为 Windows 已实机验收（§3.1），Linux/macOS 未人工验收。

## 8. 桌面 UI 重构与视觉审查（2026-12-19）

### 8.1 改动范围

按 [design/note-editor/README.md](../design/note-editor/README.md) 的深色单色「墨台」设计稿重写 `crates/note-desktop` 的呈现层，保留全部保存/冲突/评审/移动/删除/设置/通知/托盘等真实逻辑。第二轮（同日，按用户实窗截图反馈）继续去掉系统标题栏并补齐连续富文本编辑与交互。新增/重写文件：

- `ui_theme.rs` / `ui_icons.rs` / `assets/`：单色色板与 egui Visuals、Windows 系统字体（Segoe UI / Microsoft YaHei，缺失时回退 egui 默认字体）、无边框填充控件、模态壳与图标系统。第三轮起 `ui_icons.rs` 不再自绘图标路径：`assets/icons.svg` 是设计 `icons.svg` 的逐字节副本，`assets/inline_icons.svg` 收集设计 HTML/JS 内联的 spark、quote、panel、plus、chevron、check 符号；`resvg`（关闭默认字体/位图特性）将对应 symbol 光栅化为白色纹理并由 `Painter::image` 按调用方颜色着色，按 context 和像素尺寸缓存（详见 §8.6）。
- `ui_shell.rs` / `ui_search.rs` / `ui_workspace.rs`：自绘 34px 顶栏（拖动标题栏、双击最大化/还原、最小化/最大化/关闭 46px 三键、预留 148px 与设计稿一致）、浏览式标签栏（+拖拽排序、右键菜单：关闭/关闭其它/关闭右侧/新建笔记/重开、拖拽落点线与浮动 ghost）、可拖拽书库（默认 220px，180–340px，拖到 160px 以下下一帧收起，双击复位）、IDEA 式搜索弹层（标题/摘要 `LayoutJob` 关键词底色高亮）、两级评审筛选 popup（↑↓ Home End ← → Enter Esc 键盘导航与焦点返回，选中二级时自动展开）、标签管理、空白起始页和纯状态层。
- `ui_notes.rs` / `ui_live_edit.rs` / `ui_rich.rs` / `ui_right.rs`：44px 编辑栏（编辑/阅读、核实盾牌、脉络开关、更多）、720px 居中纸面；`ui_live_edit.rs` 为连续 Live Markdown 富文本编辑（单一无边框 `TextEdit`、原始 Markdown 保留、语法标记透明隐藏、标题/段落/列表/任务/引用/代码/行内格式实时解析、自绘任务框/圆点/引用竖线/发丝线与分隔线、任务点击与 Ctrl+B/I）；阅读态用整段 `LayoutJob` 富文本排版（代码块/引用/任务/表格/原始 HTML 保留）、阅读底栏、右侧大纲/反向链接。
- `ui_overlays.rs`：更多菜单、核实与信任 popover、468px 个人核实弹窗、540×700 笔记信息与时效、信任评审、移动、直接删除二次确认；原有未保存/冲突确认与新笔记弹窗改为同主题。
- `ui_graph.rs`：全幅自由链式 3D 透视星图（无固定中心；按标签组锚点的 3D 力导向布局、邻域高亮、自动旋转、拖动、滚轮/±缩放、双击复位、详情卡、孤立/断链/标签过滤收纳到 `⋯`）、空态与新建笔记。
- `ui_notifications.rs` / `ui_settings.rs`：640×640 无遮罩通知中心与 840×620 无遮罩设置弹窗，保留全部真实读写能力并把默认 AI/MCP 页面收敛为设计稿三行卡片。
- `app.rs` / `editor.rs`：新布局装配、无边框窗口（`with_decorations(false)`，最小内尺寸 1000×640）、`overlay_return_view` 底页保留、`WorkspaceState`、标签切换/关闭/重开、空白页替换、按连通度/评审需要的启动标签选择、650ms 防抖自动保存（真实窗口启用、headless 构造禁用）、`Ctrl+K` / `Ctrl+S`；`DocumentBuffer::set_live_markdown` 在每次连续编辑后重解析块模型，使 `body()`/自动保存/源码模式/阅读态/冲突基线同源；`set_mode` 在 Preview→Wysiwyg 时刷新原始来源；原有 `View::*` 状态与 5 个 View 的 headless 循环保持可用。
- 设计稿回写：`design/note-editor/editor.html` 增加 `#graphOptionsBtn`、`#notificationsMoreBtn` 与更多菜单原生条目（静态结构标注），`app.css`/`pages.css` 增加 `.graph-actions` / `.graph-options-btn` / `.notice-more-btn` / `.menu-separator` 并调整 `.more-menu` 至 264px；`design/note-editor/README.md` 顶部新增「原生实现同步（2026-12-19）」，旧的「原生没有标签页/自动保存/3D 图谱」表述已更正。

### 8.2 已从设计稿落到原生的能力

- 自绘顶栏与窗口按钮：原生窗口去掉 OS caption（不再出现额外的「note」系统标题栏），应用内 34px 顶栏即设计稿顶栏；左导航图标、标签轨与右上最小化/最大化或还原/关闭三键都在同一高度、同一深色底上；空白顶栏拖动窗口、双击切换最大化，关闭按钮走正常 `close_requested` 保护（脏缓冲确认/托盘驻留均不失灵），并预留与设计稿 `padding-right:148px` 相同的窗口按钮带。1000×640、1280×800、1440×900 均通过截图检查。
- 多标签工作区（默认三篇相关笔记；链接图谱与空标签页共用标签栏；`＋` 建空标签页；标签管理：新建笔记/逐项关闭/新建空标签页/关闭其它/重新打开已关闭；关闭活动标签回退相邻标签，关闭全部后自动补空标签页；图谱标签不重复、空标签激活图谱原位替换）；切换/关闭前先保存有效改动，空标题或冲突时保留当前标签与缓冲。
- 本轮新增：标签拖拽排序（自定义标签条命中、插入索引、落点线、drag ghost，释放重排工作区标签数组）；标签右键菜单（关闭标签页 / 关闭其它标签页 / 关闭右侧标签页 / 新建笔记 / 重新打开已关闭的标签页；不可用项置灰）；左栏拖拽调宽（180–340px）、继续向左拖过阈值收起、双击复位 220px；筛选 popup 键盘导航（↑↓、Home/End、→ 进入二级、← 收起二级、二级 Esc 只收二级、主层 Esc 关闭、Enter 选择）；搜索结果标题/摘要中的查询词已用半透明底色高亮。顶部与左栏的已有收起/展开、标签管理、树筛选保留。
- 连续 Live Markdown 富文本编辑（编辑模式下不再有「编辑中 / 完成 / 还原此块 / 标题级别」块框）：标题、正文、粗体、斜体、删除线、行内代码、链接、wikilink、无序/有序列表、任务项、引用、围栏代码块与分隔线随每次输入实时解析渲染；Markdown 语法标记在视觉层隐藏但仍属于底层原生可编辑文本；任务方框可点击勾选、Ctrl+B / Ctrl+I 切换包选强调；空行按前后块类型给不同行高以贴近阅读态节奏。标题仍是独立的无边框大字号输入框。阅读态保留原块渲染（含表格、嵌入与链接点击）。
- 650ms 防抖自动保存（`NoteApp::auto_save_enabled` 只在真实窗口构造启用，`new_headless*` 为 false 以保持既有确定性保存测试；空标题显示「填写标题后自动保存」、冲突/弹窗时不写；保存成功静默清掉 toast，不打断当前连续编辑/光标；设计稿中 600ms 后模拟 360ms「正在保存到本地…」过渡态未照搬，底栏显示「正在自动保存… / 已保存到本地」）。
- 两级「筛选笔记」popup（200px 主层 + 186px 右侧二级；仅显示评审同步勾选；真实计数由当前 vault 计算，演示数据为全部 7 / 评审 3 / 待复核 2 / 断链 1；树过滤/空态/筛选时分组自动展开；Esc 与外部点击关闭）；当前焦点通过键盘高亮与行 hover 同步展示。
- 3D 星图、文档排版、核实/信息/信任/移动/删除、通知与设置弹窗、空白页与底栏，详见 8.1；设计稿的 4 屏 × 2 尺寸原型已回写扩展入口并通过设计工作台检查；通知/设置覆盖时底层选中笔记的行高亮与排序现在保持。

### 8.3 实际验证

- 代码检查（Windows，`rustc/cargo 1.100.1`，2026-12-19）：
  - `cargo fmt --all -- --check` 通过；
  - `cargo clippy --workspace --all-targets -- -D warnings` 通过；
  - `cargo test --workspace --all-targets` 通过：**267 passed、0 failed、0 ignored**。其中 `note-desktop` 115（单元 91，含 `ui_workspace` 3 项、`ui_graph` 5 项、`ui_live_edit` 3 项与 `ui_icons` 2 项；桌面逻辑/集成 6；headless UI 1；review_fixes 17），原 M0–M2 56、HTTP 11、runtime 85 不变。历史 §3 的 2026-12-18 记录仍为 254；首轮 UI 重构新增 8 项，本轮新增 3 项。
- 原生视觉审查（真实 eframe 窗口，非无头 mock）：临时 `examples/ui_capture.rs` 构造真实 `NoteApp`，等待后台刷新完成后进入各状态，通过 `ViewportCommand::Screenshot` 输出 PNG 到 ignored 的 `target/ui-qa/`（首轮）与 `target/ui-qa-v2/`（本轮；目录都是本地验收产物，不进版本库）。首轮已逐张检查编辑/阅读/3D 图谱/通知/设置/筛选/搜索/更多/空标签/信息/核实/信任/移动/删除；本轮重新检查 `editor.png`（连续 Live 编辑，语法隐藏、标题/任务/引用正常、无块编辑控件）、`read.png`、`graph.png`、`notifications.png`、`settings.png`、`filter-selected.png`（二级分类选中）、`search.png`（查询「可信」时摘要出现浅底高亮）、`tab-context.png`（右键菜单布局与禁用项）、`resized.png`（300px 书库、纸面居中与顶栏随动）、`editor-1280.png`、`editor-1000.png`；`live.png` 为本轮最初的富文本混合语法样本（加粗/斜体/行内代码/wikilink/任务/列表/引用/代码块）。自绘顶栏的最小化/最大化/关闭三键在 1440、1280、1000 宽都未与标签控件/标题重叠；1280×800 与 1000×640 纸面列仍在视口内。`compare_design` 首轮对 `final-editor.png` 对 `editor.html` 给出逐像素差 **7.5%**（前次 8.2%），文字带多数在 0–3px、个别 5px，主要是 CJK 字形栅格/抗锯齿；本轮是连续 Live 编辑表面，未重跑同一像素指标，不宣称逐像素一致。最终二进制实际启动后，Win32 `GetWindowRect` 与 `GetClientRect` 均为 1440×900（无为 OS 标题栏保留的非客户区高度）；按窗口矩形抓取的实际桌面图 `live-desktop-window.png` 显示顶部只有自绘顶栏与三枚窗口按钮，没有旧版额外的「note」系统标题栏。
- 设计稿检查：首轮修改 `editor.html`/`app.css`/`pages.css` 后，设计工作台 `look_design` 1440×900 四屏与 `check_design` 4 屏 × 1440×900/1280×800 返回无发现（页面高度等于视口、弹窗/标题栏无遮挡、可滚区域余量为正）；本轮设计稿文件未再改，故不重复该检查。
- 行为测试范围与限制：除全量自动化外，本轮新增 3 项 `ui_live_edit` 单元测试全部通过：Markdown LayoutJob 保留原始字符/Task 与标题规则装饰提取、Ctrl+B/I 包选与解包（含选区映射）、缩进任务框切换字符索引。通知/图谱/设置的首轮无头交互与所有既有 headless 渲染仍通过。**未完成**：本轮新增的窗口拖动/最大化/关闭按钮、标签拖拽排序与右键菜单、书栏拖拽与过阈值收起、筛选键盘、搜索高亮、实时编辑的逐键键入/IME/任务点击/Ctrl+B/I 没有做真实键鼠或人工点击录制；它们经编译、代码审查、临时真实 eframe 窗口截图（部分状态直接注入 workspace 字段）及局部单测验证，仍在真实交互层存在残余风险。本轮也曾实际启动应用窗口供用户查看；用户截图暴露的重复系统标题栏与块编辑控件是驱动本轮修正的直接实窗证据。

### 8.4 明确未在原生化中逐项实现的设计稿能力

- 自定义悬浮细滚动条（滚动/悬停出现、宽 4→6px、拖动滑块、轨道点击）；原生滚动区域使用 `ScrollBarVisibility::AlwaysHidden`，滚轮滚动可用，不绘制覆盖式滑块。
- 左栏拖拽超限的连续视觉反馈：设计稿在意图宽度 <156px 时仍把视觉宽度停在 180px、整体降到 50% 明度并提示「松开以隐藏左栏」，松开才隐藏；原生是拖到请求宽度 <160px 时下一帧直接收起（无 50% 调光/提示），且没有分隔条的键盘焦点环、←/→/Home/End/Enter 调整。拖拽调宽、双击复位、顶栏收起/展开按钮保留。
- 筛选二级约 180ms 指针离开延迟未实现（指针离开父级/二级立即收起；键盘 ←/Esc 与自动展开已实现）；标签栏在极窄宽度下仍是按需压缩 + 滚轮横向偏移，没有完整的标签管理横向滚动条。
- 按标签/kind/状态/时效/信任的高级筛选与多种排序仍由 `ListQuery` 状态/逻辑保留，新版左栏默认只呈现两级评审筛选。
- 连续编辑态的表格没有实时控件：仍显示原始 Markdown 竖线/分隔行源文本，阅读态才完整渲染表格；图片/嵌入在编辑态是隐藏语法后的占位文本；没有原生 per-character 富文本数据模型，复制/选区底层仍是 Markdown 源码（选区高亮在隐藏标记处可能跨过极小宽度字形）。
- 设计稿模拟 360ms「正在保存到本地…」过渡状态；原生一次保存立即完成。650ms 防抖定时器已接入真实窗口路径并由代码审查确认（空标题/冲突/弹窗时禁用），但未在真实桌面窗口内实际键入录屏验证其延时与清 toast；headless 测试保持 `auto_save_enabled=false`，原有显式保存断言不覆盖该定时器。
- 搜索弹层的实时查询在 UI 调用线程同步执行；M5 首轮已使 `search_notes` 直接复用核心已回源校验的命中、不再逐条 `read_by_path`（合成 2000 篇宽命中约 1.32→0.71 s），但宽命中仍会阻塞输入约 0.7 s，超大 vault 或冷索引首次对账时卡顿风险仍在，尚未后台化/防抖/取消旧请求（见 [M5_PERFORMANCE.md](M5_PERFORMANCE.md) §6）。
- 原生窗口为无边框样式，未单独验证 Windows 11 Snap Layout 悬停/贴靠边缘调整大小、高 DPI 多屏移动、窗口最大化后还原的精确内边距；窗口按钮中关闭走正常保护路径，最小化/最大化/拖动在截图层不可视，仅代码路径确认，仍需真实键鼠回归。

### 8.5 文件与卫生

- 临时 `examples/ui_capture.rs` 与 `Cargo.toml` 的 `png` dev-dependency 仅用于截图验证，已从最终工作树再次删除；`Cargo.toml` 仅保留正式新增的 `resvg`，`Cargo.lock` 随其传递依赖更新（`png` 只是 tiny-skia 的传递依赖，不在 note-desktop 的直接 dev-dependencies 中）。`target/ui-qa/`、`target/ui-qa-v2/`、`target/ui-qa-v3/`、`target/ui-fixture-vault/`、`target/ui-cache/`、`target/ui-config-*` 均为 `.gitignore` 覆盖的临时产物，不提交。
- 本轮无 git commit/push；Git 状态含 `crates/note-desktop/Cargo.toml`、`Cargo.lock`、`src/{app,editor,lib}.rs`、`ui_{graph,notes,notifications,right,search,settings,shell,widgets}.rs`、新增 `ui_{theme,icons,workspace,rich,overlays}.rs` 与 `ui_live_edit.rs`、新增 `crates/note-desktop/assets/{icons.svg,inline_icons.svg,README.md}`、`design/`（含同步说明与 HTML/CSS 回写）以及 `README.md`/`docs/` 文档更新。最终改动统计与完整验证输出以当前工作树和最后一次本地执行为准。

### 8.6 设计原稿图标与笔记树顺序修正（2026-12-19，第三轮）

用户实窗反馈两点：操作图标不应由原生自绘/近似，必须统一采用设计稿原稿图标；同一文件夹下点击第二篇笔记后，选中项跳到组首造成行序乱跳。本轮处理如下。

- **图标来源**：新增 `crates/note-desktop/assets/icons.svg`（与 `design/note-editor/icons.svg` 字节完全一致，含 42 个 Tabler/自定义 `ic-note-*` symbol）和 `crates/note-desktop/assets/inline_icons.svg`（从设计 `editor.html` 内联 `<symbol>` / 原始 `<svg>` 逐字提取的 spark、quote、panel-right、1.9px plus、chevron-down、tree-chevron，以及 `editor.js` 的 1.8px close 与 2.2/2.4px check；只对非 symbol 片段加了局部 `note-*` id）。`assets/README.md` 记录来源、SHA-256 与 Tabler MIT 归属。
- **图标渲染**：`ui_icons.rs` 枚举由 `Icon::asset_id()` 映射到原稿 symbol；`symbol_svg` 从上述两个资产中定位原 `<symbol>` 并包成独立 SVG，保留原始 `viewBox`、fill、stroke、stroke-width、linecap/linejoin，并将 `currentColor` 替换为白色；`resvg::usvg::Tree::from_str` + `resvg::render` 生成抗锯齿 RGBA（直通 alpha），`Context::load_texture` 后以 `Painter::image` + 调用色 tint。纹理以 `(symbol id, 物理像素尺寸)` 缓存在 egui 临时数据中。映射包括：齿轮 `ic-tabler-settings-outline`、铃铛 `ic-tabler-bell-outline`、顶栏收起 `ic-note-panel-left`、脉络 `note-panel-right`、图谱/AI 共享 `ic-tabler-share-outline`、筛选 `ic-note-sliders`、文件夹/打开 `ic-tabler-folder-*`、搜索 `ic-tabler-search-outline`、更多 `ic-tabler-dots-outline`、铅笔 `ic-tabler-pencil-outline`、眼睛 `ic-tabler-eye-outline`、复制 `ic-tabler-copy-outline`、上下/左右箭头 `ic-tabler-arrow-up-outline` / `arrow-back-up-outline` / `chevron-*` 等设计实际包含的 Tabler outline symbol、盾牌三态 `ic-tabler-shield-check-filled` / `shield-exclamation-outline` / `shield-plus-outline`、AI 卡 `ic-note-spark`。更多菜单按设计条目用 file-check（保存）、download（导出）、arrow-back-up（还原）、code（源码）、arrow-up（重载）、lock（接管租约）、x（删除）；设置分类用 `share-outline` / `clock-check-outline` / `file-search-outline`；筛选主层「全部笔记」用 `ic-tabler-menu-outline`、「仅显示评审」用 `ic-tabler-list-check-outline`，二级用 `shield-exclamation-outline` / `shield-plus-outline` / `clock-check-outline` / `folder-outline` / `link-outline`。图谱放大/缩小按设计用 16px 文本字形 `−` / `＋`（26×26 按钮），不再用图标。自绘的 `Minus` / `Globe` 等未用近似已被移除；原 `paint()` 的 `strength` 参数为兼容保留但忽略，描边全部由原 SVG 决定。
- **依赖与合规**：`note-desktop` 新增 `resvg = { version = "0.51", default-features=false }`，只启用 SVG 路径/形状光栅化，不拉入文本/位图图片/字体特性；Cargo.lock 记录相应传递依赖。没有新增图标字体或网络请求。`ui_icons` 2 项单测：枚举每个图标都能从原稿 symbol 光栅化出非空 RGBA；图标表与内联符号包含预期 id/数量。
- **笔记树顺序**：`ui_shell.rs` 不再将当前笔记（`current_path`）从原分组位置移除并插入组首；改为按 `build_note_groups` 的原始库顺序直接遍历 `group.notes`。选中只绘制行背景、盾牌/文字明度差异；切换同组笔记不再导致任何行换位。覆盖层（通知/设置）下用 `notes_underlay` 保持当前笔记的高亮，但不重排。此前 `build_note_groups` 本身未排序，问题只在这个展示层置首逻辑，因此保持分组键与库顺序不变即可修复。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 全部通过：**267 passed、0 failed、0 ignored**；`note-desktop` 115（单元 91，新增 `ui_icons` 2 项；`ui_workspace` 3、`ui_graph` 5、`ui_live_edit` 3；桌面逻辑/集成 6、headless UI 1、review_fixes 17）。用临时 `examples/ui_capture.rs` 重拍真实 eframe 窗口到 ignored 的 `target/ui-qa-v3/`：`editor.png`、`read.png`、`graph.png`（zoom 文本字形）、`notifications.png`、`settings.png`（share/clock-check/file-search 分类图标）、`filter-selected.png`（原稿筛选二级图标）、`search.png`、`tab-context.png`、`resized.png`、`more.png`（设计 more-menu 全套图标）；已逐张目视核对齿轮、铃铛、顶栏收起、面板、滑杆、文件夹、三态盾牌、铅笔、眼睛、更多、加号、chevron、AI spark、菜单项、设置/筛选图标均呈现为设计原稿样式。临时 `examples/ui_capture.rs` 与 `png` dev-dependency 再次删除，未提交。仍为本地真实窗口+截图/代码审查验证；未对每个图标点击做自动化录制，图标坐标与原 SVG 的逐像素对照亦未作为单独自动化指标。
- **最终实窗抓图**：重新编译后实际启动 `target/debug/note-desktop.exe` 并以 Win32 外框/客户区（1440×900，无 OS caption 高度）抓取桌面矩形到 `target/ui-qa-v3/live-desktop-window.png`；应用窗口显示设计原稿齿轮/铃铛/面板/滑杆/文件夹/盾牌/spark，且当前打开的「把知识写进一张网」保持在「原则」组第二行（同组第一行是更新的「可信，才值得被检索」），直接验证选中项不再被置首。

### 8.7 指针手型与悬停/按下反馈补齐（2026-12-19，第四轮）

用户实窗反馈：一些可以点击的地方悬停时没有变成小手，按下去也缺少点击感。本轮逐模块审计活跃 UI 的可点击目标并补齐两类反馈：

- **根因**：`ui_theme::setup` 从未设置 `visuals.interact_cursor`，而 egui 0.38 的标准 `Button` 只有该字段为 `Some(PointingHand)` 时才请求手型（自定义 `ui.interact` 不会自动继承）；旧 `text_button` 用 `egui::Button::fill(...)` 显式填色，按 egui 文档这会压掉内置 hover/pressed 外观；`quiet_button` 虽有手型却没有按下态；`switch` 既没有手型也没有按下态；大量 `ui_shell.rs` 自绘行（标签、窗控、侧栏入口、笔记行、右键菜单行、筛选两级 popup、标签管理行）、筛选结果行、反向链接卡与通知控件只画了 hover 或完全没有指针反馈。
- **共享控件（`ui_theme.rs`）**：`setup` 开启 `visuals.interact_cursor = Some(CursorIcon::PointingHand)`，覆盖标准 `Button`；新增 `hand_cursor(ui, &response)`（仅 `enabled && hovered` 时设置 `PointingHand`，禁用控件不显示手型）与 `press_feedback`（仅在 `is_pointer_button_down_on()` 时叠一层约 9% 白底圆角覆盖）。`text_button`/`quiet_button` 改为按字体实测尺寸手动分配与绘制并逐态着色（不再使用会吞掉 hover/pressed 的 `Button::fill`），`icon_button`/`icon_button_sized` 增加按压底色和更亮的图标色，`switch` 增加 hover/按下轨道色与 1px 按压位移。新增 2 项单测：手型只在指针悬停于响应区域时输出且离开后清除；主题 `interact_cursor` 确为 `PointingHand`。
- **壳层与书库（`ui_shell.rs`）**：标签页（含拖拽/点击）、标签关闭 X、`＋`、标签管理 chevron、最小化/最大化/关闭三键、侧栏「图谱」、工作区搜索/筛选按钮、分组行（悬停时图标切换为开/合指示）、笔记行（选中/未选中分别加强按压底色）、底部 AI 可读卡、标签右键菜单行、筛选主层两行与二级评审分类行、标签管理 popup 内全部行：均在启用时显示手型，按下时背景比 hover 更亮并叠加 `press_feedback`。筛选键盘选择、标签排序与筛选计数逻辑未动。
- **编辑、阅读态与右侧面板**：`ui_notes.rs` 的「编辑/阅读」模式按钮、更多（…）按钮、核实按钮、右上脉络开关、空白起始页的「新建笔记/图谱/通知」、`ui_live_edit.rs` 任务复选框补上 hover/按住变色（阅读态任务框不可点击，保持普通指针）。`ui_right.rs` 的「大纲/反向链接」tab、大纲行、反向链接卡增加按压态与手型（其中 tab 与大纲原先没有显式手型）。
- **弹层与局部模块**：`ui_search.rs` 搜索结果行原先无手型，现 hover 提亮、按住进一步提亮并变白；清空 X 与 `Esc` 小按钮增加 hover/按下底色并显示手型。`ui_overlays.rs` 的更多菜单 `popup_menu_row` 全部条目、`ComboBox`、`CollapsingHeader`、`radio_value`、`checkbox` 补手型（前两者经标准控件或显式设置，模态内标准输入仍用文本 I-beam）。`ui_notifications.rs` 的更多 `…`、菜单项、「全部/未读」分段、通知卡片、圆角填充动作按钮/链接按钮补齐指针与按压反馈。`ui_graph.rs` 的图谱选项菜单行、缩放 `−/＋`、相邻笔记按钮补按压态，节点/图选项/新建按钮沿用共享手型与 helper（画布旋转拖动保持 `Grab`/`Grabbing`，不误显示手型）。`ui_settings.rs` 的分类导航行、quiet 链接和 choice/分段按钮补上手型与按压反馈，header 按钮保留原有按下填色并沿用悬停手型。
- **有意不显示手型的目标**：点击空白处关闭弹层的透明 scrim、顶栏空白拖拽区、文本输入/选择区（I-beam）、可拖拽旋转的图谱空白画布、删除等禁用状态、提示 tooltip 与纯静态 chip 保持默认/原指针；不改变菜单外部点击、表单控件的既有行为。
- **验证（真实窗口）**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 通过：**269 passed、0 failed、0 ignored**；`note-desktop` 117（单元 93，新增 `ui_theme` 2 项；桌面逻辑/集成 6、headless UI 1、review_fixes 17），其余 crate 计数不变。构建后重新启动 `target/debug/note-desktop.exe`（1440×900），以 Win32 `SetCursorPos`/`mouse_event` 真实驱动鼠标并以 `GetCursorInfo` 读取系统光标句柄，与 `LoadCursor(0, IDC_HAND=32649)` 对比：编辑页实测手型=是的有顶栏设置/通知图标、标签页、`＋`、标签管理 chevron、最小化/最大化/关闭、侧栏图谱/搜索/筛选、分组行、笔记行、AI 可读卡、编辑器「编辑/阅读/…」、搜索弹层的结果行与 `Esc`、筛选弹层主层两行及子分类首行；非点击区域（编辑器标题文本）为 I-beam、空白顶栏不显示手型。截图实测悬停/按下亮度差：筛选图标背景平均灰度 `16.9 → 31.9 → 44.9`（常态/悬停/按住，0–255）；筛选弹层主行 `32 → 48 → 78`（常态/悬停/按住），松开后弹层正常收起；搜索结果行也由实际悬停显示手型。继续用真实鼠标点击打开设置、通知和图谱：设置分类三行/打开配置文件/关闭 X/开关/复制配置/详情链接全部手型=是；通知的更多 `…`/关闭 X/全部与未读分段/空态「前往设置」为是，灰置的「全部标为已读」为否，更多菜单的「立即运行巡检」「暂停通知」为是；图谱的更多 `…`/新建笔记/缩放 `−` 与 `＋`/旧布局中心节点为是（§8.8 已移除中心节点），空白画布不显示手型（拖动画布），图谱选项中当前邻域/网格布局/两个开关为是、标签筛选为 I-Beam（以上图谱结果为 §8.8 改版前口径），菜单/弹层经 Esc 或关闭按钮正常返回。真实窗口证据暂存于 ignored 的 `target/ui-qa-v4/`（`hover-note-row.png`、`single-filter-down.png`、`single-filter-row1.png`、`single-search-hover-row.png`、`live-settings-hover-nav.png`、`live-notifications-hover-menu.png`、`live-graph-hover-menu-row.png` 等），不进入版本库。
- **仍有限制**：未逐一为每个按钮录制自动点击回放；真实鼠标抽查覆盖编辑页主界面、筛选/搜索弹层、设置分类与开关、通知分段/更多菜单、图谱画布与选项；右侧脉络/反向链接、更多笔记菜单、标签右键/管理弹层、个人核实/信息/信任/移动/删除等模态由同一轮逐行代码审计 + 共享 helper 的单测与全视图无头渲染兜底，未逐个做真机像素采样。Linux/macOS 真实桌面未人工验收。


### 8.8 自由链式 3D 星图：移除固定中心节点（2026-12-19，第五轮）

用户反馈：为什么链接图谱有一个中心点，参考的 3D 链式知识星图没有中心、可以自由移动，是因为当前文章少吗？用户同时提供了一份单文件参考 HTML「知识星图（3D）」。核对结论与实现如下：

- **中心点不是文章少造成的，而是旧实现的明确设定**：旧 `hub_index` 优先取当前笔记，否则取链接数最多的笔记，再把它放在坐标原点，其他节点围绕它排成圆环；中心星始终更大、更亮、常显名称，连详情也写「中心节点」和「回到中心」。即使库里有 35 篇笔记，这个 hub 仍在原点。参考图谱则按 5 个主题把 35 个节点/50 条链接分布在组锚点周围，用 3D 力导向求解，没有中心文章。
- **参考图谱的“自由移动”也仍有虚拟原点**：参考是 Canvas 2D 示例，无交互时水平缓慢自转；空白拖动改变偏航/俯仰，悬停或选中暂停，滚轮缩放；它仍绕视口中心的虚拟原点旋转（没有任意平移画布，也不能拖走单个节点）。本轮按这一模型改动：去掉固定中心**节点**，保留视角自由旋转；中心成为空的投影支点，节点在 3D 中因结构不同而处于不同高度/深度。
- **看起来空主要来自文章少且链接少**：当前验收 fixture 只有 7 篇笔记、1 条已解析链接（2 个相连节点 + 5 个孤立节点），参考示例有 35 个节点、50 条链接；且原生按设计契约保持单色，没有参考的分类彩光与排行面板。这影响密度和鲜艳度，但不是中心点成因；本轮另用 35 节点、5 组的单元测试验证密集库布局仍在安全范围内。

本轮实现：
- **无中心自由链式布局**（`ui_graph.rs`；`GraphLayout::Circle` 沿用旧设置键 `circle` 以兼容已保存配置，菜单显示「自由链式」，另一项仍为「网格布局」）：按每篇笔记第一个非空标签分组（去首尾空白/`#`，英文小写折叠；无标签归「未分组」；标签只用于布局聚类，不增加分类颜色或虚构数据）。每组 1 个锚点，组按名称排序后分布在有空心原点的倾斜 3D 环上；同组节点用黄金角与高度层展开各自目标位置，避免同组共点。然后进行 260 步确定性 3D 力导向求解：组锚点拉力 `0.085`、节点两两斥力 `0.0045/(d²+0.03)`、链接弹簧系数 `0.03`、目标边长 `0.5`、每步限幅 `0.035`、冷却 `alpha=1-0.92·step/260`。结算后按质心平移、把最大半径归一到 `FREE_CLOUD_RADIUS=1.12`，再交给现有 `star_fit_factor` 适配画布安全区。迭代/积分/成员顺序按节点 path 排序，使结果与节点存储顺序无关；`GraphUiState` 缓存坐标，仅在节点/连接数/标签组/边/布局的签名字符串变化时重新求解，hover、键盘焦点、选择变化不重复计算。
- **完整移除 hub 特权**：删除 `hub_index`、旧环形坐标 `circle_coords` 与中心 hub 网格分支；`grid_coords` 也改为从空中心单元开始排布（仅单节点时仍居中，这是退化的必然情形）；`Circle` 与 `Grid` 在 N>1 时都没有节点位于原点。节点半径不再有中心特例：孤立 `2.1`，相连 `3.1 + 0.8 × 实际链接数`（上限 8.4）；光晕随 `degree / max_degree` 与绝对连接数；标签常显仅针对当前笔记（`is_focus`）与 `degree ≥ 4` 的热点，hover/键盘焦点/选中节点另以更亮色、环和邻居提亮强调。详情卡角色改为「当前笔记 / 孤立节点 / 相连节点」（可访问性标签同步），按钮只列真实相邻笔记并统一用链接图标，不再出现「中心节点」或「回到中心」。这会把高连接数笔记仍画得更大更亮，但它不再被固定在中心。
- **更自由的相机**：拖动仍是按住空白处绕视口中心的虚拟原点做 3D 旋转（水平偏航无硬边界、俯仰 ±72°、拖动 `Grabbing`、空白 `Grab`）；滚轮与右下角 `−/＋` 缩放上限从 0.72–1.36 扩到 0.5–3.0、按钮步长 1.25（更接近参考的 0.5–3.0）；移除把投影后节点硬夹在画布内缩 10px 的逻辑，放大/倾斜时节点可自然移出视口并由画布裁切，不再黏在边缘。双击空白复位、3.15°/s 空闲自转、悬停/拖动/选中/菜单时暂停、32×32 命中区域、深度前后顺序、键盘导航、范围/显示/标签过滤与空态均保留。
- **明确保留的差异**：未采用参考的彩色分类、HUD 角标、热度排行/图例和 JS/WebView，仍按当前深色单色设计与 Rust/egui 自绘；参考节点位置随机、每次加载会变，本轮用确定性 hash+有序求解保证同一库重开稳定。真实的 3D 旋转中两个节点可能在某个偏航角短暂投影靠近（参考同样如此），默认视角与结构上没有固定中心星。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 全部通过：**271 passed、0 failed、0 ignored**；`note-desktop` 119（单元 95，较上一轮净增 2 项——旧 `ui_graph` 5 项 hub 测试替换为 7 项自由布局测试；桌面逻辑/集成 6、无头 1、回归 17），其余 crate 不变。`ui_graph` 测试覆盖：详情角色与真实邻居按钮、无「中心」，自由链/网格均确定性且 N>1 无节点在原点、4 种画布矩形的全偏航安全区，节点存储顺序无关，同标签聚类与边参与求解、1/2 节点退化，默认视角中心无固定星且节点不坍缩，35 节点 5 组密集布局有限且安全，缓存签名对 degree/标签/布局/边敏感而对 focus 不敏感。另以真实 eframe 窗口（验收 fixture：7 篇笔记、1 条链接）重新打开图谱并用 Win32 鼠标真实拖动：`target/ui-qa-v5/graph-open.png` 中初始视角没有中心星（当前笔记「把知识写进一张网」与相连笔记成对在左上，其余 5 个孤立点散布四周，中心为空），`graph-dragging.png`/`graph-rotated.png` 显示按住拖动后整个星群随视角旋转，空白画布保持 Grab 而非手型。截图是临时验收产物，不进入版本库。
- **仍有限制**：35 节点密集场景只有纯布局单元测试，没有真实窗口逐帧视觉验收；真实窗口截图仍使用 7 篇/1 条链接的 fixture，因此稀疏感仍来自数据本身；参考的彩色 HUD/热度排行/分类筛选图例未移植（保持单色设计）；未实现任意平移画布或拖走单节点（参考同样没有）；Linux/macOS 真实桌面未人工验收。

## 9. M5 性能与检索调优（2026-12-19 首轮，未发布生产版本）

> 完整计划口径、基线/复测表、改动理由与复现命令见 [M5_PERFORMANCE.md](M5_PERFORMANCE.md)；基准源码与说明见 [`crates/note-bench`](../crates/note-bench/README.md)。本节只记录本轮实际完成与仍未完成的范围。

- **范围声明**：本轮没有用户真实使用中积累的脱敏 vault 与查询集；采用明确标为合成的固定负载（2000 篇、5,199,737 字节、固定时钟、混合信任/时效状态、代码/中文/英文查询锚点），因此结果只用于同机前后对比与回归，不替代 ARCHITECTURE §11.3 的真实库标定，不宣称 M5 最终验收。按用户要求，仅禁止发布生产版本；代码与文档正常提交并推送至 master，由 GitHub Actions 跑三平台 CI，结果见 §6.1。
- **基准与质量门槛**：新增 `note-bench`（`publish = false`）及 `--notes/--repeats/--rebuild-samples/--quality-only/--json`；默认 2000 篇/7 次/3 个重建样本，对 `search`、`search_in_generation`、`reconcile`、`graph`、`doctor`、单篇增量对账、`reindex`、删缓存重建搜索、桌面列表/评审/base/搜索路径计时；18 项固定质量用例覆盖中英文、标题/摘要/别名、错误码/命令/代码标识、kind/tag 过滤以及未信任/过期/归档的隐藏与 `include_*` 可见。优化前后质量均为 18/18、Top-1 12/12、MRR 1.0000。
- **核心优化**：
  - 搜索先读全部匹配的存储 path，按原始分降序/path 升序排序，再用最差入选者为堆顶的 Top-K 堆；时效系数均 ≤ 1，因此低于堆顶最终分（或同分且 path 不更小）后的候选可安全跳过回源读取和后续处理。保留原 OR 权重口径与 `score desc, path asc` 排序；TopDocs 上限固定为 `num_docs` 并从匹配数推导 `total_matches`，省一次基础 Count。
  - `SearchHit` 新增可选 `status/created_at/updated_at/revision` 字段（向后兼容的额外 JSON 字段），供桌面直接映射；`build_link_graph_refs` 避免建图前克隆全库 `SourceDoc`。
  - `build_link_graph` 预建大小写折叠的 stem/标题/别名/路径查找表，按候选解析 wikilink，避免每条链接扫描全库。
  - 增量对账用 `graph_dirty` 区分索引与图输入：仅 summary/tags 等图外元数据变化时仍 upsert 索引和 manifest，但不重建/重写 `graph.json`；全量重建首次写入为 add-only；`reindex` 直接用重建结果返回状态，省一次多余全量对账；无租约目录时 `active_summary` 单次目录检查后短路。
- **桌面优化**：`run_base_job` 每次 base 只做一次图对账，通过 `collect_all_items_with_graph`、`review_from_service_with_graph` 与 `note_core::service::backlinks_from_graph` 共用同一图；图失败保留原独立回退，doctor 仍可产出报告。`search_notes` 直接由核心 `SearchHit` 投影 `NoteListItem`，去掉每条命中的二次 `read_by_path`。评审条目构造预建 path/id 索引，旧列表 Relevance 排序预建 path→rank 映射。
- **实测（中位数，ms；完整表见 M5 文档 §3）**：核心广命中 `search` 737.43→197.68（3.73×），`search_in_generation` 534.29→5.71（93.6×），`reindex` 1905.86→660.56（2.89×），单篇追加后增量对账 1094.87→244.47（4.48×），删缓存首次搜索 2264.25→692.27（3.27×），`doctor` 1425.79→562.96（2.53×），桌面 base 2698.35→1354.14（1.99×），桌面 `search_notes` 宽命中 1316.59→767.22（1.72×），低命中 `EADDRINUSE` 201.39→193.17（1.04×）；无变更 `reconcile`/`graph` 约 197–200 ms 未优化（本轮测得约为基线的 1.02×/1.01×，视为噪声）。
- **独立审查后修正（2026-12-19）**：审查未发现阻断问题；已修复其中可复现的回归：搜索结果列表补回有效 AI 租约摘要（单次 `all_active_summaries` 扫描）并用核心 `read_warnings`（`serde(skip)`）保持 `NoteListItem.warnings` 与 `read_by_path` 同文本，补 2 项桌面测试；提前终止的尾部漂移诊断边界补测试并写入 M5 文档 §4.1；`active_summary` 只对确认 `NotFound` 的租约目录短路，其他错误继续上报，并补 1 项 `#[cfg(unix)]` 测试。另更正文档：默认负载有效可信可见数为 1720 篇、预热口径按指标区分、说明 `p95_ms` 为小样本 nearest-rank 且默认等于最大值。
- **本地验证**：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过；`cargo test --workspace --all-targets` **278 passed、0 failed、0 ignored**（`note-core` 41、`note-bench` 2、`note-desktop` 121、`note-runtime` 85、`note-mcp` 17、`note-cli` 12；另有 1 项 `#[cfg(unix)]` 租约路径测试不在 Windows 运行）。新增 `note-bench` 2 项（合成库确定性、96 篇固定质量门槛）、`note-core` 3 项（`capped_search_matches_full_ranking_for_every_limit`：对每个 `limit=1..N` 与 `limit=N` 完整排序逐项比较路径/分数/总数/omitted；`metadata_only_update_keeps_graph_cache_and_title_change_rebuilds_it`：仅 summary 更新不改写 `graph.json`、标题更新刷新图；`early_stop_bounds_index_drift_warnings_to_examined_candidates`：锁定尾部诊断边界）与 `note-desktop` 2 项（搜索列表有效租约摘要、`read_by_path` 同源警告文本与集合）。原有掉电/故障注入、缓存损坏重建、外部编辑、并发、租约/接管、信任失效与桌面无头/逻辑/回归测试全部通过。
- **三平台 CI 验证（2026-12-19）**：修复 macOS FSEvents 下真实 watcher 忽略写入测试的时序假设后，最终代码提交 `e5a0a0e` 的 [run 50450483369](https://github.com/sorbte/note/actions/runs/50450483369) **Windows / Ubuntu / macOS 全部 success**：Windows 278 passed、Ubuntu 277、macOS 277，0 failed（详见 §6.1）。不发布生产版本；后续纯文档提交由同一 CI 继续验证。
- **仍有限制/未完成**：没有真实库/查询标定、人工相关性标注、nDCG、稳健 p95 分位统计或 RSS 采样（基准输出 nearest-rank `p95_ms`，但默认 3/7 个样本时等于最大值，未用于验收结论）；本地 Windows 以 release profile 跑基准，并正常提交/推送触发 GitHub Actions 三平台 CI（结果见 §6.1）。每次 `search` 仍有约 200 ms 的固定无变更对账；桌面 base 的列表采集与 doctor 仍各读全库一遍，未改为 core 单次快照；`browse::list_notes` 宽命中（limit 2000）仍需回源校验所有候选；搜索弹层仍在 UI 调用线程同步执行，宽命中约 0.7 s 阻塞未解决；每帧派生列表/图谱、空闲 900 ms 当前笔记全读、嵌入逐帧读盘、重复 VaultChanged/保存 base 提交等未改。不发布生产版本。
