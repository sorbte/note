//! Settings overlay: local stdio MCP, remote HTTP MCP, background/tray/patrol/
//! notification preferences, UI defaults and diagnostics.
//!
//! The overlay is a backdrop-free 840×620 card. It keeps every real setting
//! editable: drafts are only persisted by the explicit save actions, stdio is
//! still applied through `apply_stdio`, and diagnostics/index data come from
//! the runtime and the background doctor snapshot — never from mock values.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Label, Layout,
    Margin, Response, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use note_core::config::McpWriteMode;

use crate::app::NoteApp;
use crate::runtime_glue::{
    BackgroundForm, HttpForm, STDIO_MODES, ScheduleMode, http_status_text, patrol_enabled_text,
    patrol_run_summary, stdio_client_snippet, stdio_mode_label, stdio_mode_value,
    try_update_settings,
};
use crate::ui_icons::Icon;
use crate::ui_theme::{
    self, ACCENT, CARD, DIVIDER, FAINT, HINT_BG, MUTED, SELECTED, SOFT_ERR_BG, SOFT_WARN_BG, TEXT,
    TEXT_SOFT,
};

const MODAL_SIZE: egui::Vec2 = egui::Vec2::new(840.0, 620.0);
const HEADER_HEIGHT: f32 = 54.0; // 16 top + 30 content + 8 bottom
const BODY_PAD_LEFT: f32 = 16.0;
const BODY_PAD_RIGHT: f32 = 20.0;
const BODY_PAD_TOP: f32 = 8.0;
const BODY_PAD_BOTTOM: f32 = 20.0;
const NAV_WIDTH: f32 = 196.0;
const NAV_GAP: f32 = 24.0;
const TAB_STATE_ID: &str = "note_settings_active_tab";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum SettingsTab {
    Access,
    Patrol,
    Data,
}

const NAV_ITEMS: [(SettingsTab, &str, Icon); 3] = [
    (SettingsTab::Access, "AI 与 MCP", Icon::Share),
    (SettingsTab::Patrol, "巡检与通知", Icon::Clock),
    (SettingsTab::Data, "数据与索引", Icon::Database),
];

#[derive(Default)]
struct SettingsActions {
    save_http: bool,
    save_bg: bool,
    pause_clicked: bool,
    patrol_clicked: bool,
    rebuild_clicked: bool,
    save_ui_choice: Option<String>,
    clear_log: bool,
    close: bool,
    stdio_action: Option<(bool, McpWriteMode)>,
}

#[derive(Clone, Copy)]
enum NoticeTone {
    Error,
    Warning,
    Success,
    Info,
}

