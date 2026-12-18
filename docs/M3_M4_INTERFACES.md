# M3/M4 内部接口约定（已实现）

> 状态：本文件是 M3/M4 并行实施时的工作契约，现已按契约落地并通过测试，保留为内部接口参考；行为、验证与已知边界以 [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) 和源码/测试为准。实现中的补充/偏差见 §5。项目名 `note`，纯 Rust；M3 为 `note-desktop`，M4 后台服务在内部 crate `note-runtime`（保持非 UI 服务可无窗口测试；桌面应用依赖它）。HTTP 传输在 `note-mcp::http`。

## 1. `note-mcp::http`（http-agent 所有）

在 `crates/note-mcp/src/http.rs` 提供并 `pub mod http;` 导出：

```rust
#[derive(Debug, Clone)]
pub struct HttpTlsConfig {
    pub cert_path: std::path::PathBuf, // PEM 证书链
    pub key_path: std::path::PathBuf,  // PEM 私钥
}

#[derive(Debug, Clone)]
pub struct HttpServerConfig {
    pub bind_addr: String,          // 默认 "127.0.0.1"；端口 0 表示测试取随机端口
    pub port: u16,
    pub write_mode: note_core::config::McpWriteMode, // ReadOnly(默认) 或 ReadWrite
    pub bearer_token: String,       // 必须非空；Authorization: Bearer <token>
    pub tls: Option<HttpTlsConfig>, // Some 时 HTTPS
    pub allow_remote_without_tls: bool, // 仅显式声明“位于可信 TLS 反向代理后”才允许非 loopback 且无 TLS
}

#[derive(Debug, Clone)]
pub struct HttpServerHandle { /* ... */ }

impl HttpServerHandle {
    /// 同步启动并等待 listener 就绪；错误用公开 Result<Self, HttpError>（HttpError: Display + Error + Send + Sync + 'static）。
    pub fn start(note: note_core::NoteService, config: HttpServerConfig) -> Result<Self, HttpError>;
    pub fn local_addr(&self) -> std::net::SocketAddr;
    pub fn is_running(&self) -> bool;
    /// 幂等、阻塞直到服务停止且端口释放。
    pub fn shutdown(self);
}
```

校验：token 空、TLS 文件读取/解析失败、非 loopback 且既无 TLS 又未显式 `allow_remote_without_tls` → `start` 返回错误且不监听端口。默认只读由调用方传 `McpWriteMode::ReadOnly`；`ReadWrite` 才允许写工具。

协议：Streamable HTTP 单端点 `POST /mcp`（请求→`application/json` JSON-RPC 响应；通知/响应→`202 Accepted` 空体；GET→`405` 允许 `Allow: POST`；其他路径 404；body 非 JSON/过大/Content-Type 错→4xx 且不泄内部细节）。用现有 `note_mcp::server` JSON 处理逻辑或抽取的等价函数，共用 `call_tool`/`TOOL_NAMES`、工具定义、权限模式、错误对象；不要复制工具实现。必须 bearer 鉴权（所有方法/路径均先校验；错误 401 带 `WWW-Authenticate: Bearer`，不记录 token）。stateless 即可（不要求 Mcp-Session-Id；可支持 `DELETE`→405）。支持 `initialize`、`notifications/initialized`、`tools/list`、`tools/call`、`ping` 既有语义与版本白名单；并发请求要串行化到同一 vault 的现有锁/revision 机制上。

测试放 `crates/note-mcp/tests/http_transport.rs`：真实 TCP 请求，覆盖 401、默认只读（create 返回 READ_ONLY）、写开启 create/update revision 冲突、通知 202、坏 JSON/未知方法/未知工具、GET/其他路径、非 loopback 无 TLS 拒绝、TLS 自签证书成功（`rcgen` 仅 dev-dep）、shutdown 后连接失败、HTTP 与 stdio/核心共用 vault。`crates/note-mcp/Cargo.toml` 可加 axum/tokio/tower-http/axum-server/rcgen/ureq 等（根 `Cargo.toml` 已有 workspace 依赖）；不要改根 `Cargo.toml`。tls 推荐 `axum-server` 的 `tls-rustls-ring` 或等价纯 Rust 方案。

## 2. `note-runtime`（runtime-agent 所有）

提供本地桌面设置、HTTP 托管、文件监听、自启、巡检调度/去重/通知、HTML 导出。**不得修改用户 vault Markdown；巡检只读**。设置/令牌/巡检去重状态存本机 `<config_dir>`（测试用 `RuntimePaths::custom(tempdir)`），不写入 vault `.note/config.toml`。

