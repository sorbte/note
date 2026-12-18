//! Settings page: local stdio MCP, remote HTTP MCP, background/tray/patrol/
//! notification preferences, UI defaults and diagnostics.

use eframe::egui::{self, RichText};

use crate::app::NoteApp;
use crate::runtime_glue::{
    STDIO_MODES, ScheduleMode, http_status_text, patrol_run_summary, stdio_client_snippet,
    stdio_mode_label, try_update_settings,
};
use crate::ui_widgets::{
    ACCENT_DARK, CARD_BG, ERR_COLOR, MUTED, OK_COLOR, SOFT_ACCENT_BG, SOFT_ERR_BG, SOFT_OK_BG,
    SOFT_WARN_BG, WARN_COLOR, badge, banner, muted, section_heading,
};

impl NoteApp {
    pub(crate) fn render_settings_view(&mut self, ui: &mut egui::Ui) {
        let mut save_http = false;
        let mut save_bg = false;
        let mut pause_clicked = false;
        let mut patrol_clicked = false;
        let mut save_ui_choice: Option<String> = None;
        let mut clear_log = false;
        // Snapshot of effective (persisted/applied) settings for honest
        // "当前生效" summaries while a draft may differ or have failed to save.
        let effective_background = self.runtime.settings().background.clone();
        let patrol_in_flight = self.patrol_in_flight();

        egui::ScrollArea::vertical()
            .id_salt("settings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(RichText::new("设置").size(18.0).strong());
                muted(
                    ui,
                    "本机桌面设置（HTTP MCP、令牌、托盘/自启、巡检、通知、UI 偏好）保存在本机用户配置目录，不写入 vault；stdio 开关与写权限模式写入 vault 的 .note/config.toml。两个 MCP 入口默认都关闭，需要手动开启。",
                );
                if let Some(err) = &self.settings_error {
                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                }
                if let Some(ok) = &self.settings_ok {
                    banner(ui, ok, SOFT_OK_BG, OK_COLOR);
                }
                ui.add_space(6.0);

                // ---------------------------------------------------------
                // 1. Local stdio MCP
                // ---------------------------------------------------------
                section_heading(ui, "MCP · 本地 stdio");
                egui::Frame::NONE
                    .fill(CARD_BG)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        let mut enabled = self.stdio_enabled;
                        if ui
                            .checkbox(&mut enabled, "开启本地 stdio MCP（默认关闭）")
                            .on_hover_text("写入 vault 的 .note/config.toml（note.set_stdio_config）；关闭时 `note mcp` 明确拒绝服务")
                            .changed()
                        {
                            self.apply_stdio(enabled, self.stdio_mode);
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label("stdio 写权限模式：");
                            let mut mode = self.stdio_mode;
                            egui::ComboBox::from_id_salt("stdio_mode_combo")
                                .selected_text(stdio_mode_label(mode))
                                .show_ui(ui, |ui| {
                                    for candidate in STDIO_MODES {
                                        ui.selectable_value(
                                            &mut mode,
                                            candidate,
                                            stdio_mode_label(candidate),
                                        );
                                    }
                                });
                            if mode != self.stdio_mode {
                                self.apply_stdio(self.stdio_enabled, mode);
                            }
                        });
                        muted(
                            ui,
                            "开关与模式保存在 vault 的 .note/config.toml；stdio 由本地 AI 客户端按会话启动 `note mcp --vault <路径>`，不依赖桌面应用常驻。",
                        );
                        if let Some(err) = &self.stdio_error {
                            banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                        }
                        if let Some(ok) = &self.stdio_ok {
                            banner(ui, ok, SOFT_OK_BG, OK_COLOR);
                        }
                        ui.label(RichText::new("客户端配置片段（command `note`, args `[\"mcp\",\"--vault\",\"<vault 绝对路径>\"]`）：").size(12.5));
                        let snippet = stdio_client_snippet(&self.vault_root);
                        egui::Frame::NONE
                            .fill(egui::Color32::WHITE)
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&snippet).monospace().size(12.0),
                                    )
                                    .wrap(),
                                );
                            });
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("复制客户端配置片段").clicked() {
                                ui.ctx().copy_text(snippet.clone());
                                self.set_status("已复制 stdio 客户端配置片段到剪贴板");
                            }
                            if ui.button("复制 vault 绝对路径").clicked() {
                                ui.ctx().copy_text(self.vault_root.to_string_lossy().into_owned());
                                self.set_status("已复制 vault 绝对路径");
                            }
                        });
                    });
                ui.add_space(8.0);

                // ---------------------------------------------------------
                // 2. Remote HTTP MCP
                // ---------------------------------------------------------
                section_heading(ui, "MCP · 远程 Streamable HTTP（由本桌面应用托管）");
                let status = self.http_status.clone();
                let status_text = http_status_text(&status);
                let (status_bg, status_fg) = if status.running {
                    (SOFT_OK_BG, OK_COLOR)
                } else if status.error.is_some() {
                    (SOFT_ERR_BG, ERR_COLOR)
                } else {
                    (SOFT_WARN_BG, WARN_COLOR)
                };
                let effective_http = self.runtime.settings().http.clone();
                egui::Frame::NONE
                    .fill(CARD_BG)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        banner(
                            ui,
                            &format!("HTTP MCP 运行状态：{status_text}"),
                            status_bg,
                            status_fg,
                        );
                        muted(
                            ui,
                            &format!(
                                "当前生效配置：{}；监听 {}:{}；写权限：{}；令牌：{}",
                                if effective_http.enabled {
                                    "已开启"
                                } else {
                                    "已关闭（默认）"
                                },
                                effective_http.bind_addr,
                                effective_http.port,
                                if effective_http.write_enabled {
                                    "read-write（允许写工具）"
                                } else {
                                    "read-only（默认只读）"
                                },
                                if effective_http
                                    .bearer_token
                                    .as_deref()
                                    .is_some_and(|t| !t.trim().is_empty())
                                {
                                    "已设置"
                                } else {
                                    "未设置"
                                }
                            ),
                        );
                        ui.checkbox(
                            &mut self.http_form.enabled,
                            "开启 HTTP MCP（默认关闭；由桌面应用托管，关闭窗口时按后台能力驻留）",
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label("监听地址");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.http_form.bind_addr)
                                    .desired_width(170.0)
                                    .hint_text("127.0.0.1"),
                            );
                            ui.label("端口");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.http_form.port)
                                    .desired_width(70.0)
                                    .hint_text("8790"),
                            );
                        });
                        muted(
                            ui,
                            "默认只绑定 loopback（127.0.0.1）；非 loopback 必须启用 TLS（证书与私钥 PEM 路径）或显式确认位于可信 TLS 反向代理之后。端口须为 1–65535。",
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label("访问令牌 Bearer");
                            let show = self.http_form.show_token;
                            ui.add(
                                egui::TextEdit::singleline(&mut self.http_form.bearer_token)
                                    .password(!show)
                                    .desired_width(330.0)
                                    .hint_text("点击“生成令牌”，或粘贴自定义令牌"),
                            );
                            let mut show_toggle = show;
                            if ui.checkbox(&mut show_toggle, "显示").changed() {
                                self.http_form.show_token = show_toggle;
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button("生成令牌")
                                .on_hover_text("生成随机 Bearer 令牌并复制到剪贴板；保存 HTTP 设置后生效")
                                .clicked()
                            {
                                self.http_form.generate_token();
                                self.http_form.show_token = true;
                                ui.ctx().copy_text(self.http_form.bearer_token.clone());
                                self.set_status(
                                    "已生成新令牌并复制到剪贴板；点击“保存 HTTP 设置”后生效",
                                );
                            }
                            if ui
                                .button("轮换令牌")
                                .on_hover_text("生成新令牌并复制；保存后 HTTP 服务重启并使用新令牌，旧令牌立即失效")
                                .clicked()
                            {
                                let token = self.http_form.rotate_token();
                                self.http_form.show_token = true;
                                ui.ctx().copy_text(token);
                                self.set_status(
                                    "已轮换生成新令牌并复制到剪贴板；保存 HTTP 设置后旧令牌失效",
                                );
                            }
                            if ui.button("复制令牌").clicked() {
                                if self.http_form.bearer_token.trim().is_empty() {
                                    self.set_status("当前没有令牌可复制");
                                } else {
                                    ui.ctx().copy_text(self.http_form.bearer_token.clone());
                                    self.set_status("已复制 HTTP 令牌到剪贴板（不会写入日志）");
                                }
                            }
                        });
                        ui.checkbox(
                            &mut self.http_form.write_enabled,
                            "允许 HTTP 写入工具（默认只读；关闭时写工具返回 READ_ONLY）",
                        );
                        ui.checkbox(
                            &mut self.http_form.allow_remote_without_tls,
                            "我确认该服务位于可信 TLS 反向代理之后，允许非 loopback 且不启用 TLS",
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label("TLS 证书 PEM 路径（可选）");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.http_form.tls_cert_path)
                                    .desired_width(300.0)
                                    .hint_text("留空=不启用 TLS"),
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("TLS 私钥 PEM 路径（可选）");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.http_form.tls_key_path)
                                    .desired_width(300.0)
                                    .hint_text("留空=不启用 TLS"),
                            );
                        });
                        muted(
                            ui,
                            "启用 HTTP 时必须提供非空令牌；证书/私钥必须成对配置且可读；TLS 文件或配置校验失败会被 runtime 拒绝并保留旧设置。令牌只保存在本机配置目录，不写入 vault。",
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button("保存 HTTP 设置")
                                .on_hover_text("校验→持久化→应用（必要时重启 HTTP 服务）；失败时保留旧设置并显示错误")
                                .clicked()
                            {
                                save_http = true;
                            }
                            if status.running
                                && let (Some(scheme), Some(addr)) =
                                    (status.scheme.as_deref(), status.bound_addr.as_deref())
                            {
                                muted(ui, &format!("MCP 端点：{scheme}://{addr}/mcp"));
                            }
                        });
                    });
                ui.add_space(8.0);

                // ---------------------------------------------------------
                // 3. Background, tray, patrol, notifications
                // ---------------------------------------------------------
                section_heading(ui, "后台驻留、托盘、开机自启、巡检与通知");
                let recent = self.runtime.recent_patrol().cloned();
                let background_required = self.runtime.is_background_required();
                let paused_now = self
                    .runtime
                    .settings()
                    .background
                    .patrol
                    .notifications_paused;
                egui::Frame::NONE
                    .fill(CARD_BG)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        muted(
                            ui,
                            if background_required {
                                "当前后台驻留：需要（HTTP / 巡检 / 自启 / 托盘驻留任一开启）。系统托盘可用时关闭窗口会隐藏到托盘并保留未保存编辑；托盘“退出”或顶部“退出应用”会先做未保存确认，再停止 HTTP、巡检调度并结束进程。托盘不可用时关窗不会隐藏，改为退出确认/直接退出。"
                            } else {
                                "当前后台驻留：不需要（HTTP、巡检、自启、托盘驻留均关闭）。关闭窗口即退出应用；没有常驻后台进程或独立守护进程。"
                            },
                        );
                        muted(
                            ui,
                            &format!(
                                "当前生效：托盘驻留 {} · 开机自启 {} · 后台巡检 {} · 通知{}（未保存的草稿与生效值分开展示；保存失败时草稿保留且旧设置继续生效）",
                                if effective_background.tray_resident { "开" } else { "关" },
                                if effective_background.autostart { "开" } else { "关" },
                                if effective_background.patrol.enabled { "开" } else { "关" },
                                if effective_background.patrol.notifications_paused { "已暂停" } else { "开启" },
                            ),
                        );
                        ui.checkbox(
                            &mut self.background_form.tray_resident,
                            "关闭窗口时驻留系统托盘（托盘驻留）",
                        );
                        ui.checkbox(
                            &mut self.background_form.autostart,
                            "开机自启（登录后隐藏启动到托盘；仅显式开启时注册当前可执行路径，关闭时移除）",
                        );
                        ui.separator();
                        ui.checkbox(
                            &mut self.background_form.patrol_enabled,
                            "启用后台定时巡检（只读检查；不修改 Markdown、不调用 AI、不自动修复）",
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label("巡检调度：");
                            let mut schedule_mode = self.background_form.schedule_mode;
                            egui::ComboBox::from_id_salt("patrol_schedule_mode")
                                .selected_text(schedule_mode.label())
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut schedule_mode,
                                        ScheduleMode::Daily,
                                        ScheduleMode::Daily.label(),
                                    );
                                    ui.selectable_value(
                                        &mut schedule_mode,
                                        ScheduleMode::Interval,
                                        ScheduleMode::Interval.label(),
                                    );
                                });
                            self.background_form.schedule_mode = schedule_mode;
                            match schedule_mode {
                                ScheduleMode::Daily => {
                                    ui.label("每天");
                                    ui.add(
                                        egui::DragValue::new(&mut self.background_form.daily_hour)
                                            .range(0..=23)
                                            .suffix(" 时"),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.background_form.daily_minute)
                                            .range(0..=59)
                                            .suffix(" 分"),
                                    );
                                    muted(
                                        ui,
                                        "按本机时区墙钟；错过时下次启动/唤醒最多补跑一次，不连续补发。",
                                    );
                                }
                                ScheduleMode::Interval => {
                                    ui.label("每");
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut self.background_form.interval_minutes,
                                        )
                                        .range(1..=10080)
                                        .suffix(" 分钟"),
                                    );
                                    muted(
                                        ui,
                                        "从启用时刻起算一个周期；错过的间隔最多补跑一次。",
                                    );
                                }
                            }
                        });
                        ui.label(RichText::new("检查范围：").size(12.5));
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(
                                &mut self.background_form.scope_review_expired,
                                "待复核 / 已过期 / 信任失效",
                            );
                            ui.checkbox(
                                &mut self.background_form.scope_link_structure,
                                "断链 / 重复块 ID / 歧义 wikilink / 嵌入环",
                            );
                            ui.checkbox(
                                &mut self.background_form.scope_index_health,
                                "索引健康",
                            );
                        });
                        ui.separator();
                        ui.checkbox(
                            &mut self.background_form.system_notifications,
                            "系统通知（默认仅摘要/数量，避免锁屏泄露标题/正文）",
                        );
                        ui.checkbox(
                            &mut self.background_form.in_app_notifications,
                            "应用内通知（写入通知中心）",
                        );
                        ui.checkbox(
                            &mut self.background_form.include_titles_in_notifications,
                            "系统通知中包含笔记标题（默认关闭）",
                        );
                        ui.horizontal_wrapped(|ui| {
                            badge(
                                ui,
                                if paused_now {
                                    "通知已暂停"
                                } else {
                                    "通知开启"
                                },
                                if paused_now { WARN_COLOR } else { OK_COLOR },
                            );
                            if ui
                                .button(if paused_now {
                                    "继续通知"
                                } else {
                                    "暂停通知"
                                })
                                .clicked()
                            {
                                pause_clicked = true;
                            }
                            if ui
                                .button("保存后台与巡检设置")
                                .on_hover_text("校验→持久化→应用；失败时保留旧设置并显示错误")
                                .clicked()
                            {
                                save_bg = true;
                            }
                            if ui
                                .button("立即运行巡检")
                                .on_hover_text("提交一次立即巡检请求到后台调度线程并立即返回（即使定时巡检未启用也会执行）；只读、不修改 Markdown、不阻塞界面，完成后自动更新最近运行/通知")
                                .clicked()
                            {
                                patrol_clicked = true;
                            }
                            if patrol_in_flight {
                                badge(ui, "巡检进行中…（后台）", MUTED);
                            }
                        });
                        if patrol_in_flight {
                            muted(
                                ui,
                                "已提交立即巡检：后台调度线程正在执行（只读，不阻塞界面）；完成后自动更新“最近一次巡检”和通知。",
                            );
                        }
                        if let Some(err) = &self.patrol_error {
                            banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                        }
                        if let Some(err) = &self.tray_error {
                            banner(
                                ui,
                                &format!(
                                    "系统托盘不可用：{err}。应用仍可正常使用；--hidden 启动且托盘不可用时会直接显示窗口。"
                                ),
                                SOFT_WARN_BG,
                                WARN_COLOR,
                            );
                        } else if self.tray.is_some() {
                            muted(
                                ui,
                                "系统托盘：可用。菜单：打开窗口 / HTTP MCP 状态 / 后台巡检状态 / 暂停或继续通知 / 退出（显式退出停止 HTTP、巡检并结束进程）。",
                            );
                        }
                        ui.add_space(4.0);
                        section_heading(ui, "最近一次巡检");
                        match &recent {
                            Some(run) => {
                                egui::Frame::NONE
                                    .fill(SOFT_ACCENT_BG)
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        for (idx, line) in patrol_run_summary(run).iter().enumerate() {
                                            let rich = if idx == 0 {
                                                RichText::new(line)
                                                    .size(13.0)
                                                    .strong()
                                                    .color(ACCENT_DARK)
                                            } else {
                                                RichText::new(line).size(12.0)
                                            };
                                            ui.push_id(("settings_patrol_line", idx), |ui| {
                                                ui.add(egui::Label::new(rich).wrap());
                                            });
                                        }
                                    });
                            }
                            None => muted(
                                ui,
                                "尚未运行过巡检；可点击“立即运行巡检”，或启用定时巡检后由后台调度执行。",
                            ),
                        }
                    });
                ui.add_space(8.0);

                // ---------------------------------------------------------
                // 4. UI defaults
                // ---------------------------------------------------------
                section_heading(ui, "界面偏好");
                let current_default = self.runtime.settings().ui.editor_mode_default.clone();
                egui::Frame::NONE
                    .fill(CARD_BG)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("新打开笔记的默认编辑模式：");
                            let mut choice = current_default.clone();
                            egui::ComboBox::from_id_salt("editor_default_mode")
                                .selected_text(match choice.as_str() {
                                    "source" => "source（Markdown 源码）",
                                    _ => "wysiwyg（块编辑，默认）",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut choice,
                                        "wysiwyg".to_string(),
                                        "wysiwyg（块编辑，默认）",
                                    );
                                    ui.selectable_value(
                                        &mut choice,
                                        "source".to_string(),
                                        "source（Markdown 源码）",
                                    );
                                });
                            if choice != current_default {
                                save_ui_choice = Some(choice);
                            }
                        });
                        muted(
                            ui,
                            "图谱布局（circle/grid）、孤立/断链显示与标签过滤保存在 UI 设置中，并在“链接图谱”页修改（UiSettings）；不写入笔记。",
                        );
                    });
                ui.add_space(8.0);

                // ---------------------------------------------------------
                // 5. Diagnostics
                // ---------------------------------------------------------
                section_heading(ui, "运行状态与诊断");
                egui::Frame::NONE
                    .fill(CARD_BG)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "HTTP MCP：{} · 系统托盘：{} · 后台驻留：{}",
                                    http_status_text(&self.http_status),
                                    if self.tray.is_some() {
                                        "可用"
                                    } else {
                                        "不可用（见上方错误）"
                                    },
                                    if self.runtime.is_background_required() {
                                        "需要"
                                    } else {
                                        "不需要"
                                    }
                                ))
                                .size(12.0),
                            )
                            .wrap(),
                        );
                        muted(
                            ui,
                            &format!(
                                "vault：{} · 本机配置目录：{}",
                                self.vault_root.display(),
                                self.runtime.paths().config_dir.display()
                            ),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("错误/警告日志（{}）", self.error_log.len())).size(12.5).strong());
                            if ui
                                .add_enabled(!self.error_log.is_empty(), egui::Button::new("清空日志"))
                                .clicked()
                            {
                                clear_log = true;
                            }
                        });
                        if self.error_log.is_empty() {
                            muted(ui, "暂无错误日志。");
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("error_log_scroll")
                                .max_height(160.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (idx, line) in self.error_log.iter().rev().take(20).enumerate() {
                                        ui.push_id(("error_log_line", idx), |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!("· {line}"))
                                                        .size(11.5)
                                                        .color(ERR_COLOR),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    }
                                });
                        }
                    });
                ui.add_space(12.0);
            });

        // Apply actions after the scroll area (keeps borrows simple).
        if save_http {
            self.apply_http_settings();
            ui.ctx().request_repaint();
        }
        if save_bg {
            self.apply_background_settings();
            ui.ctx().request_repaint();
        }
        if pause_clicked {
            self.toggle_notifications_paused();
            ui.ctx().request_repaint();
        }
        if patrol_clicked {
            self.request_patrol_now();
            ui.ctx().request_repaint();
        }
        if let Some(choice) = save_ui_choice {
            let mut candidate = self.runtime.settings().clone();
            candidate.ui.editor_mode_default = choice;
            match try_update_settings(&mut self.runtime, candidate) {
                Ok(effective) => {
                    self.default_editor_mode =
                        crate::editor::EditorMode::from_setting(&effective.ui.editor_mode_default);
                    self.settings_error = None;
                    self.settings_ok = Some("默认编辑模式已保存".to_string());
                    self.set_status("默认编辑模式已保存（对之后打开的笔记生效）");
                }
                Err(err) => {
                    self.settings_error = Some(err);
                    self.settings_ok = None;
                }
            }
            ui.ctx().request_repaint();
        }
        if clear_log {
            self.error_log.clear();
        }
    }
}