impl NoteApp {
    pub(crate) fn render_settings_view(&mut self, ui: &mut egui::Ui) {
        let mut actions = SettingsActions::default();
        let tab_id = egui::Id::unique(TAB_STATE_ID);
        let initial_tab = ui
            .ctx()
            .data_mut(|data| *data.get_temp_mut_or_insert_with(tab_id, || SettingsTab::Access));
        let mut tab = initial_tab;

        let modal = ui_theme::modal(
            ui.ctx(),
            egui::Id::unique("settings_modal"),
            MODAL_SIZE,
            |ui| render_modal(self, ui, &mut tab, &mut actions),
        );

        // Store the category choice in egui's temporary state (no NoteApp field).
        if tab != initial_tab {
            ui.ctx().data_mut(|data| data.insert_temp(tab_id, tab));
        }

        // Apply actions after the modal area finishes, keeping borrows simple.
        if let Some((enabled, mode)) = actions.stdio_action {
            self.apply_stdio(enabled, mode);
            ui.ctx().request_repaint();
        }
        if actions.save_http {
            self.apply_http_settings();
            ui.ctx().request_repaint();
        }
        if actions.save_bg {
            self.apply_background_settings();
            ui.ctx().request_repaint();
        }
        if actions.pause_clicked {
            self.toggle_notifications_paused();
            ui.ctx().request_repaint();
        }
        if actions.patrol_clicked {
            self.request_patrol_now();
            ui.ctx().request_repaint();
        }
        if actions.rebuild_clicked {
            // note.reindex() + refresh run in the background worker.
            self.request_reindex_refresh();
            self.set_status("已请求在后台重建索引（仅派生缓存）；完成后自动刷新");
            ui.ctx().request_repaint();
        }
        if let Some(choice) = actions.save_ui_choice {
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
        if actions.clear_log {
            self.error_log.clear();
            ui.ctx().request_repaint();
        }
        if actions.close || modal.close_requested {
            self.close_overlay();
            ui.ctx().request_repaint();
        }
    }
}

fn render_modal(
    app: &mut NoteApp,
    ui: &mut egui::Ui,
    tab: &mut SettingsTab,
    actions: &mut SettingsActions,
) {
    let outer = ui.max_rect();
    render_header(app, ui, outer, actions);
    render_nav(ui, outer, tab);

    let body_top = outer.top() + HEADER_HEIGHT + BODY_PAD_TOP;
    let pane_left = outer.left() + BODY_PAD_LEFT + NAV_WIDTH + NAV_GAP;
    let pane_right = outer.right() - BODY_PAD_RIGHT;
    let pane_bottom = outer.bottom() - BODY_PAD_BOTTOM;
    let pane_rect = egui::Rect::from_min_max(
        pos2(pane_left, body_top),
        pos2(
            pane_right.max(pane_left + 220.0),
            pane_bottom.max(body_top + 120.0),
        ),
    );

    match *tab {
        SettingsTab::Access => {
            panel_shell(
                app,
                ui,
                pane_rect,
                "AI 与 MCP",
                Some(access_badge(app)),
                *tab,
                |app, ui| render_access_content(app, ui, actions),
            );
        }
        SettingsTab::Patrol => {
            panel_shell(
                app,
                ui,
                pane_rect,
                "巡检与通知",
                Some(patrol_badge(app)),
                *tab,
                |app, ui| render_patrol_content(app, ui, actions),
            );
        }
        SettingsTab::Data => {
            panel_shell(
                app,
                ui,
                pane_rect,
                "数据与索引",
                Some(data_badge(app)),
                *tab,
                |app, ui| render_data_content(app, ui, actions),
            );
        }
    }
}

fn render_header(
    app: &mut NoteApp,
    ui: &mut egui::Ui,
    outer: egui::Rect,
    actions: &mut SettingsActions,
) {
    let content = egui::Rect::from_min_size(
        pos2(outer.left(), outer.top() + 16.0),
        vec2(outer.width(), 30.0),
    );

    let title_rect = egui::Rect::from_min_max(
        pos2(content.left() + 24.0, content.top()),
        pos2(
            (content.right() - 190.0).max(content.left() + 120.0),
            content.bottom(),
        ),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(title_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_clip_rect(title_rect);
            ui.add(Label::new(
                RichText::new("设置")
                    .size(14.0)
                    .family(ui_theme::family_medium())
                    .color(TEXT),
            ));
        },
    );

    let actions_width = 200.0;
    let actions_rect = egui::Rect::from_min_max(
        pos2(
            (content.right() - 16.0 - actions_width).max(content.left() + 140.0),
            content.top(),
        ),
        pos2(content.right() - 16.0, content.bottom()),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(actions_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.set_clip_rect(actions_rect);
            ui.spacing_mut().item_spacing.x = 8.0;
            if ui_theme::icon_button_sized(ui, Icon::X, 30.0, 16.0, "关闭设置 (Esc)").clicked()
            {
                actions.close = true;
            }
            if header_button(ui, "打开配置文件")
                .on_hover_text(
                    "复制本机配置目录路径（desktop-settings.toml 所在目录；不写入 vault）",
                )
                .clicked()
            {
                let config_dir = app.runtime.paths().config_dir.display().to_string();
                ui.ctx().copy_text(config_dir);
                app.set_status("已复制本机配置目录路径");
            }
        },
    );
}

fn render_nav(ui: &mut egui::Ui, outer: egui::Rect, tab: &mut SettingsTab) {
    let top = outer.top() + HEADER_HEIGHT + BODY_PAD_TOP;
    let bottom = outer.bottom() - BODY_PAD_BOTTOM;
    let nav_rect = egui::Rect::from_min_max(
        pos2(outer.left() + BODY_PAD_LEFT, top),
        pos2(
            outer.left() + BODY_PAD_LEFT + NAV_WIDTH,
            bottom.max(top + 40.0),
        ),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(nav_rect)
            .layout(Layout::top_down(Align::LEFT)),
        |ui| {
            ui.set_clip_rect(nav_rect);
            ui.set_width(NAV_WIDTH);
            ui.spacing_mut().item_spacing.y = 4.0;
            for (item_tab, label, icon) in NAV_ITEMS {
                let active = *tab == item_tab;
                if nav_item(ui, label, icon, active).clicked() {
                    *tab = item_tab;
                }
            }
        },
    );
}

fn nav_item(ui: &mut Ui, label: &str, icon: Icon, active: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let hovered = ui_theme::hand_cursor(ui, &response);
    let pressed = response.is_pointer_button_down_on();
    if active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(10),
            if pressed {
                Color32::from_rgb(68, 68, 68)
            } else {
                SELECTED
            },
        );
    } else if hovered || pressed {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(10),
            if pressed {
                Color32::from_rgb(56, 56, 56)
            } else {
                CARD
            },
        );
    }
    let fg = if active {
        TEXT
    } else if hovered || pressed {
        TEXT_SOFT
    } else {
        MUTED
    };
    let icon_rect = egui::Rect::from_center_size(
        pos2(rect.left() + 12.0 + 8.0, rect.center().y),
        vec2(16.0, 16.0),
    );
    crate::ui_icons::paint_centered(ui.painter(), icon_rect, icon, fg, 16.0, 1.6);
    ui.painter().text(
        pos2(rect.left() + 12.0 + 16.0 + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(13.0, ui_theme::family_regular()),
        fg,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(10),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
            StrokeKind::Inside,
        );
    }
    if pressed {
        ui_theme::press_feedback(ui, rect, 10, &response);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn access_badge(app: &NoteApp) -> (String, &'static str) {
    let http = &app.runtime.settings().http;
    let mut parts: Vec<String> = Vec::new();
    if app.stdio_enabled {
        let mode = stdio_mode_value(app.stdio_mode);
        parts.push(format!("stdio {mode}"));
    }
    if http.enabled {
        let mode = if http.write_enabled {
            "可写"
        } else {
            "只读"
        };
        if app.http_status.running {
            parts.push(format!("HTTP {mode}"));
        } else if app
            .http_status
            .error
            .as_deref()
            .is_some_and(|err| !err.trim().is_empty())
        {
            parts.push("HTTP 异常".to_string());
        } else {
            parts.push("HTTP 未运行".to_string());
        }
    }
    let text = if parts.is_empty() {
        "已关闭".to_string()
    } else {
        parts.join(" · ")
    };
    (text, "按当前已保存并生效的设置显示；草稿修改保存后才生效。")
}

fn patrol_badge(app: &NoteApp) -> (String, &'static str) {
    let background = &app.runtime.settings().background;
    let (text, tip) = if app.patrol_in_flight() {
        (
            "巡检进行中…".to_string(),
            "已提交立即巡检，后台调度线程正在执行；不阻塞界面。",
        )
    } else if background.patrol.notifications_paused {
        (
            "通知已暂停".to_string(),
            "按当前已保存并生效的设置显示；应用内通知记录仍按设置保留。",
        )
    } else if background.patrol.enabled {
        (
            "巡检已启用".to_string(),
            "按当前已保存并生效的设置显示；草稿保存后才会更新。",
        )
    } else {
        (
            "巡检未启用".to_string(),
            "按当前已保存并生效的设置显示；仍可手动立即运行巡检。",
        )
    };
    (text, tip)
}

fn data_badge(app: &NoteApp) -> (String, &'static str) {
    if app.is_refreshing() {
        return (
            "刷新中…".to_string(),
            "后台工作线程正在刷新索引、体检与链接图；完成后本页自动更新。",
        );
    }
    match &app.review.report {
        Some(report) => {
            let index_unavailable = !report.cache.available
                || report
                    .issues
                    .iter()
                    .any(|issue| issue.kind == "index_unavailable");
            if index_unavailable {
                (
                    "索引不可用".to_string(),
                    "索引缓存不可用或体检报告包含 index_unavailable；请查看下方错误并重建索引。",
                )
            } else if report.summary.issues == 0 {
                ("索引健康".to_string(), "缓存可用；最近一次体检未发现异常。")
            } else {
                (
                    format!("索引可用 · {} 项异常", report.summary.issues),
                    "缓存可用；最近一次体检存在待处理问题（含评审、链接、未纳管等），详见下方。",
                )
            }
        }
        None if app.review.error.is_some() => (
            "体检不可用".to_string(),
            "最近一次后台体检失败；请查看诊断日志并在下方重建索引。",
        ),
        None => (
            "尚未加载".to_string(),
            "尚未取得索引与体检状态；可点击重建索引在后台刷新。",
        ),
    }
}

fn panel_shell<R>(
    app: &mut NoteApp,
    ui: &mut egui::Ui,
    pane_rect: egui::Rect,
    title: &str,
    badge: Option<(String, &'static str)>,
    tab: SettingsTab,
    add_contents: impl FnOnce(&mut NoteApp, &mut egui::Ui) -> R,
) -> R {
    let width = pane_rect.width();
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(pane_rect)
            .layout(Layout::top_down(Align::LEFT)),
        |ui| {
            ui.set_clip_rect(pane_rect);
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add(Label::new(ui_theme::medium_text(title, 17.0, TEXT)));
                if let Some((text, tip)) = badge {
                    let badge_width = text_width(ui, &text, 11.0) + 18.0;
                    let remaining = ui.available_width();
                    if remaining > badge_width {
                        ui.add_space(remaining - badge_width);
                    }
                    meta_chip(ui, &text).on_hover_text(tip);
                }
            });
            ui.add_space(10.0);

            // Settings-wide save results stay pinned below the title so they are
            // visible even after the right-hand content has been scrolled.
            if let Some(err) = app.settings_error.clone() {
                notice(ui, &err, NoticeTone::Warning);
                ui.add_space(8.0);
            }
            if let Some(ok) = app.settings_ok.clone() {
                notice(ui, &ok, NoticeTone::Success);
                ui.add_space(8.0);
            }
            ui.add_space(2.0);

            let rest = ui.available_rect_before_wrap();
            let scroll_height = rest.height().max(60.0);
            ui.allocate_ui_with_layout(
                vec2(width, scroll_height),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(width);
                    ui_theme::vscroll(("settings_content_scroll", tab))
                        .max_height(scroll_height)
                        .min_scrolled_height(scroll_height)
                        .show(ui, |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                            let result = add_contents(app, ui);
                            ui.add_space(10.0);
                            result
                        })
                        .inner
                },
            )
            .inner
        },
    )
    .inner
}