```rust
pub struct RuntimePaths { pub config_dir: PathBuf }
impl RuntimePaths {
    pub fn platform_default() -> Self;
    pub fn custom(config_dir: PathBuf) -> Self;
}

pub struct RuntimeError(/* Display + Error + Send + Sync + 'static */);
pub type Result<T> = std::result::Result<T, RuntimeError>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DesktopSettings {
    pub http: HttpSettings,
    pub background: BackgroundSettings,
    pub ui: UiSettings,
}
// 所有设置结构体都要 Default + serde(default) + 未知字段保留（#[serde(default)]）
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HttpSettings {
    pub enabled: bool,              // default false
    pub bind_addr: String,          // default "127.0.0.1"
    pub port: u16,                  // default 8790
    pub write_enabled: bool,        // default false → ReadOnly
    pub bearer_token: Option<String>, // default None；enabled=true 时必须非空
    pub tls_cert_path: Option<String>,
    pub tls_key_path: Option<String>,
    pub allow_remote_without_tls: bool, // default false（显式可信 TLS 反向代理）
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BackgroundSettings {
    pub tray_resident: bool,        // default false
    pub autostart: bool,            // default false
    pub patrol: PatrolSettings,
    pub system_notifications: bool, // default false
    pub in_app_notifications: bool, // default true
    pub include_titles_in_notifications: bool, // default false
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PatrolSettings {
    pub enabled: bool,              // default false
    pub schedule: PatrolSchedule,   // default Daily { hour: 9, minute: 0 }
    pub scope: PatrolScope,
    pub notifications_paused: bool, // default false
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PatrolSchedule {
    Daily { hour: u8, minute: u8 }, // 本机时区墙钟
    Interval { minutes: u32 },      // >= 1
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PatrolScope {
    pub review_expired: bool, // default true
    pub link_structure: bool, // default true
    pub index_health: bool,   // default true
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UiSettings {
    pub graph_layout: String,       // default "circle"; 可选 "grid"
    pub graph_show_isolated: bool,  // default true
    pub graph_show_broken: bool,    // default true
    pub graph_tag_filter: String,   // default ""
    pub editor_mode_default: String,// default "wysiwyg"; 可选 "source"
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NavigationTarget { ReviewDue, Expired, BrokenLink, IndexIssue, Other }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatrolFinding { pub key: String, pub title: String, pub detail: String, pub target: NavigationTarget }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatrolRun {
    pub id: String, pub started_at: DateTime<Utc>, pub finished_at: DateTime<Utc>,
    pub findings: Vec<PatrolFinding>, pub new_findings: usize, pub total_findings: usize,
    pub summary: String, pub notified_system: bool, pub system_notification_error: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InAppNotification { pub id: String, pub created_at: DateTime<Utc>, pub title: String, pub body: String, pub read: bool, pub target: NavigationTarget }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HttpRuntimeStatus { pub running: bool, pub scheme: Option<String>, pub bound_addr: Option<String>, pub error: Option<String> }
#[derive(Clone, Debug)]
pub enum RuntimeEvent {
    VaultChanged,
    HttpStatusChanged(HttpRuntimeStatus),
    PatrolCompleted(PatrolRun),
    NotificationAdded(InAppNotification),
    Error { source: String, message: String },
}

pub struct DesktopRuntime { /* ... */ }
impl DesktopRuntime {
    pub fn new(note: NoteService, paths: RuntimePaths) -> Result<Self>; // 读本机设置；应用初始 HTTP/自启/监听/巡检调度
    pub fn note(&self) -> &NoteService;
    pub fn paths(&self) -> &RuntimePaths;
    pub fn settings(&self) -> &DesktopSettings;
    pub fn validate_settings(settings: &DesktopSettings) -> Result<()>; // enabled HTTP 需非空 token、port>0、schedule 合法；非 loopback 规则
    pub fn update_settings(&mut self, settings: DesktopSettings) -> Result<DesktopSettings>; // 校验→持久化→应用（HTTP 重启/停止，自启仅值变化时应用，巡检重排）；失败不部分生效
    pub fn http_status(&self) -> HttpRuntimeStatus;
    pub fn poll_events(&mut self) -> Vec<RuntimeEvent>;
    pub fn run_patrol_now(&mut self) -> Result<PatrolRun>; // 同步直接运行，保留供嵌入/测试；GUI 不用它阻塞 UI
    pub fn request_patrol_now(&mut self) -> Result<()>; // 非阻塞请求：置位并唤醒调度线程，立即返回；完成/错误经 RuntimeEvent
    pub fn recent_patrol(&self) -> Option<&PatrolRun>;
    pub fn notifications(&self) -> &[InAppNotification];
    pub fn mark_notification_read(&mut self, id: &str) -> Result<()>;
    pub fn set_notifications_paused(&mut self, paused: bool) -> Result<()>;
    pub fn shutdown(&mut self); // 停止 HTTP、监听、调度线程；幂等
    pub fn is_background_required(&self) -> bool; // HTTP enabled || patrol.enabled || autostart || tray_resident
}
pub fn generate_bearer_token() -> String; // 足够随机、不写入日志
pub fn export_note_html(note: &NoteService, id: &str, dest: &Path) -> Result<()>; // 读笔记/图谱；生成自包含安全 HTML（转义原文 HTML、不含脚本、不自动加载远程资源、显示时效/信任/核实者与来源链接）
```

