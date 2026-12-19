//! Note-scoped overlays of the redesigned UI: the "more" menu, verification /
//! trust popover, personal-verification modal, metadata modal, trust review,
//! move and direct-delete confirmations. Every action calls the real
//! `NoteApp` state machine; nothing here merely simulates a result.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Vec2,
};
use note_core::config::ReviewPolicy;
use note_core::model::{Actor, FreshnessStatus, NoteKind, NoteStatus, TrustState};

use crate::app::NoteApp;
use crate::metadata_form::{
    ExpiresAction, kind_label, trust_state_label, trust_summary_lines, verification_basis_label,
    verification_label,
};
use crate::ui_icons::Icon;
use crate::ui_theme::{
    FAINT, SOFT_ACCENT_BG, TEXT, TEXT_SOFT, family_medium, family_regular, hairline, hand_cursor,
    icon_button_sized, modal, press_feedback, text_button,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoreAction {
    Info,
    Verify,
    Trust,
    CopyMarkdown,
    ExportHtml,
    Revert,
    ToggleSource,
    Save,
    Reload,
    Move,
    Archive,
    Adopt,
    TakeoverLease,
    Delete,
}

impl NoteApp {
    pub(crate) fn render_note_popovers(&mut self, ctx: &egui::Context) {
        if self.session.is_none() || self.workspace.is_active_empty() {
            self.workspace.more_menu_open = false;
            self.workspace.verify_popover_open = false;
            self.workspace.info_modal_open = false;
            self.workspace.verify_modal_open = false;
            self.workspace.trust_modal_open = false;
            self.workspace.move_modal_open = false;
            self.workspace.delete_modal_open = false;
            self.workspace.filter_popup_open = false;
            return;
        }
        if self.workspace.more_menu_open {
            self.render_more_menu(ctx);
        }
        if self.workspace.verify_popover_open && !self.workspace.more_menu_open {
            self.render_verify_popover(ctx);
        }
        if self.workspace.info_modal_open {
            self.render_info_modal(ctx);
        }
        if self.workspace.verify_modal_open {
            self.render_verify_modal(ctx);
        }
        if self.workspace.trust_modal_open {
            self.render_trust_modal(ctx);
        }
        if self.workspace.move_modal_open {
            self.render_move_modal(ctx);
        }
        if self.workspace.delete_modal_open {
            self.render_delete_modal(ctx);
        }
    }

    fn open_verify_modal(&mut self) {
        let today = self
            .session
            .as_ref()
            .map(|session| session.today)
            .unwrap_or_else(|| chrono::Local::now().date_naive());
        if self.verify_form.review_after.trim().is_empty()
            && self.verify_form.review_policy.is_none()
        {
            self.verify_form.review_after = (today + chrono::Duration::days(90))
                .format("%Y-%m-%d")
                .to_string();
        }
        self.verify_error = None;
        self.workspace.verify_popover_open = false;
        self.workspace.verify_modal_open = true;
        self.workspace.more_menu_open = false;
    }

    fn open_info_modal(&mut self) {
        if self.metadata_form.is_none()
            && let Some(session) = self.session.as_ref()
        {
            self.metadata_form = session.metadata_form();
        }
        self.metadata_error = None;
        self.workspace.more_menu_open = false;
        self.workspace.verify_popover_open = false;
        self.workspace.info_modal_open = true;
    }

    fn render_more_menu(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let screen = ctx.content_rect();
        let anchor = self
            .workspace
            .more_button_rect
            .map(rect_from_tuple)
            .unwrap_or_else(|| {
                Rect::from_min_size(
                    Pos2::new(screen.right() - 48.0, screen.top() + 40.0),
                    Vec2::splat(28.0),
                )
            });
        let width = 264.0;
        let x = (anchor.right() - width).clamp(8.0, (screen.right() - width - 8.0).max(8.0));
        let y = (anchor.bottom() + 6.0).min((screen.bottom() - 420.0).max(8.0));
        let mut outside_clicked = false;
        egui::Area::new(egui::Id::unique("more_menu_outside"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let (_, response) = ui.allocate_exact_size(screen.size(), Sense::click());
                if response.clicked() {
                    outside_clicked = true;
                }
            });
        let mut action: Option<MoreAction> = None;
        let mode = session.buffer.mode();
        let dirty = self.any_dirty();
        let managed = session.metadata.is_some();
        egui::Area::new(egui::Id::unique("more_menu_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(x, y))
            .interactable(true)
            .show(ctx, |ui| {
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(32, 32, 32))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 165),
                    })
                    .inner_margin(egui::Margin::symmetric(8, 8));
                frame.show(ui, |ui| {
                    ui.set_width(width - 16.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if popup_menu_row(ui, Icon::Info, "笔记信息与时效", true, "") {
                        action = Some(MoreAction::Info);
                    }
                    if popup_menu_row(ui, Icon::ShieldCheckOutline, "核实与信任", managed, "")
                    {
                        action = Some(MoreAction::Verify);
                    }
                    if popup_menu_row(ui, Icon::FileCheck, "保存当前修改", dirty, "Ctrl+S") {
                        action = Some(MoreAction::Save);
                    }
                    if popup_menu_row(ui, Icon::Copy, "复制 Markdown", true, "") {
                        action = Some(MoreAction::CopyMarkdown);
                    }
                    if popup_menu_row(ui, Icon::Download, "导出为独立 HTML", true, "") {
                        action = Some(MoreAction::ExportHtml);
                    }
                    if popup_menu_row(ui, Icon::Refresh, "还原到上次保存", dirty, "") {
                        action = Some(MoreAction::Revert);
                    }
                    popup_separator(ui);
                    if popup_menu_row(
                        ui,
                        Icon::Terminal,
                        if mode == crate::editor::EditorMode::Source {
                            "返回编辑（块级所见即所得）"
                        } else {
                            "Markdown 源码模式"
                        },
                        true,
                        "",
                    ) {
                        action = Some(MoreAction::ToggleSource);
                    }
                    if popup_menu_row(ui, Icon::ShieldAlert, "信任评审…", managed, "") {
                        action = Some(MoreAction::Trust);
                    }
                    if popup_menu_row(ui, Icon::ArrowUp, "从磁盘重新加载", true, "") {
                        action = Some(MoreAction::Reload);
                    }
                    if popup_menu_row(ui, Icon::Edit, "重命名 / 移动…", managed, "") {
                        action = Some(MoreAction::Move);
                    }
                    if popup_menu_row(ui, Icon::Folder, "归档（保留在库中）", managed, "")
                    {
                        action = Some(MoreAction::Archive);
                    }
                    if session.unmanaged
                        && popup_menu_row(ui, Icon::FilePlus, "纳管（保留原文）", true, "")
                    {
                        action = Some(MoreAction::Adopt);
                    }
                    if session.lease.is_some()
                        && popup_menu_row(ui, Icon::Key, "接管 AI 租约", true, "")
                    {
                        action = Some(MoreAction::TakeoverLease);
                    }
                    popup_separator(ui);
                    if popup_menu_row(ui, Icon::Trash, "直接删除（不可恢复）", managed, "")
                    {
                        action = Some(MoreAction::Delete);
                    }
                    if !managed {
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new("未纳管笔记先纳管后才能核实、信任评审、移动或删除。")
                                    .size(11.0)
                                    .color(FAINT),
                            )
                            .wrap(),
                        );
                    }
                });
            });
        let esc = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if outside_clicked || esc {
            self.workspace.more_menu_open = false;
        }
        let Some(action) = action else {
            return;
        };
        self.workspace.more_menu_open = false;
        match action {
            MoreAction::Info => self.open_info_modal(),
            MoreAction::Verify => {
                self.workspace.verify_popover_open = true;
                self.workspace.more_menu_open = false;
            }
            MoreAction::Trust => {
                self.workspace.trust_modal_open = true;
                self.workspace.more_menu_open = false;
                self.trust_error = None;
            }
            MoreAction::CopyMarkdown => {
                ctx.copy_text(session.buffer.body());
                self.set_status("已复制 Markdown 正文（不含 frontmatter）到剪贴板");
            }
            MoreAction::ExportHtml => {
                self.export_current();
            }
            MoreAction::Revert => {
                if !self.any_dirty() {
                    self.set_status("当前没有需要还原的改动");
                } else {
                    self.open_confirm(crate::app::PendingConfirm::Reload);
                }
            }
            MoreAction::ToggleSource => {
                let target = if mode == crate::editor::EditorMode::Source {
                    crate::editor::EditorMode::Wysiwyg
                } else {
                    crate::editor::EditorMode::Source
                };
                self.switch_editor_mode(target);
                self.workspace.scroll_to_heading = None;
                self.set_status(if target == crate::editor::EditorMode::Source {
                    "已切换到 Markdown 源码模式（整篇正文原样编辑）"
                } else {
                    "已返回编辑模式（块级所见即所得）"
                });
            }
            MoreAction::Save => {
                self.save_body_and_metadata();
            }
            MoreAction::Reload => {
                self.request_reload_current();
            }
            MoreAction::Move => {
                self.move_ui.new_path = session.path.clone();
                self.move_ui.error = None;
                self.move_ui.report = None;
                self.workspace.move_modal_open = true;
            }
            MoreAction::Archive => {
                self.archive_current();
            }
            MoreAction::Adopt => {
                self.adopt_current();
            }
            MoreAction::TakeoverLease => {
                self.take_over_lease();
            }
            MoreAction::Delete => {
                self.begin_delete_confirmation();
                if self.delete_intent.is_armed() {
                    self.workspace.delete_modal_open = true;
                }
            }
        }
        ctx.request_repaint();
    }

    fn render_verify_popover(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let screen = ctx.content_rect();
        let anchor = self
            .workspace
            .verify_button_rect
            .or(self.workspace.more_button_rect)
            .map(rect_from_tuple)
            .unwrap_or_else(|| {
                Rect::from_min_size(
                    Pos2::new(screen.right() - 70.0, screen.top() + 40.0),
                    Vec2::splat(28.0),
                )
            });
        let width = 360.0;
        let x = (anchor.right() - width).clamp(8.0, (screen.right() - width - 8.0).max(8.0));
        let y = (anchor.bottom() + 6.0)
            .min(screen.bottom() - 280.0)
            .max(8.0);
        let mut outside_clicked = false;
        egui::Area::new(egui::Id::unique("verify_popover_outside"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let (_, response) = ui.allocate_exact_size(screen.size(), Sense::click());
                if response.clicked() {
                    outside_clicked = true;
                }
            });
        let mut personal_verify = false;
        let mut trust_review = false;
        egui::Area::new(egui::Id::unique("verify_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(x, y))
            .interactable(true)
            .show(ctx, |ui| {
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(32, 32, 32))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 165),
                    })
                    .inner_margin(egui::Margin::symmetric(18, 14));
                frame.show(ui, |ui| {
                    ui.set_width(width - 36.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new("核实与信任").size(10.5).color(FAINT));
                    ui.horizontal(|ui| {
                        let (icon, color) = popover_shield(&session);
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        icon.paint(
                            ui.painter(),
                            Rect::from_center_size(r.center(), Vec2::splat(28.0)),
                            color,
                            1.25,
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(trust_state_label(&session.trust))
                                    .size(13.5)
                                    .family(family_medium())
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(verification_label(session.metadata.as_ref()))
                                    .size(11.0)
                                    .color(TEXT_SOFT),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    hairline(ui);
                    ui.add_space(4.0);
                    if let Some(meta) = &session.metadata {
                        let who = match meta.verified_by {
                            Some(Actor::Human) => "本人（人工核实）",
                            Some(Actor::Ai) => "AI 已核实（不是人工认证）",
                            None => "未注明核实者",
                        };
                        field_line(ui, "核实者", who);
                        field_line(
                            ui,
                            "核实时间",
                            &meta
                                .verified_at
                                .map(|date| date.to_string())
                                .unwrap_or_else(|| "未核实".to_string()),
                        );
                        field_line(
                            ui,
                            "下次复核",
                            &meta
                                .review_after
                                .map(|date| date.to_string())
                                .unwrap_or_else(|| "未设置".to_string()),
                        );
                        field_line(
                            ui,
                            "核实依据",
                            &verification_basis_label(session.metadata.as_ref()),
                        );
                    } else {
                        ui.add(
                            egui::Label::new(
                                RichText::new("未纳管笔记没有可核实的元数据。请先纳管。")
                                    .size(12.0)
                                    .color(TEXT_SOFT),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(4.0);
                    for (index, line) in trust_summary_lines(&session.trust)
                        .into_iter()
                        .take(5)
                        .enumerate()
                    {
                        if index == 0 {
                            continue;
                        }
                        ui.add(
                            egui::Label::new(RichText::new(line).size(11.0).color(FAINT)).wrap(),
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let can_verify = session.metadata.is_some();
                        let verify = text_button(ui, "个人核实", true, can_verify);
                        if verify.clicked() {
                            personal_verify = true;
                        }
                        if crate::ui_theme::quiet_button(ui, "信任评审…")
                            .on_hover_text("人工提升或降级信任；AI 评审记录不会被显示为人工认证")
                            .clicked()
                        {
                            trust_review = true;
                        }
                    });
                });
            });
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if personal_verify {
            self.open_verify_modal();
        } else if trust_review {
            self.workspace.verify_popover_open = false;
            self.workspace.trust_modal_open = true;
            self.trust_error = None;
        } else if outside_clicked || esc {
            self.workspace.verify_popover_open = false;
        }
    }

    fn render_verify_modal(&mut self, ctx: &egui::Context) {
        let session = self.session.clone();
        let body_ok = session
            .as_ref()
            .is_some_and(|session| session.metadata.is_some());
        let mut submit = false;
        let mut cancel = false;
        let response = modal(
            ctx,
            egui::Id::unique("verify_modal"),
            Vec2::new(468.0, 420.0),
            |ui| {
                let body = ui.max_rect().shrink2(Vec2::new(24.0, 16.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("verify_modal_body")
                        .max_rect(body)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    |ui| {
                        ui.set_width(body.width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("核实与信任")
                                        .size(11.0)
                                        .color(FAINT),
                                );
                                ui.label(
                                    RichText::new("个人核实")
                                        .size(17.0)
                                        .family(family_medium())
                                        .color(TEXT),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::TOP),
                                |ui| {
                                    if icon_button_sized(ui, Icon::X, 30.0, 16.0, "关闭")
                                        .clicked()
                                    {
                                        cancel = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new("核实记录人工确认的时间、依据与下次复核日期。提交后顶部盾牌恢复为可信状态；正文变化后仍会进入重新评审。")
                                    .size(12.0)
                                    .color(TEXT_SOFT),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        if session
                            .as_ref()
                            .is_some_and(|session| session.freshness == FreshnessStatus::Expired)
                        {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("这篇笔记已过期：请同时设置新的未来失效日期或选择清空 expires_at。")
                                        .size(11.5)
                                        .color(TEXT_SOFT),
                                )
                                .wrap(),
                            );
                        }
                        ui.label(RichText::new("核实依据（必填）").size(12.0).color(TEXT_SOFT));
                        ui.add(
                            egui::TextEdit::multiline(&mut self.verify_form.basis)
                                .desired_rows(4)
                                .desired_width(body.width())
                                .hint_text("说明你核对了哪些来源、时间与适用范围。"),
                        );
                        ui.label(RichText::new("下次复核日期").size(12.0).color(TEXT_SOFT));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.verify_form.review_after)
                                .desired_width(body.width())
                                .hint_text("YYYY-MM-DD；须晚于今天"),
                        );
                        if !body_ok {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("未纳管笔记没有元数据，不能个人核实；请先纳管。")
                                        .size(12.0)
                                        .color(TEXT_SOFT),
                                )
                                .wrap(),
                            );
                        }
                        let advanced = egui::CollapsingHeader::new("更多选项：复核策略与失效日期")
                            .id_salt("verify_advanced")
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.label(RichText::new("复核策略").size(11.5).color(TEXT_SOFT));
                                let combo = egui::ComboBox::from_id_salt("verify_policy_modal")
                                    .selected_text(policy_label(self.verify_form.review_policy))
                                    .show_ui(ui, |ui| {
                                        for value in [
                                            None,
                                            Some(ReviewPolicy::Fast),
                                            Some(ReviewPolicy::Normal),
                                            Some(ReviewPolicy::Slow),
                                            Some(ReviewPolicy::None),
                                        ] {
                                            ui.selectable_value(
                                                &mut self.verify_form.review_policy,
                                                value,
                                                policy_label(value),
                                            );
                                        }
                                    });
                                let _ = combo
                                    .response
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                ui.label(
                                    RichText::new("复核策略与上面的复核日期只能二选一。")
                                        .size(11.0)
                                        .color(FAINT),
                                );
                                let mut mode = match &self.verify_form.expires_action {
                                    ExpiresAction::Keep => 0u8,
                                    ExpiresAction::Clear => 1,
                                    ExpiresAction::Set(_) => 2,
                                };
                                ui.horizontal_wrapped(|ui| {
                                    let _ = ui
                                        .radio_value(&mut mode, 0, "保持 expires_at")
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    let _ = ui
                                        .radio_value(&mut mode, 1, "清空 expires_at")
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    let _ = ui
                                        .radio_value(&mut mode, 2, "设置新日期")
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                });
                                let mut date = match &self.verify_form.expires_action {
                                    ExpiresAction::Set(s) => s.clone(),
                                    _ => String::new(),
                                };
                                if mode == 2 {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut date)
                                            .desired_width(body.width())
                                            .hint_text("YYYY-MM-DD"),
                                    );
                                }
                                self.verify_form.expires_action = match mode {
                                    0 => ExpiresAction::Keep,
                                    1 => ExpiresAction::Clear,
                                    _ => ExpiresAction::Set(date),
                                };
                            });
                        let _ = advanced
                            .header_response
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if let Some(err) = &self.verify_error {
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(err).size(12.0).color(TEXT),
                                )
                                .wrap(),
                            );
                        }
                        ui.add_space(6.0);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if text_button(
                                    ui,
                                    "完成个人核实",
                                    true,
                                    body_ok,
                                )
                                .clicked()
                                    && body_ok
                                {
                                    submit = true;
                                }
                                if text_button(ui, "取消", false, true).clicked() {
                                    cancel = true;
                                }
                            },
                        );
                    },
                );
            },
        );
        if response.close_requested || cancel {
            self.workspace.verify_modal_open = false;
            self.verify_error = None;
            self.verify_form = crate::metadata_form::VerifyForm::default();
            return;
        }
        if submit {
            if self.verify_form.basis.trim().is_empty() {
                self.verify_error = Some("请填写核实依据后再提交个人核实。".to_string());
                return;
            }
            let today = self
                .session
                .as_ref()
                .map(|session| session.today)
                .unwrap_or_else(|| chrono::Local::now().date_naive());
            if self.verify_form.review_policy.is_none()
                && !self.verify_form.review_after.trim().is_empty()
            {
                match chrono::NaiveDate::parse_from_str(
                    self.verify_form.review_after.trim(),
                    "%Y-%m-%d",
                ) {
                    Ok(date) if date > today => {}
                    Ok(_) => {
                        self.verify_error =
                            Some("下次复核日期须晚于今天；请选择未来日期。".to_string());
                        return;
                    }
                    Err(_) => {
                        self.verify_error = Some("下次复核日期格式须为 YYYY-MM-DD。".to_string());
                        return;
                    }
                }
            }
            if self.submit_verify() {
                self.workspace.verify_modal_open = false;
                self.verify_form = crate::metadata_form::VerifyForm::default();
            }
        }
    }

    fn render_info_modal(&mut self, ctx: &egui::Context) {
        let session = self.session.clone();
        let superseded_options: Vec<(String, String)> = self
            .all_items
            .iter()
            .filter(|item| {
                item.id.is_some()
                    && session
                        .as_ref()
                        .is_none_or(|session| item.path != session.path)
            })
            .filter_map(|item| {
                item.id
                    .clone()
                    .map(|id| (id, format!("{} · {}", item.title, item.path)))
            })
            .collect();
        let mut save = false;
        let mut cancel = false;
        let response = modal(
            ctx,
            egui::Id::unique("info_modal"),
            Vec2::new(540.0, 700.0),
            |ui| {
                let body = ui.max_rect().shrink2(Vec2::new(24.0, 16.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("info_modal_body")
                        .max_rect(body)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    |ui| {
                        ui.set_width(body.width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("笔记信息与时效")
                                        .size(17.0)
                                        .family(family_medium())
                                        .color(TEXT),
                                );
                                ui.label(
                                    RichText::new("只把改动过的字段写回 frontmatter；取消不会写入。")
                                        .size(11.5)
                                        .color(FAINT),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::TOP),
                                |ui| {
                                    if icon_button_sized(ui, Icon::X, 30.0, 16.0, "关闭")
                                        .clicked()
                                    {
                                        cancel = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        let footer_h = 44.0;
                        let form_h = (ui.available_height() - footer_h).max(160.0);
                        let form_rect = Rect::from_min_size(
                            ui.cursor().min,
                            Vec2::new(body.width(), form_h),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .id_salt("info_form_scroll")
                                .max_rect(form_rect)
                                .layout(egui::Layout::top_down(egui::Align::LEFT)),
                            |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("info_form_scroll_area")
                                    .auto_shrink([false, false])
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                    )
                                    .show(ui, |ui| {
                                        ui.set_width(body.width());
                                        ui.spacing_mut().item_spacing.y = 4.0;
                                        if let Some(form) = self.metadata_form.as_mut() {
                                            info_field(ui, "标题", "笔记标题", |ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.title)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("笔记标题"),
                                                );
                                            });
                                            info_field(ui, "摘要", "一句话说明这篇笔记", |ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.summary)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("留空 = 不设置摘要"),
                                                );
                                            });
                                            ui.columns(2, |cols| {
                                                cols[0].label(RichText::new("类型").size(11.5).color(TEXT_SOFT));
                                                let kind_combo = egui::ComboBox::from_id_salt("info_kind")
                                                    .selected_text(kind_label(form.kind))
                                                    .show_ui(&mut cols[0], |ui| {
                                                        for candidate in [
                                                            NoteKind::Knowledge,
                                                            NoteKind::Project,
                                                            NoteKind::Log,
                                                        ] {
                                                            ui.selectable_value(
                                                                &mut form.kind,
                                                                candidate,
                                                                kind_label(candidate),
                                                            );
                                                        }
                                                    });
                                                let _ = kind_combo
                                                    .response
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                                cols[1].label(RichText::new("状态").size(11.5).color(TEXT_SOFT));
                                                let status_combo = egui::ComboBox::from_id_salt("info_status")
                                                    .selected_text(status_text(form.status))
                                                    .show_ui(&mut cols[1], |ui| {
                                                        for candidate in [
                                                            NoteStatus::Active,
                                                            NoteStatus::Deprecated,
                                                            NoteStatus::Archived,
                                                        ] {
                                                            ui.selectable_value(
                                                                &mut form.status,
                                                                candidate,
                                                                status_text(candidate),
                                                            );
                                                        }
                                                    });
                                                let _ = status_combo
                                                    .response
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            });
                                            ui.add_space(3.0);
                                            info_field(ui, "标签", "逗号分隔，自动去重并规范为小写", |ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.tags)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("设计原则, 可靠性"),
                                                );
                                            });
                                            ui.columns(2, |cols| {
                                                cols[0].label(RichText::new("下次复核日期 review_after").size(11.5).color(TEXT_SOFT));
                                                cols[0].add(
                                                    egui::TextEdit::singleline(&mut form.review_after)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("YYYY-MM-DD"),
                                                );
                                                cols[1].label(RichText::new("失效日期 expires_at").size(11.5).color(TEXT_SOFT));
                                                cols[1].add(
                                                    egui::TextEdit::singleline(&mut form.expires_at)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("YYYY-MM-DD"),
                                                );
                                            });
                                            ui.add_space(3.0);
                                            info_field(ui, "适用范围 applies_to", "每行一项", |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut form.applies_to)
                                                        .desired_rows(2)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("每行一项：环境 / 版本 / 条件"),
                                                );
                                            });
                                            info_field(ui, "来源与依据 sources", "每行一项", |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut form.sources)
                                                        .desired_rows(2)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("每行一项：来源链接 / 记录"),
                                                );
                                            });
                                            ui.label(RichText::new("由哪篇笔记替代 superseded_by").size(11.5).color(TEXT_SOFT));
                                            let selected = form.superseded_by.trim();
                                            let selected_text = superseded_options
                                                .iter()
                                                .find(|(id, _)| id == selected)
                                                .map(|(_, label)| label.clone())
                                                .unwrap_or_else(|| {
                                                    if selected.is_empty() {
                                                        "无".to_string()
                                                    } else {
                                                        format!("{selected}（当前）")
                                                    }
                                                });
                                            let superseded_combo = egui::ComboBox::from_id_salt("info_superseded_by")
                                                .selected_text(selected_text)
                                                .width(body.width() - 8.0)
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(
                                                        &mut form.superseded_by,
                                                        String::new(),
                                                        "无",
                                                    );
                                                    for (id, label) in &superseded_options {
                                                        ui.selectable_value(
                                                            &mut form.superseded_by,
                                                            id.clone(),
                                                            label,
                                                        );
                                                    }
                                                });
                                            let _ = superseded_combo
                                                .response
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        } else {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new("未纳管笔记没有可编辑的 frontmatter；请先通过“更多 → 纳管”。")
                                                        .size(12.0)
                                                        .color(TEXT_SOFT),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    });
                            },
                        );
                        if let Some(err) = &self.metadata_error {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(err).size(11.5).color(TEXT_SOFT),
                                )
                                .wrap(),
                            );
                        }
                        let footer_rect = Rect::from_min_size(
                            ui.cursor().min,
                            Vec2::new(body.width(), footer_h),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .id_salt("info_footer")
                                .max_rect(footer_rect)
                                .layout(egui::Layout::right_to_left(egui::Align::Center)),
                            |ui| {
                                if text_button(
                                    ui,
                                    "保存笔记信息与时效",
                                    true,
                                    session.as_ref().is_some_and(|s| s.metadata.is_some()),
                                )
                                .clicked()
                                {
                                    save = true;
                                }
                                if text_button(ui, "取消", false, true).clicked() {
                                    cancel = true;
                                }
                            },
                        );
                    },
                );
            },
        );
        if response.close_requested || cancel {
            self.workspace.info_modal_open = false;
            self.metadata_error = None;
            self.metadata_form = session.as_ref().and_then(|s| s.metadata_form());
            return;
        }
        if save {
            let ok = self.save_body_and_metadata();
            if ok {
                self.workspace.info_modal_open = false;
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
            } else if self.session.as_ref().is_some_and(|s| s.conflict.is_some()) {
                self.workspace.info_modal_open = false;
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
            } else if self.metadata_error.is_none() {
                self.metadata_error = Some(self.status_message.clone().unwrap_or_else(|| {
                    "保存失败；请检查字段格式或先处理未保存的修改。".to_string()
                }));
            }
        }
    }

    fn render_trust_modal(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let mut promote = false;
        let mut demote = false;
        let mut cancel = false;
        let response = modal(
            ctx,
            egui::Id::unique("trust_modal"),
            Vec2::new(560.0, 400.0),
            |ui| {
                let body = ui.max_rect().shrink2(Vec2::new(24.0, 16.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("trust_modal_body")
                        .max_rect(body)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    |ui| {
                        ui.set_width(body.width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("信任评审")
                                    .size(17.0)
                                    .family(family_medium())
                                    .color(TEXT),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::TOP),
                                |ui| {
                                    if icon_button_sized(ui, Icon::X, 30.0, 16.0, "关闭")
                                        .clicked()
                                    {
                                        cancel = true;
                                    }
                                },
                            );
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new("提升为可信必须填写评审依据；通过本界面评审记为人工（human）。正文变化后旧评审失效，需要重新评审。AI 评审记录始终单独标明，不会显示为人工认证。")
                                    .size(11.5)
                                    .color(TEXT_SOFT),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("trust_summary_scroll")
                            .auto_shrink([false, false])
                            .max_height(160.0)
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                for line in trust_summary_lines(&session.trust) {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(line).size(11.5).color(EXTRA_CLR),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("评审依据 basis（提升时必填）").size(12.0).color(TEXT_SOFT),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.trust_basis)
                                .desired_width(body.width())
                                .hint_text("例如：已核对来源并实测"),
                        );
                        if let Some(err) = &self.trust_error {
                            ui.add_space(2.0);
                            ui.add(
                                egui::Label::new(RichText::new(err).size(12.0).color(TEXT))
                                    .wrap(),
                            );
                        }
                        ui.add_space(8.0);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if text_button(ui, "提升为可信（人工评审）", true, true)
                                    .clicked()
                                {
                                    promote = true;
                                }
                                if text_button(ui, "降为未信任（人工评审）", false, true)
                                    .clicked()
                                {
                                    demote = true;
                                }
                                if text_button(ui, "取消", false, true).clicked() {
                                    cancel = true;
                                }
                            },
                        );
                    },
                );
            },
        );
        if response.close_requested || cancel {
            self.workspace.trust_modal_open = false;
            self.trust_error = None;
            return;
        }
        if promote || demote {
            let ok = self.submit_trust(promote);
            if ok {
                self.workspace.trust_modal_open = false;
                self.trust_error = None;
            } else if self.session.as_ref().is_some_and(|s| s.conflict.is_some()) {
                self.workspace.trust_modal_open = false;
            }
        }
    }

    fn render_move_modal(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let modal_h = if self.move_ui.report.is_some() {
            470.0
        } else {
            300.0
        };
        let mut execute = false;
        let mut close = false;
        let response = modal(
            ctx,
            egui::Id::unique("move_modal"),
            Vec2::new(560.0, modal_h),
            |ui| {
                let body = ui.max_rect().shrink2(Vec2::new(24.0, 16.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("move_modal_body")
                        .max_rect(body)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    |ui| {
                        ui.set_width(body.width());
                        ui.spacing_mut().item_spacing.y = 5.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("重命名 / 移动")
                                    .size(17.0)
                                    .family(family_medium())
                                    .color(TEXT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                if icon_button_sized(ui, Icon::X, 30.0, 16.0, "关闭").clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("当前路径：{}", session.path))
                                    .size(12.0)
                                    .color(TEXT_SOFT),
                            )
                            .wrap(),
                        );
                        ui.label(
                            RichText::new("新的 vault 内相对路径（.md）")
                                .size(12.0)
                                .color(TEXT_SOFT),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.move_ui.new_path)
                                .desired_width(body.width())
                                .hint_text("notes/new-name.md"),
                        );
                        let _ = ui
                            .checkbox(
                                &mut self.move_ui.update_backlinks,
                                "同时尽力更新入站链接（标准链接 / wikilink / 块引用 / 嵌入）",
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "移动保留笔记 ID 与 revision；冲突或失败时不会静默覆盖目标。",
                                )
                                .size(11.0)
                                .color(FAINT),
                            )
                            .wrap(),
                        );
                        if let Some(err) = &self.move_ui.error {
                            ui.add(
                                egui::Label::new(RichText::new(err).size(12.0).color(TEXT)).wrap(),
                            );
                        }
                        if let Some(report) = &self.move_ui.report {
                            ui.add_space(4.0);
                            egui::Frame::NONE
                                .fill(SOFT_ACCENT_BG)
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(egui::Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "移动报告：{} → {}",
                                                report.old_path, report.new_path
                                            ))
                                            .size(11.5)
                                            .color(TEXT_SOFT),
                                        )
                                        .wrap(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "已更新入站链接 {} 条；失败 {} 条",
                                            report.updated.len(),
                                            report.failed.len()
                                        ))
                                        .size(11.0)
                                        .color(FAINT),
                                    );
                                    for (path, raw, err) in report.failed.iter().take(4) {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("· {path} {raw}：{err}"))
                                                    .size(10.5)
                                                    .color(FAINT),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    for warning in report.warnings.iter().take(4) {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("· {warning}"))
                                                    .size(10.5)
                                                    .color(FAINT),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });
                        }
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if text_button(ui, "执行移动", true, true).clicked() {
                                execute = true;
                            }
                            if text_button(ui, "关闭", false, true).clicked() {
                                close = true;
                            }
                        });
                    },
                );
            },
        );
        if response.close_requested || close {
            self.workspace.move_modal_open = false;
            return;
        }
        if execute {
            self.move_current();
            if self
                .session
                .as_ref()
                .is_some_and(|session| session.path == self.move_ui.new_path.trim())
                && self.move_ui.error.is_none()
            {
                // Keep the modal open on a success report so failures and
                // warnings remain visible until the user closes it.
                self.move_ui.new_path = self
                    .session
                    .as_ref()
                    .map(|session| session.path.clone())
                    .unwrap_or_default();
            }
        }
    }

    fn render_delete_modal(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.clone() else {
            self.workspace.delete_modal_open = false;
            return;
        };
        let mut confirm = false;
        let mut cancel = false;
        let modal_h = if self.any_dirty() || self.delete_error.is_some() {
            300.0
        } else {
            250.0
        };
        let response = modal(
            ctx,
            egui::Id::unique("delete_modal"),
            Vec2::new(520.0, modal_h),
            |ui| {
                let body = ui.max_rect().shrink2(Vec2::new(24.0, 18.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("delete_modal_body")
                        .max_rect(body)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    |ui| {
                        ui.set_width(body.width());
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(
                                Vec2::new(20.0, 24.0),
                                Sense::hover(),
                            );
                            Icon::Trash.paint(
                                ui.painter(),
                                Rect::from_center_size(icon_rect.center(), Vec2::splat(20.0)),
                                TEXT_SOFT,
                                1.5,
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("直接删除这篇笔记？")
                                    .size(17.0)
                                    .family(family_medium())
                                    .color(TEXT),
                            );
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "《{}》 将从 vault 中永久删除，并清理关联的索引与反向链接。",
                                    session.title
                                ))
                                .size(13.0)
                                .color(TEXT_SOFT),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new("没有回收站、软删除或撤销，删除后不可恢复。删除请求带 revision 与幂等键；冲突时不会删除，重试会沿用同一幂等键。")
                                    .size(11.5)
                                    .color(FAINT),
                            )
                            .wrap(),
                        );
                        if self.any_dirty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("当前笔记有未保存修改：删除前请先保存或取消删除并放弃修改。")
                                        .size(11.5)
                                        .color(TEXT_SOFT),
                                )
                                .wrap(),
                            );
                        }
                        if let Some(err) = &self.delete_error {
                            ui.add(
                                egui::Label::new(RichText::new(err).size(12.0).color(TEXT))
                                    .wrap(),
                            );
                        }
                        ui.add_space(6.0);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if text_button(ui, "确认直接删除", false, true).clicked() {
                                    confirm = true;
                                }
                                if text_button(ui, "取消", true, true).clicked() {
                                    cancel = true;
                                }
                            },
                        );
                    },
                );
            },
        );
        if response.close_requested || cancel {
            self.cancel_delete_confirmation();
            self.workspace.delete_modal_open = false;
            return;
        }
        if confirm {
            self.confirm_delete();
            if self.session.is_none() {
                self.workspace.delete_modal_open = false;
            }
        }
    }
}