// ---------------------------------------------------------------------------
// AI 与 MCP
// ---------------------------------------------------------------------------

fn render_access_content(app: &mut NoteApp, ui: &mut egui::Ui, actions: &mut SettingsActions) {
    let effective_http = app.runtime.settings().http.clone();
    let status = app.http_status.clone();
    let status_text = http_status_text(&status);
    let mut saved_http = HttpForm::from_settings(&effective_http);
    saved_http.show_token = app.http_form.show_token;
    let http_dirty = app.http_form != saved_http;

    ui.add_space(2.0);
    section_label(ui, "访问方式");

    card_frame(ui, |ui| {
        // ---- Local stdio -------------------------------------------------
        let mut next_stdio = app.stdio_enabled;
        if switch_row(
            ui,
            "本地 stdio",
            Some("由 AI 客户端按会话拉起 note mcp，不常驻后台。"),
            &mut next_stdio,
        ) {
            // Do not mutate self.stdio_enabled before apply: on failure the
            // existing apply method restores the old value from its snapshot.
            actions.stdio_action = Some((next_stdio, app.stdio_mode));
        }

        // Default state mirrors the design: only the stdio switch is visible.
        // The write-mode selector belongs to the expanded (enabled) state.
        if app.stdio_enabled {
            let mode = app.stdio_mode;
            let mode_title = format!("stdio 写权限模式（{}）", stdio_mode_value(mode));
            let mode_desc = "切换即写入并生效；保存在 vault 的 .note/config.toml。";
            let picked = setting_row(
                ui,
                &mode_title,
                Some(mode_desc),
                stdio_mode_chips_width(ui),
                |ui| {
                    let mut picked = None;
                    // The right-hand control area uses a right-to-left layout.
                    for candidate in STDIO_MODES.iter().rev().copied() {
                        if choice_button(
                            ui,
                            stdio_mode_value(candidate),
                            mode == candidate,
                            false,
                            30.0,
                        )
                        .on_hover_text(stdio_mode_label(candidate))
                        .clicked()
                        {
                            picked = Some(candidate);
                        }
                    }
                    picked
                },
            );
            if let Some(candidate) = picked {
                // Keep the persisted mode as the rollback baseline until
                // apply_stdio succeeds; do not pre-mutate self.stdio_mode.
                actions.stdio_action = Some((app.stdio_enabled, candidate));
            }
        }

        if let Some(err) = app.stdio_error.clone() {
            notice(ui, &err, NoticeTone::Error);
        } else if let Some(ok) = app.stdio_ok.clone() {
            notice(ui, &ok, NoticeTone::Success);
        }

        // ---- Remote HTTP MCP --------------------------------------------
        let http_base_desc = "让多个本机 AI 客户端共用一个只绑定回环地址的入口。";
        let http_show_runtime = app.http_form.enabled
            || http_dirty
            || status.running
            || status
                .error
                .as_deref()
                .is_some_and(|err| !err.trim().is_empty());
        let http_desc = if http_dirty {
            format!("{http_base_desc} 有未保存修改，保存后生效；实时状态：{status_text}")
        } else if http_show_runtime {
            format!("{http_base_desc} 实时状态：{status_text}")
        } else {
            http_base_desc.to_string()
        };
        // The save action only appears once there is something to save: HTTP
        // expanded in the draft, or draft edits that differ from effective state
        // (including turning an effective service off). The pristine default
        // shows just the switch, like the design.
        let show_http_save = app.http_form.enabled || http_dirty;
        let http_row_right = if show_http_save {
            38.0 + 8.0 + 124.0
        } else {
            38.0
        };
        let save_http_clicked = setting_row(
            ui,
            "本机 HTTP 服务",
            Some(&http_desc),
            http_row_right,
            |ui| {
                // Right-to-left control area: the switch stays at the far right
                // (matching the design), with the explicit save action beside it.
                let mut enabled = app.http_form.enabled;
                if ui_theme::switch(ui, &mut enabled, true).changed() {
                    app.http_form.enabled = enabled;
                }
                if show_http_save {
                    ui_theme::text_button(ui, "保存 HTTP 设置", true, true)
                        .on_hover_text("校验→持久化→应用（必要时重启 HTTP 服务）；失败时保留旧设置并显示错误。修改在点击保存后生效。")
                        .clicked()
                } else {
                    false
                }
            },
        );
        if save_http_clicked {
            actions.save_http = true;
        }

        if app.http_form.enabled {
            // Listening address and port.
            row_frame(ui, |ui| {
                row_copy(
                    ui,
                    "监听地址与端口",
                    Some(
                        "默认仅绑定 loopback（127.0.0.1）；非 loopback 须启用 TLS 或显式确认受信 TLS 反向代理。端口须为 1–65535。",
                    ),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(Label::new(
                        RichText::new("监听地址").size(11.5).color(MUTED),
                    ));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.http_form.bind_addr)
                            .desired_width(190.0)
                            .hint_text("127.0.0.1"),
                    );
                    ui.add(Label::new(RichText::new(":").size(12.0).color(MUTED)));
                    ui.add(Label::new(RichText::new("端口").size(11.5).color(MUTED)));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.http_form.port)
                            .desired_width(72.0)
                            .hint_text("8790"),
                    );
                });
            });

            // Bearer token: show/hide, generate, copy, rotate.
            row_frame(ui, |ui| {
                row_copy(
                    ui,
                    "Bearer 访问令牌",
                    Some(
                        "访问令牌只保存在本机配置目录，不写入 vault；启用 HTTP 时必须提供非空令牌。",
                    ),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let label_w = text_width(ui, "显示令牌", 11.5);
                    let toggle_w = 38.0 + 8.0 + label_w;
                    let input_w = (ui.available_width() - toggle_w - 8.0).max(140.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.http_form.bearer_token)
                            .password(!app.http_form.show_token)
                            .desired_width(input_w)
                            .hint_text("点击“生成令牌”，或粘贴自定义令牌"),
                    );
                    let mut show = app.http_form.show_token;
                    if ui_theme::switch(ui, &mut show, true).changed() {
                        app.http_form.show_token = show;
                    }
                    ui.add(Label::new(RichText::new("显示令牌").size(11.5).color(
                        if app.http_form.show_token {
                            TEXT_SOFT
                        } else {
                            MUTED
                        },
                    )));
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if ui_theme::text_button(ui, "生成令牌", false, true)
                        .on_hover_text("生成随机 Bearer 令牌并复制到剪贴板；保存 HTTP 设置后生效")
                        .clicked()
                    {
                        app.http_form.generate_token();
                        app.http_form.show_token = true;
                        ui.ctx().copy_text(app.http_form.bearer_token.clone());
                        app.set_status("已生成新令牌并复制到剪贴板；点击“保存 HTTP 设置”后生效");
                    }
                    if ui_theme::text_button(ui, "轮换令牌", false, true)
                        .on_hover_text(
                            "生成新令牌并复制；保存后 HTTP 服务重启并使用新令牌，旧令牌立即失效",
                        )
                        .clicked()
                    {
                        let token = app.http_form.rotate_token();
                        app.http_form.show_token = true;
                        ui.ctx().copy_text(token);
                        app.set_status(
                            "已轮换生成新令牌并复制到剪贴板；保存 HTTP 设置后旧令牌失效",
                        );
                    }
                    if ui_theme::text_button(ui, "复制令牌", false, true).clicked() {
                        if app.http_form.bearer_token.trim().is_empty() {
                            app.set_status("当前没有令牌可复制");
                        } else {
                            ui.ctx().copy_text(app.http_form.bearer_token.clone());
                            app.set_status("已复制 HTTP 令牌到剪贴板（不会写入日志）");
                        }
                    }
                });
            });

            // Write permission (HTTP only; hidden while HTTP is off).
            let _ = switch_row(
                ui,
                "允许 HTTP 写入工具",
                Some("默认只读；关闭时写工具返回 READ_ONLY。"),
                &mut app.http_form.write_enabled,
            );

            // TLS certificate / key paths.
            let _ = setting_row(
                ui,
                "TLS 证书 PEM 路径（可选）",
                Some("留空 = 不启用 TLS；证书与私钥须成对配置且可读。"),
                272.0,
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.http_form.tls_cert_path)
                            .desired_width(256.0)
                            .hint_text("留空=不启用 TLS"),
                    )
                },
            );
            let _ = setting_row(
                ui,
                "TLS 私钥 PEM 路径（可选）",
                Some("留空 = 不启用 TLS；TLS 文件或配置校验失败会被 runtime 拒绝并保留旧设置。"),
                272.0,
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.http_form.tls_key_path)
                            .desired_width(256.0)
                            .hint_text("留空=不启用 TLS"),
                    )
                },
            );

            // Explicit confirmation for non-loopback without TLS (trusted proxy).
            let _ = switch_row(
                ui,
                "受信 TLS 代理确认",
                Some("我确认该服务位于可信 TLS 反向代理之后，允许非 loopback 且不启用 TLS。"),
                &mut app.http_form.allow_remote_without_tls,
            );
        }

        // ---- stdio client configuration ---------------------------------
        let snippet = stdio_client_snippet(&app.vault_root);
        let copy_tip = format!("复制 stdio 客户端配置片段（JSON）到剪贴板：\n{snippet}");
        let copy_snippet = setting_row(
            ui,
            "stdio 客户端配置",
            Some("复制后粘贴到支持 MCP 的本地 AI 客户端配置中。"),
            84.0,
            |ui| {
                ui_theme::text_button(ui, "复制配置", false, true)
                    .on_hover_text(&copy_tip)
                    .clicked()
            },
        );
        if copy_snippet {
            ui.ctx().copy_text(snippet.clone());
            app.set_status("已复制 stdio 客户端配置片段到剪贴板");
        }
    });

    // Only one quiet status line is shown below the card. The long effective /
    // storage notes and the secondary vault-path copy action live in a
    // collapsed "诊断与生效详情" disclosure, so the default screen keeps the
    // design's whitespace.
    let (access_text, _) = access_badge(app);
    let default_closed = access_text == "已关闭";
    let status_line = if default_closed {
        "当前只读 · 本地 stdio 与本机 HTTP 均未开启".to_string()
    } else {
        format!("当前生效：{access_text}")
    };
    let details_id = egui::Id::unique("note_settings_access_details_open");
    let mut details_open = ui
        .ctx()
        .data_mut(|data| data.get_temp::<bool>(details_id).unwrap_or(false));
    let details_label = if details_open {
        "收起诊断与生效详情"
    } else {
        "诊断与生效详情"
    };
    ui.add_space(12.0);
    if quiet_status_line(ui, &status_line, !default_closed, details_label) {
        details_open = !details_open;
        ui.ctx()
            .data_mut(|data| data.insert_temp(details_id, details_open));
    }
    if details_open {
        ui.add_space(10.0);
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 6))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let token_state = if effective_http
                    .bearer_token
                    .as_deref()
                    .is_some_and(|token| !token.trim().is_empty())
                {
                    "已设置"
                } else {
                    "未设置"
                };
                footnote(
                    ui,
                    &format!(
                        "当前生效：HTTP {} · 监听 {}:{} · {} · 令牌{}；stdio {}（{}）。",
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
                        token_state,
                        if app.stdio_enabled {
                            "已开启"
                        } else {
                            "已关闭（默认）"
                        },
                        stdio_mode_label(app.stdio_mode),
                    ),
                );
                ui.add_space(6.0);
                footnote(
                    ui,
                    "本机桌面设置（HTTP MCP、令牌、开机自启、巡检、通知、UI 偏好）保存在本机用户配置目录，不写入 vault；stdio 开关与写权限模式写入 vault 的 .note/config.toml。两个 MCP 入口默认都关闭，需要手动开启；草稿修改在点击对应保存按钮后才生效。",
                );
                ui.add_space(10.0);
                if ui_theme::text_button(ui, "复制 vault 绝对路径", false, true)
                    .on_hover_text("复制当前 vault 的绝对路径")
                    .clicked()
                {
                    ui.ctx()
                        .copy_text(app.vault_root.to_string_lossy().into_owned());
                    app.set_status("已复制 vault 绝对路径");
                }
            });
    }
}