巡检语义见架构 §3.1/§8.2/§11.1：复用 `note_core::doctor::run_doctor` 与派生时效/信任信息；只读；按本机时区墙钟；错过的调度在下次启动/唤醒最多补跑一次；按 finding `key` 去重，只对“新出现/重新出现”的问题发通知（恢复后从已通知集合移除；持久化）；系统通知默认仅摘要/数量，`include_titles_in_notifications=true` 才含标题；`notifications_paused` 暂停系统通知同时保留应用内记录（`in_app_notifications` 控制）；最近一次运行/通知中心持久化或重建方案要稳定，测试需覆盖调度、错过补跑一次、去重、暂停、范围开关、运行后 Markdown/配置不变、通知摘要不含标题默认。系统通知平台实现 best-effort（实际用 `notify-rust 4.19`：Linux XDG、macOS Notification Center、Windows 由其默认已注册 PowerShell AUMID 发 WinRT Toast；若设置未注册的 `"note"` AUMID，WinRT 可能返回 Ok 却静默丢弃，已在实机复现并修复；Windows 系统归属显示 “Windows PowerShell”，标题 `note 巡检`；失败不阻断巡检、在 run/event 记录错误；CI 测试用 fake notifier，Windows 实机真实 Toast 证据见状态文档 §3.1）。**手动立即运行巡检已改为非阻塞**：`request_patrol_now()` 只置 pending flag + 唤醒既有调度线程（`patrol.enabled=false` 也执行），调度线程串行/合并请求，完成 `PatrolCompleted`、新通知 `NotificationAdded`、错误 `Error{source:"patrol"}`；GUI 显示后台进行中徽标直到结果事件。`run_patrol_now` 仅保留同步 API。文件监听用 `notify` + 防抖，忽略 `.note` 内部与缓存；`RuntimeEvent::VaultChanged` 通知 GUI 重新加载。

自启：用户显式切换时用 `auto-launch`，注册完整命令 `"<当前 note-desktop.exe>" --hidden --vault "<绝对 vault>" --cache-dir "<绝对缓存根>" --config-dir "<绝对 config>"`（参数顺序稳定、路径绝对化/含空格转义、不含 token；`note.cache_dir` 是派生每库目录，注册时经往返校验回退到缓存根，确保重新打开同一 `cache_dir`），失败返回错误并保留旧值/回滚。自动化测试用纯函数/注入 fake 后端，不污染本机登录启动项；Windows 实机已实际注册/取消并读取注册值验证（状态文档 §3.1）。`--hidden` 在 Windows/eframe 上仅靠 `with_visible(false)` 不足：托盘可用时首次 tick/render 额外发一次性 `ViewportCommand::Visible(false)`，托盘“打开窗口”取消门控；无托盘时仍显示窗口。

测试放 `crates/note-runtime/tests/` 与模块 `#[cfg(test)]`；`crates/note-runtime/Cargo.toml` 与 `src/**` 归 runtime-agent；不要改根 `Cargo.toml` 或 `crates/note-desktop`。

## 3. `note-desktop`（gui-agent 所有）

纯 Rust eframe/egui 0.38.1 原生应用，**不使用 WebView/浏览器/本地 HTML UI**；直接调用 `note-core` 与 `note-runtime`。`crates/note-desktop/Cargo.toml` 可加依赖（根已配 eframe/tray-icon/muda/note-runtime），不要改根 `Cargo.toml`/`note-runtime`/`note-mcp`。启动参数支持 `--vault <DIR>`（缺省 `NOTE_VAULT` 或当前目录）、`--cache-dir <DIR>`、`--config-dir <DIR>`（测试/隔离）、`--hidden`（托盘隐藏启动）。`note-desktop` 需有 `lib.rs` + `main.rs`；`main.rs` 解析参数、`NoteService::open_system`、`RuntimePaths`、启动 `DesktopRuntime` 并调用 eframe。