const EXTRA_CLR: Color32 = Color32::from_rgb(175, 175, 175);

fn rect_from_tuple(value: [f32; 4]) -> Rect {
    Rect::from_min_max(Pos2::new(value[0], value[1]), Pos2::new(value[2], value[3]))
}

fn popup_separator(ui: &mut egui::Ui) {
    ui.add_space(3.0);
    hairline(ui);
    ui.add_space(3.0);
}

fn popup_menu_row(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    shortcut: &str,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    let hovered = enabled && hand_cursor(ui, &response);
    let pressed = enabled && response.is_pointer_button_down_on();
    if hovered || pressed {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(255, 255, 255, if pressed { 34 } else { 19 }),
        );
    }
    let color = if enabled {
        if hovered || pressed { TEXT } else { TEXT_SOFT }
    } else {
        Color32::from_rgb(98, 98, 98)
    };
    icon.paint(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.left() + 15.0, rect.center().y),
            Vec2::splat(15.0),
        ),
        if enabled {
            if hovered || pressed { TEXT } else { TEXT_SOFT }
        } else {
            color
        },
        1.45,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 30.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(12.0, family_regular()),
        color,
    );
    if !shortcut.is_empty() {
        ui.painter().text(
            Pos2::new(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut,
            FontId::new(10.0, family_regular()),
            Color32::from_rgb(117, 117, 117),
        );
    }
    let clicked = enabled && response.clicked();
    if pressed {
        press_feedback(ui, rect, 6, &response);
    }
    let _ = response.on_hover_cursor(if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::Default
    });
    clicked
}