fn stdio_mode_chips_width(ui: &Ui) -> f32 {
    let mut width = 0.0;
    for (idx, mode) in STDIO_MODES.iter().enumerate() {
        if idx > 0 {
            width += 8.0;
        }
        width += choice_button_width(ui, stdio_mode_value(*mode), false);
    }
    width
}

// ---------------------------------------------------------------------------
// 巡检与通知
// ---------------------------------------------------------------------------

fn render_patrol_content(app: &mut NoteApp, ui: &mut egui::Ui, actions: &mut SettingsActions) {
    let effective = app.runtime.settings().background.clone();
    let patrol_in_flight = app.patrol_in_flight();
    let recent = app.runtime.recent_patrol().cloned();

    ui.add_space(2.0);
    section_label(ui, "后台巡检");
    card_frame(ui, |ui| {
        let mut enabled = app.background_form.patrol_enabled;
        if switch_row(
            ui,
            "后台定时巡检",
            Some(
                "只读检查，不修改 Markdown、不调用 AI，也不会自动修复；应用退出后停止调度。关闭后仍可手动立即运行。",
            ),
            &mut enabled,
        ) {
            app.background_form.patrol_enabled = enabled;
        }

        // Schedule mode + time inputs.
        row_frame(ui, |ui| {
            let mut mode = app.background_form.schedule_mode;
            let desc = match mode {
                ScheduleMode::Daily => format!(
                    "当前草稿：每天 {:02}:{:02}（本机时区墙钟）。错过时下次启动/唤醒最多补跑一次，不连续补发。",
                    app.background_form.daily_hour, app.background_form.daily_minute
                ),
                ScheduleMode::Interval => format!(
                    "当前草稿：每 {} 分钟（从启用时刻起算一个周期）。错过的间隔最多补跑一次。",
                    app.background_form.interval_minutes
                ),
            };
            row_copy(ui, "运行时间", Some(&desc));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.spacing_mut().item_spacing.y = 8.0;
                if choice_button(ui, "每天固定时间", mode == ScheduleMode::Daily, false, 30.0)
                    .on_hover_text(ScheduleMode::Daily.label())
                    .clicked()
                {
                    mode = ScheduleMode::Daily;
                    app.background_form.schedule_mode = ScheduleMode::Daily;
                }
                if choice_button(ui, "固定间隔", mode == ScheduleMode::Interval, false, 30.0)
                    .on_hover_text(ScheduleMode::Interval.label())
                    .clicked()
                {
                    mode = ScheduleMode::Interval;
                    app.background_form.schedule_mode = ScheduleMode::Interval;
                }
                match mode {
                    ScheduleMode::Daily => {
                        ui.add(Label::new(
                            RichText::new("每天").size(12.0).color(TEXT_SOFT),
                        ));
                        ui.add(
                            egui::DragValue::new(&mut app.background_form.daily_hour)
                                .range(0..=23)
                                .suffix(" 时"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut app.background_form.daily_minute)
                                .range(0..=59)
                                .suffix(" 分"),
                        );
                    }
                    ScheduleMode::Interval => {
                        ui.add(Label::new(RichText::new("每").size(12.0).color(TEXT_SOFT)));
                        ui.add(
                            egui::DragValue::new(&mut app.background_form.interval_minutes)
                                .range(1..=10080)
                                .suffix(" 分钟"),
                        );
                    }
                }
            });
        });

        // Scope chips: the real BackgroundForm has three independent scopes.
        row_frame(ui, |ui| {
            row_copy(
                ui,
                "检查范围",
                Some("选择进入巡检结果与通知的检查项；只读，不会修改笔记或自动修复。"),
            );
            ui.add_space(8.0);
            let col_w = ((ui.available_width() - 8.0) * 0.5).max(120.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if choice_button_sized(
                    ui,
                    "待复核 / 已过期 / 信任失效",
                    app.background_form.scope_review_expired,
                    true,
                    36.0,
                    col_w,
                )
                .on_hover_text("待复核 / 已过期 / 信任失效")
                .clicked()
                {
                    app.background_form.scope_review_expired =
                        !app.background_form.scope_review_expired;
                }
                if choice_button_sized(
                    ui,
                    "断链 / 重复块 ID / 歧义链接 / 嵌入环",
                    app.background_form.scope_link_structure,
                    true,
                    36.0,
                    col_w,
                )
                .on_hover_text(
                    "链接结构检查：断链、重复块 ID、歧义 wikilink、缺失块/标题、嵌入环等",
                )
                .clicked()
                {
                    app.background_form.scope_link_structure =
                        !app.background_form.scope_link_structure;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if choice_button_sized(
                    ui,
                    "索引健康",
                    app.background_form.scope_index_health,
                    true,
                    36.0,
                    col_w,
                )
                .on_hover_text("索引健康：search cache 不可用等异常")
                .clicked()
                {
                    app.background_form.scope_index_health =
                        !app.background_form.scope_index_health;
                }
            });
        });

        // Immediate, read-only patrol. It deliberately stays available even when
        // scheduled patrol is disabled (the runtime scheduler honours it).
        if setting_row(
            ui,
            "立即运行一次",
            Some("只读检查全部范围；不受定时巡检开关影响，结果会写入通知中心。"),
            132.0,
            |ui| {
                ui_theme::text_button(ui, "立即运行巡检", false, true)
                    .on_hover_text("提交一次立即巡检请求到后台调度线程并立即返回（即使定时巡检未启用也会执行）；只读、不修改 Markdown、不阻塞界面，完成后自动更新最近运行/通知")
                    .clicked()
            },
        ) {
            actions.patrol_clicked = true;
        }
        if patrol_in_flight {
            notice(
                ui,
                "已提交立即巡检：后台调度线程正在执行（只读，不阻塞界面）；完成后自动更新“最近一次巡检”和通知。",
                NoticeTone::Info,
            );
        }
        if let Some(err) = app.patrol_error.clone() {
            notice(ui, &err, NoticeTone::Error);
        }
    });

    ui.add_space(18.0);
    section_label(ui, "最近一次巡检");
    card_frame(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        match &recent {
            Some(run) => {
                for (idx, line) in patrol_run_summary(run).iter().enumerate() {
                    let rich = if idx == 0 {
                        RichText::new(line)
                            .size(12.5)
                            .family(ui_theme::family_medium())
                            .color(TEXT_SOFT)
                    } else {
                        RichText::new(line).size(11.5).color(MUTED)
                    };
                    ui.push_id(("settings_patrol_line", idx), |ui| {
                        ui.add(Label::new(rich).wrap());
                    });
                }
            }
            None => {
                ui.add(
                    Label::new(
                        RichText::new("尚未运行过巡检；可点击“立即运行巡检”，或启用定时巡检后由后台调度执行。")
                            .size(11.5)
                            .color(MUTED),
                    )
                    .wrap(),
                );
            }
        }
    });

    ui.add_space(18.0);
    section_label(ui, "通知");
    card_frame(ui, |ui| {
        let mut system = app.background_form.system_notifications;
        if switch_row(
            ui,
            "系统通知",
            Some("巡检发现待处理项时提醒；默认只显示摘要与数量，不在锁屏显示笔记标题。"),
            &mut system,
        ) {
            app.background_form.system_notifications = system;
        }
        let mut in_app = app.background_form.in_app_notifications;
        if switch_row(
            ui,
            "应用内通知",
            Some("把巡检摘要与提醒写入应用内通知中心。"),
            &mut in_app,
        ) {
            app.background_form.in_app_notifications = in_app;
        }
        let mut titles = app.background_form.include_titles_in_notifications;
        if switch_row(
            ui,
            "通知中包含标题",
            Some("允许系统通知显示笔记标题（默认关闭，避免锁屏泄露笔记标题/正文）。"),
            &mut titles,
        ) {
            app.background_form.include_titles_in_notifications = titles;
        }

        let paused_now = app
            .runtime
            .settings()
            .background
            .patrol
            .notifications_paused;
        let pause_desc = if paused_now {
            "当前生效：通知已暂停（此按钮立即生效）。系统通知不会发送；应用内通知记录仍按设置保留。"
        } else {
            "当前生效：通知开启（此按钮立即生效）。暂停后不会发送系统通知；应用内通知记录仍按设置保留。"
        };
        if setting_row(ui, "通知暂停 / 继续", Some(pause_desc), 108.0, |ui| {
            ui_theme::text_button(
                ui,
                if paused_now {
                    "继续通知"
                } else {
                    "暂停通知"
                },
                false,
                true,
            )
            .on_hover_text("暂停/恢复系统通知；应用内记录仍按“应用内通知”设置保留")
            .clicked()
        }) {
            actions.pause_clicked = true;
        }
    });

    ui.add_space(18.0);
    section_label(ui, "后台驻留");
    card_frame(ui, |ui| {
        let mut tray = app.background_form.tray_resident;
        if switch_row(
            ui,
            "关闭窗口时驻留系统托盘",
            Some(
                "托盘可用时关闭窗口隐藏到托盘并保留未保存编辑；托盘“退出”或顶部“退出应用”会先确认未保存修改，再停止 HTTP、巡检并结束进程。",
            ),
            &mut tray,
        ) {
            app.background_form.tray_resident = tray;
        }
        let mut autostart = app.background_form.autostart;
        if switch_row(
            ui,
            "开机自启",
            Some("登录后隐藏启动到托盘并继续巡检；仅显式开启时注册当前可执行路径，关闭时移除。"),
            &mut autostart,
        ) {
            app.background_form.autostart = autostart;
        }

        let bg_dirty = app.background_form != BackgroundForm::from_settings(&effective);
        let save_desc = if bg_dirty {
            "有未保存修改：保存后才会校验、持久化并应用；失败时保留旧设置并显示错误。"
        } else {
            "校验 → 持久化 → 应用；失败时保留旧设置并显示错误。草稿与已生效值分开展示。"
        };
        if setting_row(
            ui,
            "保存后台与巡检设置",
            Some(save_desc),
            154.0,
            |ui| {
                ui_theme::text_button(ui, "保存后台与巡检设置", true, true)
                    .on_hover_text("校验→持久化→应用；失败时保留旧设置并显示错误")
                    .clicked()
            },
        ) {
            actions.save_bg = true;
        }
    });

    ui.add_space(10.0);
    footnote(
        ui,
        &format!(
            "当前生效：托盘驻留 {} · 开机自启 {} · 后台巡检 {} · 通知{}。未保存的草稿与生效值分开显示；保存失败时草稿保留且旧设置继续生效。",
            if effective.tray_resident {
                "开"
            } else {
                "关"
            },
            if effective.autostart { "开" } else { "关" },
            patrol_enabled_text(&effective),
            if effective.patrol.notifications_paused {
                "已暂停"
            } else {
                "开启"
            },
        ),
    );
    ui.add_space(6.0);
    if let Some(err) = app.tray_error.clone() {
        notice(
            ui,
            &format!(
                "系统托盘不可用：{err}。应用仍可正常使用；--hidden 启动且托盘不可用时会直接显示窗口。"
            ),
            NoticeTone::Warning,
        );
    } else if app.tray.is_some() {
        footnote(
            ui,
            "系统托盘：可用。菜单：打开窗口 / HTTP MCP 状态 / 后台巡检状态 / 暂停或继续通知 / 退出（显式退出停止 HTTP、巡检并结束进程）。",
        );
    }
}

