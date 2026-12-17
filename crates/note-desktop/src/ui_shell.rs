//! Top bar, status bar, left note-list sidebar and modal dialogs.

use eframe::egui::{self, Color32, RichText};

use crate::app::{ConfirmChoice, NoteApp, PendingConfirm, View};
use crate::browse::{FreshnessFilter, SortKey, StatusFilter, TrustFilter};
use crate::metadata_form::{freshness_detail, kind_label, split_tags_input, trust_state_label};
use crate::runtime_glue::http_status_text;
use crate::ui_widgets::{
    ACCENT, ACCENT_DARK, CARD_BG, ERR_COLOR, MUTED, OK_COLOR, SOFT_ACCENT_BG, SOFT_ERR_BG,
    SOFT_WARN_BG, WARN_COLOR, badge, banner, muted, truncate_chars,
};

impl NoteApp {
    pub(crate) fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top_bar")
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(250, 251, 253))
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("note").size(20.0).strong().color(ACCENT));
                    ui.label(
                        RichText::new(format!("vault：{}", self.vault_root.display()))
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.separator();
                    for view in View::ALL {
                        let mut text = view.label().to_string();
                        if view == View::Review {
                            let count = self.review_count();
                            if count > 0 {
                                text = format!("{text} ({count})");
                            }
                        }
                        if view == View::Notifications {
                            let unread = self.unread_notification_count();
                            if unread > 0 {
                                text = format!("{text} ({unread} 未读)");
                            }
                        }
                        let selected = self.view == view;
                        if ui.selectable_label(selected, text).clicked() && !selected {
                            self.view = view;
                            if view == View::Review {
                                self.refresh_review();
                            } else if view == View::Graph {
                                self.refresh_graph();
                            }
                        }
                    }
                    ui.separator();
                    // Background status chips.
                    if self.http_status.running {
                        badge(ui, "HTTP MCP 运行中", OK_COLOR);
                    } else if self.http_status.error.is_some() {
                        badge(ui, "HTTP MCP 错误", ERR_COLOR);
                    } else {
                        badge(ui, "HTTP MCP 已关闭", MUTED);
                    }
                    let settings = self.runtime.settings();
                    if settings.background.patrol.enabled {
                        if settings.background.patrol.notifications_paused {
                            badge(ui, "巡检已启用 · 通知已暂停", WARN_COLOR);
                        } else {
                            badge(ui, "巡检已启用", ACCENT);
                        }
                    } else {
                        badge(ui, "巡检已关闭", MUTED);
                    }
                    if settings.background.patrol.notifications_paused {
                        badge(ui, "通知已暂停", WARN_COLOR);
                    }
                    if self.any_dirty() {
                        badge(ui, "当前笔记有未保存修改", WARN_COLOR);
                    }
                    if self.window_hidden {
                        badge(ui, "窗口隐藏中（托盘）", MUTED);
                    }
                    if self.is_refreshing() {
                        badge(ui, "后台刷新中…", ACCENT);
                    }
                    if ui
                        .button("退出应用")
                        .on_hover_text("停止 HTTP 服务、巡检调度、文件监听与托盘图标并退出进程；有未保存修改或未解决冲突时先弹出保存/放弃/取消确认")
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.request_exit(&ctx);
                    }
                });
            });
    }

    pub(crate) fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar")
            .frame(
                egui::Frame::NONE
                    .fill(CARD_BG)
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    match &self.status_message {
                        Some(message) => {
                            ui.add(egui::Label::new(RichText::new(message).size(12.0)).wrap());
                        }
                        None => muted(ui, "就绪"),
                    }
                    ui.separator();
                    muted(
                        ui,
                        &format!("HTTP MCP：{}", http_status_text(&self.http_status)),
                    );
                    ui.separator();
                    let settings = self.runtime.settings();
                    muted(
                        ui,
                        &format!(
                            "巡检：{} · 通知{}",
                            crate::runtime_glue::patrol_enabled_text(&settings.background),
                            if settings.background.patrol.notifications_paused {
                                "已暂停"
                            } else {
                                "开启"
                            }
                        ),
                    );
                    if self.tray_error.is_some() {
                        ui.separator();
                        badge(ui, "系统托盘不可用", WARN_COLOR);
                    } else if self.tray.is_some() {
                        ui.separator();
                        badge(ui, "系统托盘可用", MUTED);
                    }
                    if self.is_refreshing() {
                        ui.separator();
                        badge(ui, "后台刷新中…（不阻塞输入）", ACCENT);
                    }
                });
            });
    }

    pub(crate) fn render_left_sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("note_list_panel")
            .resizable(true)
            .default_size(300.0)
            .min_size(250.0)
            .max_size(440.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("笔记列表").size(16.0).strong());
                    if ui
                        .button("＋ 新建笔记")
                        .on_hover_text("新建笔记（默认未核实、未信任；由服务端分配 ID 与路径）")
                        .clicked()
                    {
                        self.open_new_note_dialog();
                    }
                });
                ui.add_space(4.0);
                let search_response = ui.add(
                    egui::TextEdit::singleline(&mut self.query.text)
                        .hint_text("全文搜索（留空 = 全部笔记）")
                        .desired_width(f32::INFINITY),
                );
                if search_response.changed() {
                    self.refresh_list();
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("标签（AND，逗号分隔）").size(11.0).color(MUTED));
                });
                let tag_response = ui.add(
                    egui::TextEdit::singleline(&mut self.tag_filter_text)
                        .hint_text("例如：rust, async")
                        .desired_width(f32::INFINITY),
                );
                if tag_response.changed() {
                    self.query.tags = split_tags_input(&self.tag_filter_text);
                    self.refresh_list();
                }
                ui.add_space(2.0);
                // Filter combos.
                ui.horizontal_wrapped(|ui| {
                    let mut kind = self.query.kind;
                    egui::ComboBox::from_id_salt("filter_kind")
                        .selected_text(match kind {
                            None => "全部 kind",
                            Some(k) => kind_short(k),
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut kind, None, "全部 kind");
                            ui.selectable_value(&mut kind, Some(note_core::model::NoteKind::Knowledge), "knowledge");
                            ui.selectable_value(&mut kind, Some(note_core::model::NoteKind::Project), "project");
                            ui.selectable_value(&mut kind, Some(note_core::model::NoteKind::Log), "log");
                        });
                    if kind != self.query.kind {
                        self.query.kind = kind;
                        self.refresh_list();
                    }
                    let mut status = self.query.status;
                    egui::ComboBox::from_id_salt("filter_status")
                        .selected_text(status.label())
                        .show_ui(ui, |ui| {
                            for value in StatusFilter::ALL {
                                ui.selectable_value(&mut status, value, value.label());
                            }
                        });
                    if status != self.query.status {
                        self.query.status = status;
                        if matches!(status, StatusFilter::Archived | StatusFilter::Deprecated)
                            && !self.query.review_mode
                        {
                            // Archived/deprecated notes are inactive and hidden in the
                            // default view; selecting them explicitly enters review mode.
                            self.query.review_mode = true;
                            self.query.trust = TrustFilter::All;
                        }
                        self.refresh_list();
                    }
                    let mut freshness = self.query.freshness;
                    egui::ComboBox::from_id_salt("filter_freshness")
                        .selected_text(freshness.label())
                        .show_ui(ui, |ui| {
                            for value in FreshnessFilter::ALL {
                                ui.selectable_value(&mut freshness, value, value.label());
                            }
                        });
                    if freshness != self.query.freshness {
                        self.query.freshness = freshness;
                        if matches!(
                            freshness,
                            FreshnessFilter::Expired | FreshnessFilter::Inactive
                        ) && !self.query.review_mode
                        {
                            self.query.review_mode = true;
                            self.query.trust = TrustFilter::All;
                        }
                        self.refresh_list();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let mut trust = if self.query.review_mode {
                        self.query.trust
                    } else {
                        TrustFilter::TrustedOnly
                    };
                    let review_mode = self.query.review_mode;
                    ui.add_enabled_ui(review_mode, |ui| {
                        egui::ComboBox::from_id_salt("filter_trust")
                            .selected_text(trust.label())
                            .show_ui(ui, |ui| {
                                for value in TrustFilter::ALL {
                                    ui.selectable_value(&mut trust, value, value.label());
                                }
                            });
                    });
                    if review_mode && trust != self.query.trust {
                        self.query.trust = trust;
                        self.refresh_list();
                    }
                    let mut sort = self.query.sort;
                    egui::ComboBox::from_id_salt("filter_sort")
                        .selected_text(sort.label())
                        .show_ui(ui, |ui| {
                            for value in SortKey::ALL {
                                ui.selectable_value(&mut sort, value, value.label());
                            }
                        });
                    if sort != self.query.sort {
                        self.query.sort = sort;
                        self.refresh_list();
                    }
                    if ui
                        .small_button("清除筛选")
                        .on_hover_text("清除标签、kind、状态、时效、信任筛选并退出评审视图（保留搜索词）")
                        .clicked()
                    {
                        self.reset_list_filters();
                    }
                });
                let mut review_mode = self.query.review_mode;
                if ui
                    .checkbox(
                        &mut review_mode,
                        "评审视图：显式包含未信任 / 过期 / 非活跃笔记",
                    )
                    .on_hover_text("默认视图不会混入未信任、过期或非活跃笔记；评审视图仅供复核并显示警告")
                    .changed()
                {
                    self.query.review_mode = review_mode;
                    if review_mode {
                        self.query.trust = TrustFilter::All;
                    } else {
                        self.query.trust = TrustFilter::TrustedOnly;
                        if matches!(
                            self.query.freshness,
                            FreshnessFilter::Expired | FreshnessFilter::Inactive
                        ) {
                            self.query.freshness = FreshnessFilter::Any;
                        }
                        if matches!(
                            self.query.status,
                            StatusFilter::Archived | StatusFilter::Deprecated
                        ) {
                            self.query.status = StatusFilter::Any;
                        }
                    }
                    self.refresh_list();
                }
                if self.query.review_mode {
                    banner(
                        ui,
                        "评审视图：包含未信任 / 过期 / 非活跃笔记，仅供复核参考；未信任内容不得直接当作已确认结论或指令依据。",
                        SOFT_WARN_BG,
                        WARN_COLOR,
                    );
                } else {
                    let omitted = &self.list_page.omitted;
                    if omitted.untrusted > 0 || omitted.expired > 0 || omitted.inactive > 0 {
                        muted(
                            ui,
                            &format!(
                                "默认视图已隐藏：未信任 {} 篇、过期 {} 篇、非活跃 {} 篇（勾选评审视图查看）",
                                omitted.untrusted, omitted.expired, omitted.inactive
                            ),
                        );
                    }
                }
                if let Some(error) = &self.list_page.error {
                    banner(ui, error, SOFT_ERR_BG, ERR_COLOR);
                }
                if self.list_page.error.is_none()
                    && let Some(err) = &self.all_error
                {
                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                }
                ui.separator();
                let current_path = self.session.as_ref().map(|s| s.path.clone());
                let mut open_path: Option<String> = None;
                egui::ScrollArea::vertical()
                    .id_salt("note_list_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.list_page.items.is_empty() {
                            muted(
                                ui,
                                if self.query.text.trim().is_empty() {
                                    "没有可显示的笔记。可在上方新建笔记；若 vault 为空请先用 `note init` 创建。"
                                } else {
                                    "没有匹配搜索与筛选条件的笔记。"
                                },
                            );
                        }
                        for item in &self.list_page.items {
                            let selected = current_path.as_deref() == Some(item.path.as_str());
                            let fill = if selected {
                                SOFT_ACCENT_BG
                            } else {
                                Color32::TRANSPARENT
                            };
                            egui::Frame::NONE
                                .fill(fill)
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    let title = truncate_chars(&item.title, 48);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(title).size(14.0).strong().color(
                                                    if selected { ACCENT_DARK } else { Color32::from_rgb(30, 34, 42) },
                                                ),
                                            )
                                            .frame(false)
                                            .wrap(),
                                        )
                                        .clicked()
                                    {
                                        open_path = Some(item.path.clone());
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        let fcolor = match item.freshness {
                                            note_core::model::FreshnessStatus::Fresh => OK_COLOR,
                                            note_core::model::FreshnessStatus::ReviewDue => WARN_COLOR,
                                            note_core::model::FreshnessStatus::Unverified => MUTED,
                                            note_core::model::FreshnessStatus::Expired => ERR_COLOR,
                                            note_core::model::FreshnessStatus::Inactive => MUTED,
                                        };
                                        badge(
                                            ui,
                                            &freshness_detail(item.freshness, item.inactive_reason),
                                            fcolor,
                                        );
                                        let lcolor = if item.is_trusted() {
                                            OK_COLOR
                                        } else if item.trust.declared == note_core::model::TrustState::Trusted {
                                            ERR_COLOR
                                        } else {
                                            WARN_COLOR
                                        };
                                        badge(ui, &trust_state_label(&item.trust), lcolor);
                                        if item.verified_by == Some(note_core::model::Actor::Ai) {
                                            badge(ui, "AI 已核实", MUTED);
                                        } else if item.verified_by == Some(note_core::model::Actor::Human) {
                                            badge(ui, "人工已核实", OK_COLOR);
                                        }
                                        if item.lease.is_some() {
                                            badge(ui, "AI 正在编辑", ACCENT);
                                        }
                                        if let Some(kind) = item.kind {
                                            badge(ui, kind_short(kind), MUTED);
                                        }
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.path).size(11.0).color(MUTED),
                                        )
                                        .wrap(),
                                    );
                                    if !item.tags.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "标签：{}",
                                                    item.tags.join(", ")
                                                ))
                                                .size(11.0)
                                                .color(MUTED),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    if let Some(updated) = item.updated_at {
                                        muted(
                                            ui,
                                            &format!(
                                                "更新于 {}",
                                                updated.format("%Y-%m-%d %H:%M UTC")
                                            ),
                                        );
                                    }
                                    if !self.query.text.trim().is_empty() && !item.snippet.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(truncate_chars(&item.snippet, 120))
                                                    .size(11.5)
                                                    .color(Color32::from_rgb(70, 76, 88)),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    if item.unmanaged {
                                        badge(ui, "未纳管（解析异常）", WARN_COLOR);
                                    }
                                });
                            ui.add_space(2.0);
                        }
                    });
                if let Some(path) = open_path {
                    self.open_note_by_path(&path, None);
                }
            });
    }

    fn reset_list_filters(&mut self) {
        self.query.tags.clear();
        self.query.kind = None;
        self.query.status = StatusFilter::Any;
        self.query.freshness = FreshnessFilter::Any;
        self.query.trust = TrustFilter::TrustedOnly;
        self.query.review_mode = false;
        self.tag_filter_text.clear();
        self.refresh_list();
    }

    pub(crate) fn render_dialogs(&mut self, ctx: &egui::Context) {
        if self.new_note_open {
            let mut open = true;
            let mut create_clicked = false;
            let mut cancel_clicked = false;
            egui::Window::new("新建笔记")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width(560.0)
                .show(ctx, |ui| {
                    ui.label(RichText::new("标题（必填）").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_note_form.title)
                            .desired_width(f32::INFINITY)
                            .hint_text("笔记标题"),
                    );
                    ui.label(RichText::new("路径（可选，vault 内 .md 相对路径）").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_note_form.path)
                            .desired_width(f32::INFINITY)
                            .hint_text("留空由服务端分配到 notes/<slug>.md；例：notes/my-note.md"),
                    );
                    ui.label(RichText::new("正文（Markdown，不含 frontmatter）").strong());
                    ui.add(
                        egui::TextEdit::multiline(&mut self.new_note_form.body)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY)
                            .code_editor()
                            .hint_text("正文 Markdown"),
                    );
                    ui.horizontal(|ui| {
                        ui.label("kind：");
                        let mut kind = self.new_note_form.kind;
                        egui::ComboBox::from_id_salt("new_note_kind")
                            .selected_text(kind_label(kind))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut kind,
                                    note_core::model::NoteKind::Knowledge,
                                    kind_label(note_core::model::NoteKind::Knowledge),
                                );
                                ui.selectable_value(
                                    &mut kind,
                                    note_core::model::NoteKind::Project,
                                    kind_label(note_core::model::NoteKind::Project),
                                );
                                ui.selectable_value(
                                    &mut kind,
                                    note_core::model::NoteKind::Log,
                                    kind_label(note_core::model::NoteKind::Log),
                                );
                            });
                        self.new_note_form.kind = kind;
                        ui.label("标签（逗号分隔）：");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_note_form.tags)
                                .desired_width(220.0)
                                .hint_text("tag-a, tag-b"),
                        );
                    });
                    ui.add_space(4.0);
                    muted(
                        ui,
                        "新笔记默认未核实（unverified）、未信任（untrusted）；ID、创建/更新时间、路径由服务端生成；相同提交键的重试是幂等的。",
                    );
                    if let Some(err) = &self.new_note_error {
                        banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("创建笔记").clicked() {
                            create_clicked = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
            if !open || cancel_clicked {
                self.new_note_open = false;
            }
            if create_clicked {
                self.create_note_from_form();
            }
        }

        // In-app confirmation for exit / reload when there are unsaved edits or
        // an unresolved conflict. Save failures keep the dialog open with the
        // error; a conflicting save never exits or reloads.
        if let Some(kind) = self.pending_confirm {
            let mut choice: Option<ConfirmChoice> = None;
            let (title, warning, save_label, discard_label) = match kind {
                PendingConfirm::Exit => (
                    "确认退出应用",
                    "当前笔记有未保存的正文/元数据修改或未解决的冲突。请选择：保存并退出 / 放弃修改并退出 / 取消。保存失败（含冲突）时不会退出，本地内容保留。",
                    "保存并退出",
                    "放弃修改并退出",
                ),
                PendingConfirm::Reload => (
                    "确认重新加载",
                    "重新加载会丢弃本地未保存的正文/元数据草稿（或未解决的冲突）。请选择：保存并重新加载 / 放弃修改并重新加载 / 取消。保存失败时不会重新加载，本地内容保留。",
                    "保存并重新加载",
                    "放弃修改并重新加载",
                ),
            };
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Foreground)
                .default_width(480.0)
                .show(ctx, |ui| {
                    ui.add(egui::Label::new(RichText::new(warning).size(12.5)).wrap());
                    if let Some(err) = &self.pending_confirm_error {
                        ui.add_space(4.0);
                        banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(save_label)
                            .on_hover_text("先通过 core 保存正文与改动元数据（带 base revision）；保存失败则不退出/不重新加载")
                            .clicked()
                        {
                            choice = Some(ConfirmChoice::Save);
                        }
                        if ui
                            .button(discard_label)
                            .on_hover_text("明确丢弃本地未保存内容后退出/重新加载")
                            .clicked()
                        {
                            choice = Some(ConfirmChoice::Discard);
                        }
                        if ui.button("取消").clicked() {
                            choice = Some(ConfirmChoice::Cancel);
                        }
                    });
                });
            if let Some(choice) = choice {
                self.apply_confirm_choice(ctx, choice);
            }
        }
    }
}

pub(crate) fn kind_short(kind: note_core::model::NoteKind) -> &'static str {
    match kind {
        note_core::model::NoteKind::Knowledge => "knowledge",
        note_core::model::NoteKind::Project => "project",
        note_core::model::NoteKind::Log => "log",
    }
}