界面按架构 §8.2/§8.3/§8.4/§11.1 实现，至少：
- 笔记列表/搜索与筛选（标签、kind、状态、时效、信任；评审视图显式看未信任；排序）；待处理/评审视图（待复核、过期、未核实、未信任、断链/歧义/块/嵌入环、索引异常；来自 doctor/lists）；默认不混入未信任。
- 块级 WYSIWYG + Markdown 源码模式：顶层块原始片段映射，仅编辑过的块重序列化；标题、列表、任务列表、表格、代码块、引用、链接/wikilink、块 ID、块引用/嵌入；未识别/原始 HTML 按源文本保留不执行；远程图片不自动加载；外部链接点击才打开系统浏览器。允许块编辑用点击进入编辑态 + 富文本渲染，但必须在 docs/已知限制如实说明内联编辑能力。源码模式整篇 raw body 编辑。
- 反向链接面板（来源笔记、块/标题上下文、类型、歧义/断链标记、跳转）；完整链接图谱 + 当前笔记邻域（egui 自绘节点/边，过滤孤立/断链/标签，布局偏好存 UiSettings）；块引用/嵌入只读显示并检测缺失/环。
- 元数据/时效面板（tags/kind/applies_to/sources/review_after/expires_at/status/superseded_by；显示派生状态；标记已核实 human；显示 AI/人工核实来源与依据；评审策略/日期可清空）；信任评审面板（effective/declared、评审者、时间、依据、正文摘要失效；提升必须填 basis，GUI 记 human；降级）。
- 新建、保存（expected_revision 冲突→提示“重新加载/查看差异/保留我的副本”，绝不静默覆盖；本地外部变更发现→未修改自动重载，有脏缓冲显示冲突不替换）；重命名/移动（更新回链报告 + 失败如实展示）；直接删除（人工二次确认，明确不可恢复，无回收站）；归档。
- AI 租约提示（`read.lease`：“AI 正在编辑（到期）”）；人工保存/接管按钮；冲突不静默覆盖。外部文件监听事件触发刷新/后台 reconcile，不阻塞输入。
- 设置页：stdio 开关与模式（写 vault 配置 `.note/config.toml`，用 `note.set_stdio_config`）；HTTP 开关/地址/端口/令牌生成·复制·轮换/写权限/状态/错误（用 `DesktopRuntime` 的 HttpSettings）；自启、托盘/关窗、巡检开关/每日时间或间隔/范围/系统通知/应用内通知/是否包含标题/暂停恢复/最近运行/立即运行；复制 stdio 客户端配置片段（command `note`, args `["mcp","--vault","<当前 vault 绝对路径>"]`）。
- M4 托盘：`tray-icon`/`muda` 原生托盘图标（纯 Rust 自绘 RGBA，可不带外部资源文件），菜单打开窗口、暂停/继续通知、HTTP/巡检状态、退出；关窗在后台能力开启时隐藏并驻留；全部关闭时退出；显式退出停止 runtime 并退出；`--hidden` 启动不显示窗口。若托盘在当前环境创建失败，不要崩溃，记录错误并继续可用（在验证限制说明）。
- 通知中心：应用内通知列表/未读、点击按 NavigationTarget 跳到待复核/过期/断链/索引等视图；系统通知默认摘要；支持 HTML 导出（`export_note_html`，按钮导出到 vault `exports/<slug>.html` 或等价明确路径并展示结果）、带时效/信任/核实者阅读预览。
- 必须可在 `cargo test -p note-desktop` 下无桌面窗口测试纯逻辑：Markdown 顶层块解析/未编辑片段保留/未知语法保留/任务勾选/表格序列化/源码切换往返、冲突/外部修改状态机、租约状态显示、搜索/评审列表状态、筛选、HTML 安全转义（无脚本、原文 HTML 转义、外部资源不自动加载）、设置/HTTP状态展示、导出文件生成；GUI 渲染代码可编译但不要求无头截图。写测试不要修改用户真实 vault/配置/注册表。
- 已知限制需如实写入 docs：egui 编辑能力、系统通知点击跳转若未实现仅应用内跳转、托盘在无桌面/CI 不弹、PDF 导出未做（HTML 是 M4 增强）。