// ---------------------------------------------------------------------------
// 数据与索引
// ---------------------------------------------------------------------------

fn render_data_content(app: &mut NoteApp, ui: &mut egui::Ui, actions: &mut SettingsActions) {
    let refreshing = app.is_refreshing();
    let report = app.review.report.clone();
    let review_error = app.review.error.clone();

    ui.add_space(2.0);
    section_label(ui, "本地索引");
    let generation = report
        .as_ref()
        .and_then(|report| report.cache.generation.as_deref())
        .unwrap_or("—")
        .to_string();
    let reconciled = report
        .as_ref()
        .map(|report| report.today.to_string())
        .unwrap_or_else(|| "—".to_string());
    let anomalies = report
        .as_ref()
        .map(|report| format!("{} 项", report.summary.issues))
        .unwrap_or_else(|| "—".to_string());

    card_frame(ui, |ui| {
        index_overview(ui, &generation, &reconciled, &anomalies);

        let rebuild_desc = if refreshing {
            "后台刷新中…：正在重新加载索引、体检与链接图；完成后本页数据自动更新。"
        } else {
            "只重建检索与链接缓存；笔记正文、标签与信任记录都不受影响。后台执行，不阻塞界面。"
        };
        if setting_row(ui, "重建索引", Some(rebuild_desc), 104.0, |ui| {
            ui_theme::text_button(ui, "重建索引", false, true)
                .on_hover_text(
                    "note.reindex()：只重建索引缓存，不修改任何 Markdown；后台执行并刷新体检状态",
                )
                .clicked()
        }) {
            actions.rebuild_clicked = true;
        }

        if let Some(report) = report.as_ref() {
            if !report.cache.available {
                let message = report
                    .cache
                    .error
                    .clone()
                    .unwrap_or_else(|| "当前索引缓存不可用。".to_string());
                notice(ui, &format!("索引缓存不可用：{message}"), NoticeTone::Error);
            }
        } else if let Some(err) = review_error.as_ref() {
            notice(
                ui,
                &format!("体检与索引状态不可用：{err}"),
                NoticeTone::Error,
            );
        } else if refreshing {
            notice(ui, "正在后台加载索引与体检状态…", NoticeTone::Info);
        } else {
            notice(
                ui,
                "尚未取得索引与体检状态；可点击「重建索引」在后台刷新。",
                NoticeTone::Info,
            );
        }
    });

    ui.add_space(10.0);
    if let Some(report) = report.as_ref() {
        let documents = report
            .cache
            .documents
            .map(|count| count.to_string())
            .unwrap_or_else(|| "—".to_string());
        let manifest = report
            .cache
            .manifest_entries
            .map(|count| count.to_string())
            .unwrap_or_else(|| "—".to_string());
        footnote(
            ui,
            &format!(
                "数据来自最近一次后台体检（{}）：缓存 generation {}，文档 {}，manifest {}，格式版本 {}；缓存目录：{}。",
                report.today,
                generation,
                documents,
                manifest,
                report.cache.format_version,
                report.cache.cache_dir,
            ),
        );
        ui.add_space(4.0);
        footnote(
            ui,
            "“最近对账日期”取该次体检的日期（未记录具体时刻）；“体检异常项”统计体检发现的全部问题（含评审、链接、未纳管等），不等同于索引损坏。",
        );
    }
    if let Some(err) = app.review.graph_error.clone() {
        ui.add_space(6.0);
        notice(
            ui,
            &format!("派生链接图不可用：{err}（不影响 Markdown 真源）"),
            NoticeTone::Warning,
        );
    }

    // ---- UI preferences ----------------------------------------------
    ui.add_space(18.0);
    section_label(ui, "界面偏好");
    let current_default = app.runtime.settings().ui.editor_mode_default.clone();
    let is_source = current_default == "source";
    let ui_mode_desc = format!(
        "当前生效：{}。对之后打开的笔记生效；仅影响界面显示偏好，不写入笔记内容。",
        if is_source {
            "source（Markdown 源码）"
        } else {
            "wysiwyg（块编辑，默认）"
        }
    );
    let ui_mode_width = choice_button_width(ui, "source（Markdown 源码）", false)
        + 8.0
        + choice_button_width(ui, "wysiwyg（块编辑）", false);
    let picked_choice = setting_row(
        ui,
        "新打开笔记的默认编辑模式",
        Some(&ui_mode_desc),
        ui_mode_width,
        |ui| {
            let mut picked: Option<String> = None;
            // Right-to-left control area: add the visually rightmost first.
            if choice_button(ui, "source（Markdown 源码）", is_source, false, 30.0).clicked() {
                picked = Some("source".to_string());
            }
            if choice_button(ui, "wysiwyg（块编辑）", !is_source, false, 30.0).clicked() {
                picked = Some("wysiwyg".to_string());
            }
            picked
        },
    );
    if let Some(choice) = picked_choice
        && choice != current_default
    {
        actions.save_ui_choice = Some(choice);
    }
    ui.add_space(10.0);
    footnote(
        ui,
        "图谱布局（circle/grid）、孤立/断链显示与标签过滤保存在 UI 设置中，并在“链接图谱”页修改；不写入笔记。",
    );

    // ---- Status & diagnostics ---------------------------------------
    ui.add_space(18.0);
    section_label(ui, "运行状态与诊断");
    card_frame(ui, |ui| {
        row_frame(ui, |ui| {
            row_copy(ui, "运行状态", None);
            ui.add_space(4.0);
            let tray_text = if app.tray.is_some() {
                "可用"
            } else {
                "不可用（见托盘错误）"
            };
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "HTTP MCP：{} · 系统托盘：{} · 后台驻留：{}",
                        http_status_text(&app.http_status),
                        tray_text,
                        if app.runtime.is_background_required() {
                            "需要"
                        } else {
                            "不需要"
                        }
                    ))
                    .size(11.5)
                    .color(MUTED),
                )
                .wrap(),
            );
            ui.add_space(2.0);
            ui.add(
                Label::new(
                    RichText::new(format!("vault：{}", app.vault_root.display()))
                        .size(11.5)
                        .color(MUTED),
                )
                .wrap(),
            );
            ui.add_space(2.0);
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "本机配置目录：{}",
                        app.runtime.paths().config_dir.display()
                    ))
                    .size(11.5)
                    .color(MUTED),
                )
                .wrap(),
            );
        });

        let log_count = app.error_log.len();
        let log_desc = if log_count == 0 {
            "暂无错误日志。".to_string()
        } else if log_count > 20 {
            format!("共 {log_count} 条，显示最近 20 条（按时间倒序）；仅保留在当前进程内存。")
        } else {
            format!("共 {log_count} 条，按时间倒序；仅保留在当前进程内存。")
        };
        let clear_clicked = setting_row(
            ui,
            &format!("错误/警告日志（{log_count}）"),
            Some(&log_desc),
            104.0,
            |ui| {
                if log_count == 0 {
                    subdued_button(ui, "清空日志");
                    false
                } else {
                    ui_theme::text_button(ui, "清空日志", false, true).clicked()
                }
            },
        );
        if clear_clicked {
            actions.clear_log = true;
        }

        if !app.error_log.is_empty() {
            egui::Frame::NONE
                .fill(HINT_BG)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    egui::ScrollArea::vertical()
                        .id_salt("settings_error_log_scroll")
                        .max_height(128.0)
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let shown: Vec<&String> = app.error_log.iter().rev().take(20).collect();
                            for (idx, line) in shown.iter().enumerate() {
                                ui.push_id(("error_log_line", idx), |ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(format!("· {line}"))
                                                .size(11.5)
                                                .color(TEXT_SOFT),
                                        )
                                        .wrap(),
                                    );
                                });
                                if idx + 1 < shown.len() {
                                    ui.add_space(3.0);
                                }
                            }
                        });
                });
        }
    });
}