fn popover_shield(session: &crate::session::NoteSession) -> (Icon, Color32) {
    if session.trust.effective == TrustState::Trusted {
        (Icon::ShieldCheck, TEXT)
    } else if session.trust.declared == TrustState::Trusted
        || matches!(
            session.freshness,
            FreshnessStatus::ReviewDue | FreshnessStatus::Expired
        )
    {
        (Icon::ShieldExclaim, TEXT_SOFT)
    } else {
        (Icon::ShieldPlus, TEXT_SOFT)
    }
}

fn field_line(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.set_min_width(310.0);
        ui.label(RichText::new(label).size(11.0).color(FAINT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            ui.add(egui::Label::new(RichText::new(value).size(11.5).color(TEXT_SOFT)).wrap());
        });
    });
}

fn policy_label(policy: Option<ReviewPolicy>) -> &'static str {
    match policy {
        None => "使用 vault 默认策略",
        Some(ReviewPolicy::Fast) => "fast",
        Some(ReviewPolicy::Normal) => "normal",
        Some(ReviewPolicy::Slow) => "slow",
        Some(ReviewPolicy::None) => "none（不安排复核）",
    }
}

fn status_text(status: NoteStatus) -> &'static str {
    match status {
        NoteStatus::Active => "active · 活跃",
        NoteStatus::Deprecated => "deprecated · 弃用",
        NoteStatus::Archived => "archived · 归档",
    }
}

fn info_field(ui: &mut egui::Ui, label: &str, hint: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(label).size(11.5).color(TEXT_SOFT));
    add(ui);
    if !hint.is_empty() {
        ui.label(RichText::new(hint).size(10.5).color(FAINT));
    }
    ui.add_space(3.0);
}