## 4. 写入范围

- http-agent：`crates/note-mcp/**`（含 Cargo.toml/tests/http_transport.rs）。
- runtime-agent：`crates/note-runtime/**`。
- gui-agent：`crates/note-desktop/**`。
- lead：根 `Cargo.toml`/`Cargo.lock`、`docs/**`、`.github/workflows/ci.yml`、`README.md`、集成修复、最终 CI/验收。任何超出范围的修改先告知 lead。

所有 agent 完成后汇报：改了哪些文件、关键接口偏差、执行过的命令与结果、未完成/风险、给 lead 的集成注意事项；不要 commit/push。

## 5. 实现结果补充与偏差（2026-12-18）

- `note-mcp::http`：`HttpServerHandle` 为 `Clone + Send + Sync + Debug`，最后一个 clone drop 或 `shutdown` 都会停止并 join 线程；`HttpServerConfig` 使用手写 `Debug` 将 bearer token 显示为 `<redacted>`；请求体上限 2 MiB；stateless，不签发 `Mcp-Session-Id`、不提供 GET SSE（GET/DELETE/PUT 返回 405 + `Allow: POST`）；非 loopback 的正向 TLS 监听未做（避免暴露网卡），但 loopback TLS 真实握手与非 loopback 无 TLS 拒绝已测试。
- `note-runtime`：除契约 API 外还导出 `with_backends(note, paths, notifier, autostart)` 用于测试注入 fake 系统通知/自启后端，以及 `render_html`、`export_note_html_path` 与各子模块；本机文件名为 `desktop-settings.toml`、`patrol-state.json`（原子写，Unix 0600）；通知仅在本轮 `new_findings > 0` 时发应用内/系统各一条（最新在前、最多 200 条），系统通知标题 `note 巡检`，默认仅摘要，`include_titles_in_notifications=true` 才追加最多 5 个新 finding 标题；`notifications_paused` 只抑制系统通知。巡检 key：`review_due:<path>`、`expired:<path>`、`trust_invalidated:<path>`、`index:unavailable`、`issue:<kind>:<path|id|global>`；普通未核实/未信任不产生 finding。`notifications()` 最新在前；`shutdown` 可能等待当前巡检完成。另有 `request_patrol_now` 非阻塞请求（返回立即、调度线程串行/合并、事件回传）与自启完整参数/缓存根往返校验；Windows 通知不设置未注册 AUMID。
- `note-desktop`：按契约实现；`note_desktop` 是 crate 名、二进制 `note-desktop`；除 eframe 外使用 `tray-icon`/`muda`/`webbrowser`。块级 WYSIWYG 是点击块进入编辑态的 MVP 实现（编辑态行内 Markdown 源文本可见），图片/附件占位不加载，嵌入只支持笔记/块/标题，无 PDF。Windows 实机已验证真实窗口编辑/保存/退出确认/搜索/图谱/评审/设置/通知中心、原生托盘隐藏/恢复/菜单暂停与退出、真实 Toast、自启注册/取消与按注册命令模拟登录的 `--hidden` 隐藏启动/托盘恢复（状态文档 §3.1）；`--hidden` 用一次性 `ViewportCommand::Visible(false)` 门控（托盘无则显示）；GUI 手动巡检改用非阻塞 `request_patrol_now` + 事件。Linux/macOS 原生桌面、真实注销重新登录、真实外链浏览器打开与系统通知点击跳转未验证/未接入。桌面端人工核实/信任评审记 `human`，AI 来源单独展示；未保存修改保护与冲突状态机见 `session.rs`/`tests/desktop_logic.rs`。
- 根 `Cargo.toml`：新增 workspace 成员 `note-runtime`、`note-desktop`；因 `eframe 0.38.1` 的 MSRV，`rust-version` 提升为 `1.95`（本地验证工具链 1.100.1）；新增 GUI/HTTP/运行时依赖见根 manifest 与 `Cargo.lock`；CI Ubuntu 增装 `libxcb-*`、`libxkbcommon-dev`、X11/Wayland、GTK3、`libayatana-appindicator3-dev`、`libxdo-dev` 等原生库。
- `export_note_html(note, id, dest)`：`dest` 为完整目标文件路径（自动建父目录；若已是目录报错）；`export_note_html_path` 返回相同 dest。GUI 导出 `<vault>/exports/<净化标题>.html`，固定覆盖同 slug 文件。