fn index_overview(ui: &mut Ui, generation: &str, reconciled: &str, anomalies: &str) {
    let total = ui.available_width();
    let spacing = 12.0;
    let fixed = 2.0 * (spacing * 2.0 + 1.0);
    let left = (total - fixed).max(120.0);
    let col1 = left * 0.46;
    let col2 = left * 0.29;
    let col3 = (left - col1 - col2).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        metric_column(ui, col1, "缓存 generation", generation, true);
        metric_divider(ui, spacing);
        metric_column(ui, col2, "最近对账日期", reconciled, false);
        metric_divider(ui, spacing);
        metric_column(ui, col3, "体检异常项", anomalies, false);
    });
}

fn metric_column(ui: &mut Ui, width: f32, label: &str, value: &str, mono: bool) {
    // Explicit height (rather than zero) keeps the horizontal overview columns
    // on one baseline in egui; zero-height children can make siblings drop a line.
    let metric_height = 44.0;
    ui.allocate_ui_with_layout(
        vec2(width, metric_height),
        Layout::top_down(Align::LEFT),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add(Label::new(RichText::new(label).size(11.5).color(MUTED)).wrap());
            ui.add_space(3.0);
            let rich = if mono {
                RichText::new(value)
                    .family(FontFamily::Monospace)
                    .size(12.0)
                    .color(TEXT_SOFT)
            } else {
                ui_theme::medium_text(value, 15.0, TEXT)
            };
            ui.add(Label::new(rich).wrap());
        },
    );
}

fn metric_divider(ui: &mut Ui, space: f32) {
    ui.add_space(space);
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 40.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, DIVIDER);
    ui.add_space(space);
}

// ---------------------------------------------------------------------------
// Shared drawing primitives
// ---------------------------------------------------------------------------

fn section_label(ui: &mut Ui, text: &str) {
    ui.add(Label::new(ui_theme::medium_text(text, 11.5, MUTED)));
    ui.add_space(8.0);
}

fn card_frame<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 9))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 6.0;
            add(ui)
        })
        .inner
}

fn row_frame<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 7))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 12))
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
        .inner
}

fn row_copy(ui: &mut Ui, title: &str, desc: Option<&str>) {
    ui.add(Label::new(RichText::new(title).size(13.0).color(TEXT_SOFT)).wrap());
    if let Some(desc) = desc {
        ui.add_space(2.0);
        ui.add(Label::new(RichText::new(desc).size(11.5).color(MUTED)).wrap());
    }
}

fn setting_row<R>(
    ui: &mut Ui,
    title: &str,
    desc: Option<&str>,
    right_width: f32,
    add_control: impl FnOnce(&mut Ui) -> R,
) -> R {
    row_frame(ui, |ui| {
        let total = ui.available_width();
        let gap = 20.0;
        let copy_w = (total - gap - right_width).max(0.0);
        // Measure the wrapped copy up front, then give both columns the same
        // explicit height. Letting egui lay out zero-height horizontal children
        // makes the next widget jump to a second line and grows across frames.
        let title_font = FontId::new(13.0, ui_theme::family_regular());
        let desc_font = FontId::new(11.5, ui_theme::family_regular());
        let mut copy_h = ui
            .painter()
            .layout(title.to_owned(), title_font, TEXT_SOFT, copy_w.max(1.0))
            .size()
            .y;
        if let Some(desc) = desc {
            copy_h += 2.0
                + ui.painter()
                    .layout(desc.to_owned(), desc_font, MUTED, copy_w.max(1.0))
                    .size()
                    .y;
        }
        let control_h = 30.0;
        let content_h = copy_h.max(control_h);

        if copy_w < 150.0 {
            // Narrow fallback: copy above controls so nothing overflows the card.
            return ui
                .allocate_ui_with_layout(
                    vec2(total, content_h + 8.0 + control_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(total);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let _copy = ui.allocate_ui_with_layout(
                            vec2(total, copy_h),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(total);
                                ui.spacing_mut().item_spacing.y = 0.0;
                                row_copy(ui, title, desc);
                            },
                        );
                        ui.add_space(8.0);
                        let remaining = ui.available_width();
                        ui.allocate_ui_with_layout(
                            vec2(remaining, control_h),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                add_control(ui)
                            },
                        )
                        .inner
                    },
                )
                .inner;
        }

        ui.allocate_ui_with_layout(
            vec2(total, content_h),
            Layout::left_to_right(Align::TOP),
            |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let _copy = ui.allocate_ui_with_layout(
                    vec2(copy_w, content_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(copy_w);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        row_copy(ui, title, desc);
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(right_width, content_h),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        add_control(ui)
                    },
                )
                .inner
            },
        )
        .inner
    })
}

fn switch_row(ui: &mut Ui, title: &str, desc: Option<&str>, value: &mut bool) -> bool {
    setting_row(ui, title, desc, 38.0, |ui| {
        ui_theme::switch(ui, value, true).changed()
    })
}

fn notice(ui: &mut Ui, text: &str, tone: NoticeTone) {
    let fill = match tone {
        NoticeTone::Error => SOFT_ERR_BG,
        NoticeTone::Warning => SOFT_WARN_BG,
        NoticeTone::Success | NoticeTone::Info => HINT_BG,
    };
    let color = match tone {
        NoticeTone::Error => TEXT,
        _ => TEXT_SOFT,
    };
    egui::Frame::NONE
        .fill(fill)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            ui.add(Label::new(RichText::new(text).size(11.5).color(color)).wrap());
        });
}

fn footnote(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).size(11.0).color(FAINT)).wrap());
}

/// One quiet status row: a small status dot, the effective access summary and a
/// right-aligned disclosure link for the long diagnostics text. Returns true
/// when the disclosure link was clicked.
fn quiet_status_line(ui: &mut Ui, text: &str, active: bool, details_label: &str) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (dot_rect, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
        let dot_color = if active {
            ACCENT
        } else {
            Color32::from_rgb(102, 102, 102)
        };
        ui.painter().circle_filled(
            pos2(dot_rect.left() + 3.0, dot_rect.center().y),
            3.0,
            dot_color,
        );
        ui.add_space(2.0);
        ui.add(Label::new(RichText::new(text).size(11.5).color(MUTED)));
        let link_width = text_width(ui, details_label, 11.5);
        let remaining = ui.available_width();
        if remaining > link_width {
            ui.add_space(remaining - link_width);
        }
        quiet_link(ui, details_label).clicked()
    })
    .inner
}

/// A minimal inline text action without any button chrome.
fn quiet_link(ui: &mut Ui, label: &str) -> Response {
    let font = FontId::new(11.5, ui_theme::family_regular());
    let width = text_width(ui, label, 11.5);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click());
    let hovered = ui_theme::hand_cursor(ui, &response);
    let pressed = response.is_pointer_button_down_on();
    let color = if hovered || pressed { TEXT } else { MUTED };
    ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand2(vec2(1.0, 0.0)),
            CornerRadius::same(4),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
            StrokeKind::Inside,
        );
    }
    if pressed {
        ui_theme::press_feedback(ui, rect.expand2(vec2(2.0, 1.0)), 4, &response);
    }
    response
}

fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            FontId::new(size, ui_theme::family_regular()),
            TEXT_SOFT,
        )
        .size()
        .x
}

fn meta_chip(ui: &mut Ui, text: &str) -> Response {
    let font = FontId::new(11.0, ui_theme::family_regular());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, TEXT_SOFT);
    let text_size = galley.size();
    let (rect, response) = ui.allocate_exact_size(vec2(text_size.x + 18.0, 24.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(7), HINT_BG);
    ui.painter().galley(
        pos2(
            rect.center().x - text_size.x * 0.5,
            rect.center().y - text_size.y * 0.5,
        ),
        galley,
        TEXT_SOFT,
    );
    response
}

fn header_button(ui: &mut Ui, label: &str) -> Response {
    let font = FontId::new(12.0, ui_theme::family_regular());
    let width = text_width(ui, label, 12.0) + 24.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let hovered = response.hovered();
    let fill = if response.is_pointer_button_down_on() {
        Color32::from_rgb(70, 70, 70)
    } else if hovered {
        Color32::from_rgb(63, 63, 63)
    } else {
        Color32::from_rgb(52, 52, 52) // #343434 header pill
    };
    let fg = if hovered { TEXT } else { TEXT_SOFT };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(8),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
            StrokeKind::Inside,
        );
    }
    if hovered {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Visible but non-interactive action (same footprint as a secondary pill).
fn subdued_button(ui: &mut Ui, label: &str) {
    let width = text_width(ui, label, 12.0) + 20.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), HINT_BG);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.0, ui_theme::family_regular()),
        FAINT,
    );
}

fn choice_button_width(ui: &Ui, label: &str, dot: bool) -> f32 {
    text_width(ui, label, 11.5) + if dot { 6.0 + 8.0 } else { 0.0 } + 24.0
}

fn choice_button(ui: &mut Ui, label: &str, selected: bool, dot: bool, height: f32) -> Response {
    let width = choice_button_width(ui, label, dot);
    choice_button_inner(ui, label, selected, dot, height, width)
}

fn choice_button_sized(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    dot: bool,
    height: f32,
    width: f32,
) -> Response {
    choice_button_inner(ui, label, selected, dot, height, width)
}

fn choice_button_inner(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    dot: bool,
    height: f32,
    width: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = ui_theme::hand_cursor(ui, &response);
    let pressed = response.is_pointer_button_down_on();
    let fill = if selected {
        if pressed {
            Color32::from_rgb(84, 84, 84)
        } else if hovered {
            Color32::from_rgb(68, 68, 68)
        } else {
            SELECTED
        }
    } else if pressed {
        Color32::from_rgb(44, 44, 44)
    } else if hovered {
        Color32::from_rgb(54, 54, 54)
    } else {
        HINT_BG
    };
    let fg = if selected || hovered || pressed {
        TEXT
    } else {
        TEXT_SOFT
    };
    let radius = CornerRadius::same(9);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    let mut x = rect.left() + 12.0;
    if dot {
        let dot_color = if selected {
            ACCENT
        } else {
            Color32::from_rgb(102, 102, 102)
        };
        painter.circle_filled(pos2(x + 3.0, rect.center().y), 3.0, dot_color);
        x += 6.0 + 8.0;
    }
    painter.text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(11.5, ui_theme::family_regular()),
        fg,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(0.5),
            radius,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
            StrokeKind::Inside,
        );
    }
    if pressed {
        ui_theme::press_feedback(ui, rect, 9, &response);
    }
    response
}
