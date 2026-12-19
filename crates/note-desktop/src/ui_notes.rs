//! Center panel for the note view: editor toolbar, conflict panel, reading
//! preview / block editing / whole-body Markdown source mode, and embed cards.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Vec2,
};
use note_core::links::ResolvedLink;
use note_core::model::{FreshnessStatus, TrustState};

use crate::app::{NoteApp, PendingConfirm, View};
use crate::diff::{DiffOp, diff_stats, line_diff};
use crate::editor::EditorMode;
use crate::embed::{EmbedNode, EmbedResolver};
use crate::markdown_blocks::{
    Block, BlockKind, ColumnAlign, OrderedItem, TableBlock, TaskItem, trailing_block_id,
};
use crate::metadata_form::{
    freshness_detail, lease_banner_text, trust_state_label, verification_label,
};
use crate::session::{ConflictChoice, ConflictInfo};
use crate::ui_icons::Icon;
use crate::ui_rich::{RichStyle, rich_inline};
use crate::ui_theme::{
    FAINT as T_FAINT, HAIRLINE as T_HAIRLINE, MUTED as T_MUTED, SOFT_ERR_BG as T_SOFT_ERR_BG,
    SOFT_WARN_BG as T_SOFT_WARN_BG, TEXT as T_TEXT, TEXT_SOFT as T_SOFT, family_bold,
    family_medium, family_regular,
};
use crate::ui_widgets::{
    ACCENT, ACCENT_DARK, CARD_BG, ERR_COLOR, EmbedCardAction, InlineClick, MUTED, OK_COLOR,
    SOFT_ACCENT_BG, SOFT_ERR_BG, SOFT_WARN_BG, WARN_COLOR, badge, banner, inline_ui, muted,
    render_embed_card, section_heading,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockEditOutcome {
    Done,
    Revert,
}

impl NoteApp {
    pub fn switch_editor_mode(&mut self, mode: EditorMode) {
        if let Some(session) = &mut self.session {
            session.buffer.set_mode(mode);
        }
        self.editing_block = None;
        self.highlight_block = None;
    }

    /// Toolbar "重新加载": clean notes reload immediately; when there are
    /// unsaved edits, drafts or a pending conflict this opens the in-app
    /// Save / Discard / Cancel confirmation instead of dropping edits.
    pub fn request_reload_current(&mut self) {
        if self.any_dirty() || self.session.as_ref().is_some_and(|s| s.conflict.is_some()) {
            self.open_confirm(PendingConfirm::Reload);
        } else {
            let _ = self.reload_current_from_disk();
        }
    }

    /// Actually reload the current note from disk, discarding local edits.
    /// Dirty/conflicted callers must obtain explicit confirmation first (the
    /// toolbar opens the Reload confirmation dialog; conflict choices are
    /// already explicit). Only clean reloads and confirmations call this.
    /// Returns `Err` without discarding the session/buffer when the disk read
    /// fails (all fields are only replaced after a successful read).
    pub(crate) fn reload_current_from_disk(&mut self) -> Result<(), String> {
        self.pending_confirm = None;
        self.pending_confirm_error = None;
        let note = self.note();
        let result = match self.session.as_mut() {
            Some(session) => session.reload_from_disk(&note),
            None => return Err("当前没有打开的笔记".to_string()),
        };
        match result {
            Ok(()) => {
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
                self.metadata_error = None;
                self.verify_error = None;
                self.trust_error = None;
                self.editing_block = None;
                self.conflict_show_diff = false;
                self.conflict_error = None;
                if let Some(session) = &self.session {
                    self.move_ui.new_path = session.path.clone();
                }
                self.set_status("已从磁盘重新加载当前笔记（未保存的本地修改已丢弃）");
                self.refresh_all();
                Ok(())
            }
            Err(err) => {
                self.set_status(format!("重新加载失败：{err}"));
                Err(err)
            }
        }
    }

    pub(crate) fn resolve_embed_for(&self, source_path: &str, raw: &str) -> EmbedNode {
        let graph = self.link_graph.clone().unwrap_or_default();
        let note = self.note();
        let loader = |path: &str| note.read_by_path(path).ok().map(|read| read.body);
        let resolver = EmbedResolver::new(&graph, &loader);
        resolver.expand(source_path, raw)
    }

    // ------------------------------------------------------------------
    // Redesigned paper: 44 px editor bar, centered 720 px reading column,
    // fixed reading footer and the honest status notices.
    // ------------------------------------------------------------------
    pub(crate) fn render_paper_area(&mut self, ui: &mut egui::Ui, paper_rect: Rect) {
        let Some(session) = self.session.clone() else {
            self.render_blank_page(ui, paper_rect);
            return;
        };
        if self.workspace.is_active_empty() {
            self.render_blank_page(ui, paper_rect);
            return;
        }
        let mode = session.buffer.mode();
        let is_read = mode == EditorMode::Preview;
        let top = paper_rect.top() + 8.0;
        let right = paper_rect.right() - 10.0;
        let more_rect = Rect::from_min_size(Pos2::new(right - 28.0, top), Vec2::splat(28.0));
        let mut action_right = more_rect.left() - 8.0;
        let mut verify_rect: Option<Rect> = None;
        let mut context_rect: Option<Rect> = None;
        if is_read {
            let cr = Rect::from_min_size(Pos2::new(action_right - 28.0, top), Vec2::splat(28.0));
            context_rect = Some(cr);
            action_right = cr.left() - 5.0;
            let vr = Rect::from_min_size(Pos2::new(action_right - 28.0, top), Vec2::splat(28.0));
            verify_rect = Some(vr);
            action_right = vr.left() - 5.0;
        }
        let mode_w = 124.0;
        let switch_rect = Rect::from_min_size(
            Pos2::new((action_right - mode_w).max(paper_rect.left() + 250.0), top),
            Vec2::new(mode_w, 32.0),
        );
        let btn_y = switch_rect.top() + 2.0;
        let btn_w = (mode_w - 5.0) * 0.5;
        let edit_rect = Rect::from_min_size(
            Pos2::new(switch_rect.left() + 2.0, btn_y),
            Vec2::new(btn_w, 28.0),
        );
        let read_rect = Rect::from_min_size(
            Pos2::new(edit_rect.right() + 1.0, btn_y),
            Vec2::new(btn_w, 28.0),
        );
        let edit_active = !is_read;
        let read_active = is_read;
        ui.painter().rect_filled(
            switch_rect,
            CornerRadius::same(8),
            Color32::from_rgb(18, 18, 18),
        );
        paint_mode_button(ui, edit_rect, Icon::Edit, "编辑", edit_active);
        paint_mode_button(ui, read_rect, Icon::Eye, "阅读", read_active);
        if mode == EditorMode::Source {
            ui.painter().text(
                Pos2::new(switch_rect.left() - 10.0, switch_rect.center().y),
                Align2::RIGHT_CENTER,
                "源码",
                FontId::new(11.0, family_regular()),
                T_FAINT,
            );
        }
        let edit_resp = ui.interact(
            edit_rect,
            egui::Id::unique("paper_mode_edit"),
            Sense::click(),
        );
        let read_resp = ui.interact(
            read_rect,
            egui::Id::unique("paper_mode_read"),
            Sense::click(),
        );
        let edit_clicked = edit_resp.clicked();
        let read_clicked = read_resp.clicked();
        let edit_pressed = edit_resp.is_pointer_button_down_on();
        let read_pressed = read_resp.is_pointer_button_down_on();
        if edit_pressed {
            crate::ui_theme::press_feedback(ui, edit_rect, 6, &edit_resp);
        }
        if read_pressed {
            crate::ui_theme::press_feedback(ui, read_rect, 6, &read_resp);
        }
        let _ = edit_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let _ = read_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let mut switch_to: Option<EditorMode> = None;
        if edit_clicked && mode != EditorMode::Wysiwyg {
            switch_to = Some(EditorMode::Wysiwyg);
        }
        if read_clicked && mode != EditorMode::Preview {
            switch_to = Some(EditorMode::Preview);
        }

        // More button.
        let more_resp = ui.interact(more_rect, egui::Id::unique("paper_more"), Sense::click());
        let more_pressed = more_resp.is_pointer_button_down_on();
        if more_resp.hovered() || more_pressed || self.workspace.more_menu_open {
            ui.painter().rect_filled(
                more_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(255, 255, 255, if more_pressed { 34 } else { 20 }),
            );
        }
        Icon::More.paint(
            ui.painter(),
            Rect::from_center_size(more_rect.center(), Vec2::splat(16.0)),
            if more_resp.hovered() || more_pressed || self.workspace.more_menu_open {
                T_TEXT
            } else {
                T_MUTED
            },
            1.6,
        );
        let more_clicked = more_resp.clicked();
        if more_pressed {
            crate::ui_theme::press_feedback(ui, more_rect, 6, &more_resp);
        }
        let _ = more_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("更多：笔记信息与时效、核实与信任、导出、移动、删除等");
        self.workspace.more_button_rect = Some([
            more_rect.left(),
            more_rect.top(),
            more_rect.right(),
            more_rect.bottom(),
        ]);
        if more_clicked {
            self.workspace.more_menu_open = !self.workspace.more_menu_open;
            self.workspace.verify_popover_open = false;
            self.workspace.filter_popup_open = false;
            self.workspace.ai_access_open = false;
        }

        // Reading-only verification and context buttons.
        if let Some(vr) = verify_rect {
            let (icon, color) = verification_icon_and_color(&session);
            let vr_resp = ui.interact(vr, egui::Id::unique("paper_verify"), Sense::click());
            let vr_pressed = vr_resp.is_pointer_button_down_on();
            if vr_resp.hovered() || vr_pressed || self.workspace.verify_popover_open {
                ui.painter().rect_filled(
                    vr,
                    CornerRadius::same(6),
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        if vr_pressed { 30 } else { 15 },
                    ),
                );
            }
            icon.paint(
                ui.painter(),
                Rect::from_center_size(vr.center(), Vec2::splat(16.0)),
                if vr_resp.hovered() || vr_pressed || self.workspace.verify_popover_open {
                    T_TEXT
                } else {
                    color
                },
                1.35,
            );
            let verify_tip = match icon {
                Icon::ShieldCheck => "已核实 · 可信（点击查看核实与信任）",
                Icon::ShieldExclaim => "待重新评审（点击查看核实与信任）",
                _ => "未核实（点击查看核实与信任）",
            };
            let clicked = vr_resp.clicked();
            if vr_pressed {
                crate::ui_theme::press_feedback(ui, vr, 6, &vr_resp);
            }
            let _ = vr_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(verify_tip);
            self.workspace.verify_button_rect =
                Some([vr.left(), vr.top(), vr.right(), vr.bottom()]);
            if clicked {
                self.workspace.verify_popover_open = !self.workspace.verify_popover_open;
                self.workspace.more_menu_open = false;
                self.workspace.filter_popup_open = false;
                self.workspace.ai_access_open = false;
            }
        }
        if let Some(cr) = context_rect {
            let cr_resp = ui.interact(cr, egui::Id::unique("paper_context_toggle"), Sense::click());
            let cr_pressed = cr_resp.is_pointer_button_down_on();
            if cr_resp.hovered() || cr_pressed || self.workspace.context_visible {
                ui.painter().rect_filled(
                    cr,
                    CornerRadius::same(6),
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        if cr_pressed {
                            30
                        } else if self.workspace.context_visible {
                            16
                        } else if cr_resp.hovered() {
                            12
                        } else {
                            0
                        },
                    ),
                );
            }
            Icon::PanelRight.paint(
                ui.painter(),
                Rect::from_center_size(cr.center(), Vec2::splat(16.0)),
                if cr_pressed || self.workspace.context_visible {
                    T_SOFT
                } else {
                    T_MUTED
                },
                1.5,
            );
            let clicked = cr_resp.clicked();
            if cr_pressed {
                crate::ui_theme::press_feedback(ui, cr, 6, &cr_resp);
            }
            let tip = if self.workspace.context_visible {
                "隐藏脉络面板"
            } else {
                "显示脉络面板"
            };
            let _ = cr_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip);
            if clicked {
                self.workspace.context_visible = !self.workspace.context_visible;
                self.workspace.verify_popover_open = false;
            }
        }

        // Reading kicker: tag chip + updated time at the left of the bar.
        if is_read {
            let tag = session
                .metadata
                .as_ref()
                .and_then(|meta| meta.tags.first().cloned())
                .unwrap_or_else(|| {
                    crate::metadata_form::kind_label(
                        session
                            .metadata
                            .as_ref()
                            .map(|meta| meta.kind)
                            .unwrap_or(note_core::model::NoteKind::Knowledge),
                    )
                    .to_string()
                });
            let tag = crate::ui_theme::fit_text(ui, &tag, 11.0, family_regular(), 120.0);
            let tw = ui
                .painter()
                .layout_no_wrap(tag.clone(), FontId::new(11.0, family_regular()), T_TEXT)
                .size()
                .x;
            let chip = Rect::from_min_size(
                Pos2::new(paper_rect.left() + 16.0, top + 1.0),
                Vec2::new(tw + 30.0, 22.0),
            );
            ui.painter().rect_filled(
                chip,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(255, 255, 255, 17),
            );
            ui.painter().circle_filled(
                Pos2::new(chip.left() + 11.0, chip.center().y),
                2.0,
                Color32::from_rgb(217, 217, 217),
            );
            ui.painter().text(
                Pos2::new(chip.left() + 18.0, chip.center().y),
                Align2::LEFT_CENTER,
                tag,
                FontId::new(11.0, family_regular()),
                T_SOFT,
            );
            ui.painter().text(
                Pos2::new(chip.right() + 9.0, chip.center().y),
                Align2::LEFT_CENTER,
                format_updated_label(&session),
                FontId::new(11.0, family_regular()),
                T_FAINT,
            );
        }
        if let Some(target) = switch_to {
            self.switch_editor_mode(target);
            self.workspace.more_menu_open = false;
            self.workspace.verify_popover_open = false;
            ui.ctx().request_repaint();
            return;
        }

        let footer_h = 36.0;
        let content_top = paper_rect.top() + 44.0;
        let content_bottom = if is_read {
            paper_rect.bottom() - footer_h
        } else {
            paper_rect.bottom() - 2.0
        };
        let scroll_rect = Rect::from_min_max(
            Pos2::new(paper_rect.left(), content_top),
            Pos2::new(paper_rect.right(), content_bottom),
        );
        let interactive = mode == EditorMode::Wysiwyg;
        let source_path = session.path.clone();
        let outbound = self.outbound.clone();
        let blocks = session.buffer.doc().blocks.clone();
        let mut pending_inline: Option<InlineClick> = None;
        let mut pending_edit: Option<usize> = None;
        let mut pending_toggle: Option<(usize, usize)> = None;
        let mut pending_embed_open: Option<(String, Option<String>)> = None;
        let mut scroll_to_heading = self.workspace.scroll_to_heading.take();

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("paper_scroll_scope")
                .max_rect(scroll_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("paper_document_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| {
                        let view_w = ui.available_width().max(120.0);
                        let col_w = 720.0_f32.min(view_w - 64.0).max(220.0);
                        let pad = ((view_w - col_w) * 0.5).max(0.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add_space(pad);
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                ui.set_max_width(col_w);
                                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                                ui.add_space(16.0);
                                self.render_document_notices(ui, &session);
                                if self.session.is_none() {
                                    return;
                                }

                                // Editable title in edit mode, plain heading in read.
                                if is_read {
                                    ui.add(
                                        egui::Label::new(RichText::new(&session.title)
                                            .size(26.0)
                                            .family(family_bold())
                                            .color(Color32::from_rgb(242, 242, 242)))
                                        .wrap(),
                                    );
                                } else {
                                    if self.metadata_form.is_none() {
                                        self.metadata_form = session.metadata_form();
                                    }
                                    if let Some(form) = self.metadata_form.as_mut() {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut form.title)
                                                .frame(egui::Frame::NONE)
                                                .margin(egui::Margin::ZERO)
                                                .font(FontId::new(26.0, family_bold()))
                                                .text_color(Color32::from_rgb(242, 242, 242))
                                                .desired_width(col_w)
                                                .hint_text(
                                                    RichText::new("未命名笔记")
                                                        .size(26.0)
                                                        .family(family_bold())
                                                        .color(T_FAINT),
                                                ),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(&session.title)
                                                .size(26.0)
                                                .family(family_bold())
                                                .color(Color32::from_rgb(242, 242, 242)),
                                        );
                                    }
                                }
                                ui.add_space(8.0);
                                let (rule_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(col_w, 1.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    rule_rect,
                                    0.0,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 19),
                                );
                                ui.add_space(18.0);

                                if mode == EditorMode::Source {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new("Markdown 源码模式 · 整篇正文原样编辑，不含 frontmatter")
                                                .size(11.0)
                                                .color(T_FAINT),
                                        )
                                        .wrap(),
                                    );
                                    ui.add_space(6.0);
                                    if let Some(live) = self.session.as_mut() {
                                        let source = live.buffer.source_text_mut();
                                        ui.add(
                                            egui::TextEdit::multiline(source)
                                                .code_editor()
                                                .desired_rows(28)
                                                .desired_width(col_w)
                                                .hint_text("正文 Markdown 源码"),
                                        );
                                    }
                                } else if mode == EditorMode::Wysiwyg {
                                    // Live rich Markdown editing: one continuous
                                    // surface with no per-block chrome.
                                    self.render_live_markdown_editor(ui, col_w);
                                } else {
                                    let mut heading_counter = 0usize;
                                    for (index, block) in blocks.iter().enumerate() {
                                        if matches!(block.kind, BlockKind::Blank) {
                                            ui.add_space(10.0);
                                            continue;
                                        }
                                        let heading_index = if matches!(
                                            block.kind,
                                            BlockKind::Heading { .. }
                                        ) {
                                            let h = heading_counter;
                                            heading_counter += 1;
                                            Some(h)
                                        } else {
                                            None
                                        };
                                        if interactive && self.editing_block == Some(index) {
                                            self.render_block_edit_frame(ui, index, block);
                                            continue;
                                        }
                                        let block_highlight = self.block_is_highlighted(block);
                                        let inner = ui.scope(|ui| {
                                            if block_highlight {
                                                egui::Frame::NONE
                                                    .fill(crate::ui_theme::SOFT_ACCENT_BG)
                                                    .corner_radius(CornerRadius::same(6))
                                                    .inner_margin(egui::Margin::symmetric(7, 4))
                                                    .show(ui, |ui| {
                                                        self.render_block_display_rich(
                                                            ui,
                                                            block,
                                                            &outbound,
                                                            interactive,
                                                            index,
                                                            &source_path,
                                                            &mut pending_embed_open,
                                                            &mut pending_toggle,
                                                        )
                                                    })
                                                    .inner
                                            } else {
                                                self.render_block_display_rich(
                                                    ui,
                                                    block,
                                                    &outbound,
                                                    interactive,
                                                    index,
                                                    &source_path,
                                                    &mut pending_embed_open,
                                                    &mut pending_toggle,
                                                )
                                            }
                                        });
                                        let _ = inner.response;
                                        if let Some(click) = inner.inner {
                                            pending_inline = Some(click);
                                        }
                                        let block_rect = inner.response.rect;
                                        if interactive {
                                            // Quiet gutter pencil appears only on hover.
                                            let pointer = ui.ctx().pointer_hover_pos();
                                            let hovered = pointer.is_some_and(|pos| {
                                                block_rect.expand2(Vec2::new(8.0, 2.0)).contains(pos)
                                            });
                                            let edit_rect = Rect::from_min_size(
                                                Pos2::new(
                                                    ui.max_rect().right() + 6.0,
                                                    block_rect.top() + 2.0,
                                                ),
                                                Vec2::splat(24.0),
                                            );
                                            let er = ui.interact(
                                                edit_rect,
                                                egui::Id::unique(("block_edit_gutter", index)),
                                                Sense::click(),
                                            );
                                            if hovered || er.hovered() {
                                                if er.hovered() {
                                                    ui.painter().rect_filled(
                                                        edit_rect,
                                                        CornerRadius::same(6),
                                                        Color32::from_rgba_unmultiplied(
                                                            255, 255, 255, 20,
                                                        ),
                                                    );
                                                }
                                                Icon::Edit.paint(
                                                    ui.painter(),
                                                    Rect::from_center_size(
                                                        edit_rect.center(),
                                                        Vec2::splat(13.0),
                                                    ),
                                                    if er.hovered() { T_TEXT } else { T_MUTED },
                                                    1.45,
                                                );
                                            }
                                            if er.clicked() {
                                                pending_edit = Some(index);
                                            }
                                            if let Some(pos) = pointer
                                                && block_rect.contains(pos)
                                                && ui.input(|input| {
                                                    input.pointer.button_double_clicked(
                                                        egui::PointerButton::Primary,
                                                    )
                                                })
                                            {
                                                pending_edit = Some(index);
                                            }
                                        }
                                        if let Some(wanted) = scroll_to_heading
                                            && heading_index == Some(wanted)
                                        {
                                            ui.scroll_to_rect(block_rect, Some(egui::Align::TOP));
                                            scroll_to_heading = None;
                                        }
                                    }
                                }
                                ui.add_space(if is_read { 22.0 } else { 28.0 });
                            });
                        });
                    });
            },
        );
        self.workspace.scroll_to_heading = scroll_to_heading;

        // Apply interactions after the scroll area so borrows do not overlap.
        if let Some((path, block_id)) = pending_embed_open {
            if let Some(id) = self
                .workspace
                .tabs
                .iter()
                .find(|tab| matches!(&tab.kind, crate::ui_workspace::TabKind::Note { path: p } if p == &path))
                .map(|tab| tab.id)
            {
                self.workspace_activate_tab(id);
            } else {
                self.workspace_open_note_path(&path, "");
            }
            self.highlight_block = block_id;
        }
        if let Some(click) = pending_inline {
            self.handle_inline_click(click);
        }
        if let Some((block_index, item_index)) = pending_toggle
            && let Some(live) = self.session.as_mut()
        {
            live.buffer.toggle_task(block_index, item_index);
        }
        if let Some(index) = pending_edit {
            self.editing_block = Some(index);
        }

        if is_read && self.session.is_some() {
            let any_dirty = self.any_dirty();
            let empty_title = self
                .metadata_form
                .as_ref()
                .is_some_and(|form| form.title.trim().is_empty());
            let status = if any_dirty {
                if empty_title {
                    "填写标题后自动保存"
                } else if self.auto_save_due.is_some() {
                    "正在自动保存…"
                } else {
                    "有未保存修改 · Ctrl+S 立即保存"
                }
            } else {
                "已保存到本地"
            };
            let foot_y = paper_rect.bottom() - 18.0;
            let dot = Pos2::new(paper_rect.left() + 18.5, foot_y);
            if any_dirty {
                ui.painter().circle_filled(
                    dot,
                    3.3,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                );
            }
            ui.painter().circle_filled(
                dot,
                2.5,
                if any_dirty {
                    Color32::from_rgb(216, 216, 216)
                } else {
                    Color32::from_rgb(173, 173, 173)
                },
            );
            ui.painter().text(
                Pos2::new(dot.x + 9.0, foot_y),
                Align2::LEFT_CENTER,
                status,
                FontId::new(11.0, family_regular()),
                T_FAINT,
            );
            let (count, minutes) = word_stats(&session.buffer.body());
            let meta_text = format!("{count} 字 · 约 {minutes} 分钟");
            ui.painter().text(
                Pos2::new(paper_rect.right() - 16.0, foot_y),
                Align2::RIGHT_CENTER,
                meta_text,
                FontId::new(11.0, family_regular()),
                T_FAINT,
            );
        }
    }

    fn render_document_notices(
        &mut self,
        ui: &mut egui::Ui,
        session: &crate::session::NoteSession,
    ) {
        if session.external_deleted {
            egui::Frame::NONE
                .fill(T_SOFT_ERR_BG)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "磁盘上的笔记文件已被删除或移走；本地缓冲区保留用于查看，但保存会失败。如外部文件恢复，会自动重新加载。",
                            )
                            .size(12.5)
                            .color(T_SOFT),
                        )
                        .wrap(),
                    );
                    if ui.add(egui::Button::new("关闭此笔记（不保存）").frame(false)).clicked() {
                        self.close_session();
                    }
                });
            ui.add_space(8.0);
        }
        if let Some(info) = session.conflict.clone() {
            if let Some(choice) = self.render_conflict_panel(ui, &info, session) {
                self.resolve_conflict(choice);
            }
            ui.add_space(8.0);
        }
        if let Some(lease) = &session.lease {
            let mut takeover = false;
            egui::Frame::NONE
                .fill(T_SOFT_WARN_BG)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(lease_banner_text(lease))
                                    .size(12.0)
                                    .color(T_SOFT),
                            )
                            .wrap(),
                        );
                        if ui
                            .add(egui::Button::new("接管并继续编辑").frame(false))
                            .clicked()
                        {
                            takeover = true;
                        }
                    });
                });
            ui.add_space(8.0);
            if takeover {
                self.take_over_lease();
            }
        }
        if session.unmanaged {
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "未纳管笔记：原始 Markdown 按原文保留；可在“更多”中纳管，或先另存副本。",
                    )
                    .size(11.5)
                    .color(T_MUTED),
                )
                .wrap(),
            );
            ui.add_space(8.0);
        }
        // Non-fatal warnings stay available in the note's data model and
        // verification/trust surfaces; the clean paper itself follows the
        // design's quiet reading column instead of showing debug disclosures.
    }

    fn render_blank_page(&mut self, ui: &mut egui::Ui, paper_rect: Rect) {
        let cx = paper_rect.center().x;
        let cy = paper_rect.center().y;
        let mark_center = Pos2::new(cx, cy - 126.0);
        let mark = Rect::from_center_size(mark_center, Vec2::splat(52.0));
        ui.painter().rect_filled(
            mark,
            CornerRadius::same(14),
            Color32::from_rgba_unmultiplied(255, 255, 255, 14),
        );
        Icon::FilePlus.paint(
            ui.painter(),
            Rect::from_center_size(mark.center(), Vec2::splat(23.0)),
            T_SOFT,
            1.5,
        );
        ui.painter().text(
            Pos2::new(cx, cy - 78.0),
            Align2::CENTER_CENTER,
            "从一张空白的纸开始",
            FontId::new(17.0, family_medium()),
            T_TEXT,
        );
        ui.painter().text(
            Pos2::new(cx, cy - 48.0),
            Align2::CENTER_CENTER,
            "这里还没有内容。写下一条新的笔记，或从书库打开一篇。",
            FontId::new(13.0, family_regular()),
            T_MUTED,
        );
        let primary = Rect::from_center_size(Pos2::new(cx, cy + 6.0), Vec2::new(142.0, 44.0));
        let primary_resp = ui.interact(primary, egui::Id::unique("blank_new_note"), Sense::click());
        let primary_hovered = primary_resp.hovered();
        let primary_pressed = primary_resp.is_pointer_button_down_on();
        ui.painter().rect_filled(
            primary,
            CornerRadius::same(10),
            if primary_pressed {
                Color32::from_rgb(204, 204, 204)
            } else if primary_hovered {
                Color32::from_rgb(249, 249, 249)
            } else {
                Color32::from_rgb(236, 236, 236)
            },
        );
        Icon::FilePlus.paint(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(primary.left() + 35.0, primary.center().y),
                Vec2::splat(17.0),
            ),
            Color32::from_rgb(20, 20, 20),
            1.6,
        );
        ui.painter().text(
            Pos2::new(primary.left() + 59.0, primary.center().y),
            Align2::LEFT_CENTER,
            "新建笔记",
            FontId::new(14.0, family_medium()),
            Color32::from_rgb(20, 20, 20),
        );
        let new_clicked = primary_resp.clicked();
        if primary_pressed {
            crate::ui_theme::press_feedback(ui, primary, 10, &primary_resp);
        }
        let _ = primary_resp.on_hover_cursor(egui::CursorIcon::PointingHand);

        let graph_rect =
            Rect::from_center_size(Pos2::new(cx - 50.0, cy + 72.0), Vec2::new(94.0, 36.0));
        let notify_rect =
            Rect::from_center_size(Pos2::new(cx + 50.0, cy + 72.0), Vec2::new(94.0, 36.0));
        let gr = ui.interact(graph_rect, egui::Id::unique("blank_graph"), Sense::click());
        let nr = ui.interact(
            notify_rect,
            egui::Id::unique("blank_notify"),
            Sense::click(),
        );
        let gr_hovered = gr.hovered();
        let nr_hovered = nr.hovered();
        let gr_pressed = gr.is_pointer_button_down_on();
        let nr_pressed = nr.is_pointer_button_down_on();
        for (rect, icon, label, hovered) in [
            (graph_rect, Icon::Graph, "图谱", gr_hovered || gr_pressed),
            (notify_rect, Icon::Bell, "通知", nr_hovered || nr_pressed),
        ] {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(255, 255, 255, if hovered { 24 } else { 14 }),
            );
            let text_w = ui
                .painter()
                .layout_no_wrap(
                    label.to_string(),
                    FontId::new(13.0, family_regular()),
                    T_SOFT,
                )
                .size()
                .x;
            let group_w = 15.0 + 7.0 + text_w;
            let start = rect.center().x - group_w * 0.5;
            icon.paint(
                ui.painter(),
                Rect::from_center_size(Pos2::new(start + 7.5, rect.center().y), Vec2::splat(15.0)),
                if hovered { T_TEXT } else { T_SOFT },
                1.5,
            );
            ui.painter().text(
                Pos2::new(start + 22.0, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::new(13.0, family_regular()),
                if hovered { T_TEXT } else { T_SOFT },
            );
        }
        let graph_clicked = gr.clicked();
        let notify_clicked = nr.clicked();
        if gr_pressed {
            crate::ui_theme::press_feedback(ui, graph_rect, 8, &gr);
        }
        if nr_pressed {
            crate::ui_theme::press_feedback(ui, notify_rect, 8, &nr);
        }
        let _ = gr.on_hover_cursor(egui::CursorIcon::PointingHand);
        let _ = nr.on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter().text(
            Pos2::new(cx, cy + 130.0),
            Align2::CENTER_CENTER,
            "也可以从左侧笔记树打开已有笔记，或按 Ctrl+K 搜索",
            FontId::new(12.0, family_regular()),
            T_FAINT,
        );
        if new_clicked {
            self.open_new_note_dialog();
        } else if graph_clicked {
            self.workspace_open_graph_tab();
        } else if notify_clicked {
            self.open_overlay(View::Notifications);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_block_display_rich(
        &self,
        ui: &mut egui::Ui,
        block: &Block,
        outbound: &[ResolvedLink],
        interactive: bool,
        block_index: usize,
        source_path: &str,
        pending_embed_open: &mut Option<(String, Option<String>)>,
        pending_toggle: &mut Option<(usize, usize)>,
    ) -> Option<InlineClick> {
        let mut click: Option<InlineClick> = None;
        match &block.kind {
            BlockKind::Blank => {}
            BlockKind::Heading { level, text } => {
                let (visible, _id) = strip_trailing_block_id(text);
                let (size, before) = match level {
                    1 => (26.0, 12.0),
                    2 => (20.0, 14.0),
                    3 => (17.0, 10.0),
                    4 => (15.5, 8.0),
                    5 => (14.5, 6.0),
                    _ => (14.0, 4.0),
                };
                ui.add_space(before);
                click = rich_inline(ui, &visible, RichStyle::heading(size), outbound);
                if *level == 2 {
                    ui.add_space(7.0);
                    let (r, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(r, 0.0, T_HAIRLINE);
                    ui.add_space(9.0);
                } else {
                    ui.add_space(6.0);
                }
            }
            BlockKind::Paragraph { text } => {
                let (visible, _id) = strip_trailing_block_id(text);
                click = rich_inline(ui, &visible, RichStyle::body(14.0), outbound);
                ui.add_space(14.0);
            }
            BlockKind::UnorderedList { items } => {
                for item in items {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_space(item.indent.chars().count() as f32 * 16.0);
                        let (mark, _) =
                            ui.allocate_exact_size(Vec2::new(12.0, 24.0), Sense::hover());
                        ui.painter().circle_filled(
                            Pos2::new(mark.left() + 6.0, mark.top() + 12.0),
                            2.0,
                            T_MUTED,
                        );
                        if let Some(c) = rich_inline(
                            ui,
                            &item.text,
                            RichStyle {
                                line_height: 24.0 / 14.0,
                                ..RichStyle::body(14.0)
                            },
                            outbound,
                        ) {
                            click = Some(c);
                        }
                    });
                    ui.add_space(2.0);
                }
                ui.add_space(10.0);
            }
            BlockKind::OrderedList { items } => {
                for item in items {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_space(item.indent.chars().count() as f32 * 16.0);
                        let (mark, _) =
                            ui.allocate_exact_size(Vec2::new(20.0, 24.0), Sense::hover());
                        ui.painter().text(
                            Pos2::new(mark.right() - 3.0, mark.top() + 12.0),
                            Align2::RIGHT_CENTER,
                            format!("{}{}", item.number, item.delimiter),
                            FontId::new(13.0, family_regular()),
                            T_MUTED,
                        );
                        if let Some(c) = rich_inline(
                            ui,
                            &item.text,
                            RichStyle {
                                line_height: 24.0 / 14.0,
                                ..RichStyle::body(14.0)
                            },
                            outbound,
                        ) {
                            click = Some(c);
                        }
                    });
                    ui.add_space(2.0);
                }
                ui.add_space(10.0);
            }
            BlockKind::TaskList { items } => {
                for (item_index, item) in items.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.add_space(item.indent.chars().count() as f32 * 16.0);
                        let (box_rect, resp) = ui.allocate_exact_size(
                            Vec2::splat(24.0),
                            if interactive {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        let visual = Rect::from_center_size(box_rect.center(), Vec2::splat(16.0));
                        if item.checked {
                            ui.painter().rect_filled(
                                visual,
                                CornerRadius::same(4),
                                Color32::from_rgb(238, 238, 238),
                            );
                            Icon::CheckBold.paint(
                                ui.painter(),
                                Rect::from_center_size(visual.center(), Vec2::splat(12.0)),
                                Color32::from_rgb(22, 22, 22),
                                2.0,
                            );
                        } else {
                            ui.painter().rect_stroke(
                                visual,
                                CornerRadius::same(4),
                                egui::Stroke::new(
                                    1.5,
                                    if interactive && resp.hovered() {
                                        Color32::from_rgb(167, 167, 167)
                                    } else {
                                        Color32::from_rgb(111, 111, 111)
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if interactive && resp.clicked() {
                            *pending_toggle = Some((block_index, item_index));
                        }
                        if interactive {
                            let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                        if let Some(c) =
                            rich_inline(ui, &item.text, RichStyle::task(item.checked), outbound)
                        {
                            click = Some(c);
                        }
                    });
                    ui.add_space(2.0);
                }
                ui.add_space(12.0);
            }
            BlockKind::CodeFence { info, code, .. } => {
                ui.add_space(4.0);
                if !info.trim().is_empty() {
                    ui.add(egui::Label::new(
                        RichText::new(info.trim()).size(11.0).color(T_FAINT),
                    ));
                    ui.add_space(4.0);
                }
                egui::Frame::NONE
                    .fill(Color32::from_rgb(20, 20, 20))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(if code.is_empty() { " " } else { code.as_str() })
                                    .monospace()
                                    .size(12.5)
                                    .color(T_SOFT),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(14.0);
            }
            BlockKind::Quote { lines } => {
                ui.add_space(2.0);
                let inner = egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 0,
                        top: 2,
                        bottom: 2,
                    })
                    .show(ui, |ui| {
                        for line in lines {
                            if let Some(c) = rich_inline(ui, line, RichStyle::quote(14.0), outbound)
                            {
                                click = Some(c);
                            }
                        }
                    });
                let rect = inner.response.rect;
                if rect.height() > 4.0 {
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            Pos2::new(rect.left(), rect.top() + 2.0),
                            Pos2::new(rect.left() + 3.0, rect.bottom() - 2.0),
                        ),
                        CornerRadius::same(1),
                        Color32::from_rgb(74, 74, 74),
                    );
                }
                ui.add_space(14.0);
            }
            BlockKind::Table(table) => {
                egui::ScrollArea::horizontal()
                    .id_salt(("table_display_rich", block_index))
                    .show(ui, |ui| {
                        egui::Grid::new(("table_grid_rich", block_index))
                            .striped(true)
                            .spacing([18.0, 8.0])
                            .show(ui, |ui| {
                                for (col, cell) in table.header.iter().enumerate() {
                                    let align = table
                                        .alignments
                                        .get(col)
                                        .copied()
                                        .unwrap_or(ColumnAlign::Default);
                                    table_cell_label(ui, cell, true, align);
                                }
                                ui.end_row();
                                for row in &table.rows {
                                    for (col, cell) in row.iter().enumerate() {
                                        let align = table
                                            .alignments
                                            .get(col)
                                            .copied()
                                            .unwrap_or(ColumnAlign::Default);
                                        table_cell_label(ui, cell, false, align);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(12.0);
            }
            BlockKind::Html { text } => {
                ui.add_space(2.0);
                ui.add(egui::Label::new(
                    RichText::new("原始 HTML · 按文本保留，不执行")
                        .size(10.5)
                        .color(T_FAINT),
                ));
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 12))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).monospace().size(12.0).color(T_SOFT),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(12.0);
            }
            BlockKind::IndentedCode { text } => {
                ui.add_space(2.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgb(20, 20, 20))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).monospace().size(12.0).color(T_SOFT),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(12.0);
            }
            BlockKind::ThematicBreak => {
                ui.add_space(14.0);
                let (r, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, T_HAIRLINE);
                ui.add_space(14.0);
            }
            BlockKind::Embed { raw } => {
                let node = self.resolve_embed_for(source_path, raw);
                ui.add(egui::Label::new(
                    RichText::new(raw.as_str())
                        .monospace()
                        .size(10.5)
                        .color(T_FAINT),
                ));
                if let Some(EmbedCardAction::OpenSource { path, block_id }) =
                    render_embed_card(ui, &node, 0)
                {
                    *pending_embed_open = Some((path, block_id));
                }
                ui.add_space(10.0);
            }
        }
        click
    }

    fn render_conflict_panel(
        &mut self,
        ui: &mut egui::Ui,
        info: &ConflictInfo,
        session: &crate::session::NoteSession,
    ) -> Option<ConflictChoice> {
        let mut choice: Option<ConflictChoice> = None;
        egui::Frame::NONE
            .fill(SOFT_ERR_BG)
            .stroke(egui::Stroke::new(1.0, ERR_COLOR))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        match info.kind {
                            crate::session::ConflictKind::SaveRejected => "保存冲突（REVISION_CONFLICT）",
                            crate::session::ConflictKind::ExternalChanged => "外部修改（本地有未保存内容）",
                        },
                        ERR_COLOR,
                    );
                    ui.label(
                        RichText::new(format!(
                            "基础 revision {} · 磁盘 revision {}",
                            crate::ui_right::short_revision(&session.revision),
                            crate::ui_right::short_revision(&info.disk_revision)
                        ))
                        .size(11.5)
                        .color(MUTED),
                    );
                });
                ui.add(
                    egui::Label::new(RichText::new(&info.message).size(13.0).color(ERR_COLOR))
                        .wrap(),
                );
                muted(
                    ui,
                    "本地缓冲区不会被自动替换，也不会静默覆盖磁盘；请明确选择：",
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("重新加载（丢弃本地修改）")
                        .on_hover_text("加载磁盘当前版本，丢弃本地未保存修改")
                        .clicked()
                    {
                        choice = Some(ConflictChoice::Reload);
                    }
                    if ui
                        .button(if self.conflict_show_diff {
                            "收起差异"
                        } else {
                            "查看差异"
                        })
                        .clicked()
                    {
                        self.conflict_show_diff = !self.conflict_show_diff;
                    }
                    if ui
                        .button("保留我的副本（另存为新笔记）")
                        .on_hover_text("把本地版本创建为一篇新笔记（标题带“冲突副本”），原笔记从磁盘重新加载；不覆盖原文件")
                        .clicked()
                    {
                        choice = Some(ConflictChoice::KeepMineAsCopy);
                    }
                    if ui
                        .button("取消")
                        .on_hover_text("保留冲突状态与本地缓冲区；保存仍被保护")
                        .clicked()
                    {
                        choice = Some(ConflictChoice::Cancel);
                    }
                });
                if let Some(err) = &self.conflict_error {
                    banner(ui, err, SOFT_WARN_BG, ERR_COLOR);
                }
                if self.conflict_show_diff {
                    let local_now = self
                        .session
                        .as_ref()
                        .map(|s| s.buffer.body())
                        .unwrap_or_else(|| info.local_body.clone());
                    let diff = line_diff(&info.disk_body, &local_now);
                    let (deleted, inserted) = diff_stats(&diff);
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "行级差异：- 仅磁盘版本有（{} 行） / + 仅本地未保存版本有（{} 行） / 空格 = 相同",
                            deleted, inserted
                        ))
                        .size(12.0)
                        .strong(),
                    );
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(20, 20, 20))
                        .corner_radius(egui::CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("conflict_diff_scroll")
                                .max_height(240.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for line in &diff {
                                        let (prefix, color) = match line.op {
                                            DiffOp::Equal => ("  ", MUTED),
                                            DiffOp::Delete => ("- ", ERR_COLOR),
                                            DiffOp::Insert => ("+ ", OK_COLOR),
                                        };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("{prefix}{}", line.text))
                                                    .monospace()
                                                    .size(12.0)
                                                    .color(color),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });
                        });
                }
            });
        choice
    }

    #[allow(dead_code)]
    pub(crate) fn render_notes_center(&mut self, ui: &mut egui::Ui) {
        let Some(session) = self.session.clone() else {
            let mut new_clicked = false;
            ui.vertical_centered(|ui| {
                ui.add_space(70.0);
                ui.label(
                    RichText::new("选择左侧笔记开始阅读 / 编辑，或新建一篇笔记")
                        .size(18.0)
                        .strong()
                        .color(ACCENT_DARK),
                );
                ui.add_space(8.0);
                muted(
                    ui,
                    "纯 Rust 原生界面（eframe/egui）：块级所见即所得编辑 + Markdown 源码模式、反向链接、链接图谱、待处理评审、通知中心与后台设置。",
                );
                muted(
                    ui,
                    "安全边界：原始 HTML 仅按文本显示、不执行；远程图片不自动加载；外部链接仅在点击后经校验（仅 http/https）用系统浏览器打开；不执行笔记中的任何命令或脚本。",
                );
                ui.add_space(12.0);
                if ui.button("＋ 新建笔记").clicked() {
                    new_clicked = true;
                }
            });
            if new_clicked {
                self.open_new_note_dialog();
            }
            return;
        };
        let mode = session.buffer.mode();
        let dirty = self.any_dirty();
        let mut mode_to_switch: Option<EditorMode> = None;
        let mut save_clicked = false;
        let mut reload_clicked = false;
        let mut discard_clicked = false;
        let mut takeover_clicked = false;
        let mut close_clicked = false;
        let outbound = self.outbound.clone();
        let current_trust_color = if session.trust.effective == TrustState::Trusted {
            OK_COLOR
        } else {
            WARN_COLOR
        };

        // Toolbar.
        egui::Frame::NONE
            .fill(CARD_BG)
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&session.title).size(18.0).strong());
                    let fcolor = match session.freshness {
                        FreshnessStatus::Fresh => OK_COLOR,
                        FreshnessStatus::ReviewDue => WARN_COLOR,
                        FreshnessStatus::Unverified => MUTED,
                        FreshnessStatus::Expired => ERR_COLOR,
                        FreshnessStatus::Inactive => MUTED,
                    };
                    badge(
                        ui,
                        &freshness_detail(session.freshness, session.inactive_reason),
                        fcolor,
                    );
                    badge(ui, &trust_state_label(&session.trust), current_trust_color);
                    if session.unmanaged {
                        badge(ui, "未纳管", WARN_COLOR);
                    }
                    if dirty {
                        badge(ui, "未保存修改", WARN_COLOR);
                    }
                    if session.lease.is_some() {
                        badge(ui, "AI 正在编辑", WARN_COLOR);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("模式：").size(12.5).color(MUTED));
                    for option in [EditorMode::Preview, EditorMode::Wysiwyg, EditorMode::Source] {
                        if ui
                            .selectable_label(mode == option, option.label())
                            .on_hover_text(match option {
                                EditorMode::Preview => "只读阅读预览：带时效/信任/核实者横幅与只读嵌入",
                                EditorMode::Wysiwyg => "块级所见即所得：点击“编辑”进入块编辑；仅编辑过的块重新序列化",
                                EditorMode::Source => "Markdown 源码模式：整篇正文原样编辑",
                            })
                            .clicked()
                            && mode != option
                        {
                            mode_to_switch = Some(option);
                        }
                    }
                    ui.separator();
                    if ui
                        .button("保存")
                        .on_hover_text("保存正文与已改动的元数据字段；始终带 base revision；冲突时不会覆盖磁盘")
                        .clicked()
                    {
                        save_clicked = true;
                    }
                    if ui
                        .button("重新加载")
                        .on_hover_text("从磁盘重新加载；有未保存修改或未解决冲突时先弹出“保存并重新加载 / 放弃修改并重新加载 / 取消”确认")
                        .clicked()
                    {
                        reload_clicked = true;
                    }
                    if ui
                        .add_enabled(dirty, egui::Button::new("放弃修改"))
                        .on_hover_text("恢复为上次加载/保存的正文与元数据")
                        .clicked()
                    {
                        discard_clicked = true;
                    }
                    if ui
                        .button(if dirty {
                            "关闭笔记（不保存）"
                        } else {
                            "关闭笔记"
                        })
                        .on_hover_text("关闭当前笔记回到空状态；未保存的修改不会写入磁盘")
                        .clicked()
                    {
                        close_clicked = true;
                    }
                    if session.lease.is_some() && ui.button("接管 AI 租约").clicked() {
                        takeover_clicked = true;
                    }
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} · revision {} · {}",
                            session.path,
                            crate::ui_right::short_revision(&session.revision),
                            session.buffer.edited_blocks_summary()
                        ))
                        .size(11.5)
                        .color(MUTED),
                    )
                    .wrap(),
                );
            });
        if let Some(target_mode) = mode_to_switch {
            self.switch_editor_mode(target_mode);
            ui.ctx().request_repaint();
            return;
        }
        if save_clicked {
            self.save_body_and_metadata();
            ui.ctx().request_repaint();
            return;
        }
        if reload_clicked {
            // Never silently drop unsaved body/metadata drafts: dirty notes
            // open the in-app Save / Discard / Cancel confirmation first.
            self.request_reload_current();
            ui.ctx().request_repaint();
            return;
        }
        if discard_clicked {
            self.discard_unsaved_changes();
            ui.ctx().request_repaint();
            return;
        }
        if takeover_clicked {
            self.take_over_lease();
            ui.ctx().request_repaint();
            return;
        }
        if close_clicked {
            let was_dirty = dirty;
            self.close_session();
            self.set_status(if was_dirty {
                "已关闭当前笔记（未保存的修改未写入磁盘）"
            } else {
                "已关闭当前笔记"
            });
            ui.ctx().request_repaint();
            return;
        }
        ui.add_space(4.0);

        // External deletion banner.
        if session.external_deleted {
            let mut close = false;
            egui::Frame::NONE
                .fill(SOFT_ERR_BG)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "磁盘上的笔记文件已被删除或移走；本地缓冲区保留用于查看，但保存会失败。如外部文件恢复，会自动重新加载。",
                            )
                            .size(13.0)
                            .color(ERR_COLOR),
                        )
                        .wrap(),
                    );
                    if ui.button("关闭此笔记（不保存）").clicked() {
                        close = true;
                    }
                });
            if close {
                self.close_session();
                return;
            }
            ui.add_space(4.0);
        }

        // Conflict panel (primary handling location).
        if let Some(info) = session.conflict.clone() {
            if let Some(choice) = self.render_conflict_panel(ui, &info, &session) {
                self.resolve_conflict(choice);
                ui.ctx().request_repaint();
                return;
            }
            if self.session.as_ref().is_some_and(|s| s.conflict.is_none()) {
                // Conflict was resolved inside the panel (e.g. diff toggle only otherwise).
                ui.ctx().request_repaint();
                return;
            }
            ui.add_space(4.0);
        }

        // Lease banner (also shown in the right panel for visibility).
        if let Some(lease) = &session.lease {
            let mut lease_takeover = false;
            egui::Frame::NONE
                .fill(SOFT_WARN_BG)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(lease_banner_text(lease))
                                    .size(13.0)
                                    .strong()
                                    .color(WARN_COLOR),
                            )
                            .wrap(),
                        );
                        if ui.small_button("接管并继续编辑").clicked() {
                            lease_takeover = true;
                        }
                    });
                });
            if lease_takeover {
                self.take_over_lease();
                ui.ctx().request_repaint();
                return;
            }
        }
        let _ = outbound;

        // Reading preview banner (freshness / trust / verifier).
        if mode == EditorMode::Preview {
            section_heading(ui, "阅读预览");
            egui::Frame::NONE
                .fill(SOFT_ACCENT_BG)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "时效：{} · 今天 {}",
                                freshness_detail(session.freshness, session.inactive_reason),
                                session.today
                            ))
                            .size(12.5),
                        )
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "信任：{} · 核实：{}",
                                trust_state_label(&session.trust),
                                verification_label(session.metadata.as_ref())
                            ))
                            .size(12.5),
                        )
                        .wrap(),
                    );
                    if let Some(meta) = &session.metadata {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "最后核实：{} · 建议复核：{} · 失效日期：{} · 适用：{}",
                                    meta.verified_at
                                        .map(|d| d.to_string())
                                        .unwrap_or_else(|| "未核实".to_string()),
                                    meta.review_after
                                        .map(|d| d.to_string())
                                        .unwrap_or_else(|| "未设置".to_string()),
                                    meta.expires_at
                                        .map(|d| d.to_string())
                                        .unwrap_or_else(|| "未设置".to_string()),
                                    if meta.applies_to.is_empty() {
                                        "—".to_string()
                                    } else {
                                        meta.applies_to.join("；")
                                    }
                                ))
                                .size(12.0)
                                .color(MUTED),
                            )
                            .wrap(),
                        );
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new("原始 HTML 只按文本显示、不执行；图片不自动加载；外部链接点击后才在系统浏览器打开（仅 http/https）。")
                                .size(11.5)
                                .color(MUTED),
                        )
                        .wrap(),
                    );
                });
            ui.add_space(4.0);
        }

        // Warnings summary.
        if !session.warnings.is_empty() {
            egui::CollapsingHeader::new(format!("提示与警告（{}）", session.warnings.len()))
                .default_open(false)
                .show(ui, |ui| {
                    for warning in &session.warnings {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("· {warning}"))
                                    .size(12.0)
                                    .color(WARN_COLOR),
                            )
                            .wrap(),
                        );
                    }
                });
        }
        if session.buffer.mode() == EditorMode::Wysiwyg {
            muted(
                ui,
                "块编辑：点击每块右上角“编辑”进入该块编辑态（任务列表可直接勾选；表格在编辑态按单元格编辑并保留对齐）。未编辑的块原样保留；行内 Markdown 语法在编辑时可见，渲染时按样式显示。",
            );
        }
        ui.add_space(4.0);

        let interactive = mode == EditorMode::Wysiwyg;
        let source_path = session.path.clone();
        let mut pending_inline: Option<InlineClick> = None;
        let mut pending_edit: Option<usize> = None;
        let mut pending_toggle: Option<(usize, usize)> = None;
        let mut pending_embed_open: Option<(String, Option<String>)> = None;

        egui::ScrollArea::vertical()
            .id_salt("editor_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| match mode {
                EditorMode::Source => {
                    muted(
                        ui,
                        "Markdown 源码模式：编辑整篇正文（不含 frontmatter）。切回块编辑/预览会重新解析源码；保存仍带 base revision；未修改时与原文逐字节一致。",
                    );
                    if let Some(live) = self.session.as_mut() {
                        let buffer = &mut live.buffer;
                        let source = buffer.source_text_mut();
                        ui.add(
                            egui::TextEdit::multiline(source)
                                .code_editor()
                                .desired_rows(26)
                                .desired_width(f32::INFINITY)
                                .hint_text("正文 Markdown 源码"),
                        );
                    }
                }
                EditorMode::Preview | EditorMode::Wysiwyg => {
                    let blocks = session.buffer.doc().blocks.clone();
                    let outbound_links = self.outbound.clone();
                    for (index, block) in blocks.iter().enumerate() {
                        if matches!(block.kind, BlockKind::Blank) {
                            ui.add_space(12.0);
                            continue;
                        }
                        let is_editing = interactive && self.editing_block == Some(index);
                        ui.push_id(("block", index), |ui| {
                            if is_editing {
                                self.render_block_edit_frame(
                                    ui,
                                    index,
                                    block,
                                );
                            } else {
                                let highlighted = self.block_is_highlighted(block);
                                egui::Frame::NONE
                                    .fill(if highlighted {
                                        SOFT_ACCENT_BG
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        if interactive {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(block.kind.label())
                                                            .size(10.5)
                                                            .color(MUTED),
                                                    ),
                                                );
                                                if block.edited {
                                                    badge(ui, "已修改", ACCENT);
                                                }
                                                if ui
                                                    .small_button("编辑")
                                                    .on_hover_text("进入此块的编辑态；保存时只有编辑过的块会重新序列化")
                                                    .clicked()
                                                {
                                                    pending_edit = Some(index);
                                                }
                                            });
                                        }
                                        if let Some(click) = self.render_block_display(
                                            ui,
                                            block,
                                            &outbound_links,
                                            interactive,
                                            index,
                                            &source_path,
                                            &mut pending_embed_open,
                                            &mut pending_toggle,
                                        ) {
                                            pending_inline = Some(click);
                                        }
                                    });
                            }
                        });
                        if matches!(block.kind, BlockKind::Paragraph { .. }) {
                            ui.add_space(4.0);
                        }
                    }
                }
            });

        // Apply interaction results after the scroll area (avoids borrow conflicts).
        if let Some((path, block_id)) = pending_embed_open {
            self.open_note_by_path(&path, block_id);
        }
        if let Some(click) = pending_inline {
            self.handle_inline_click(click);
        }
        if let Some((block_index, item_index)) = pending_toggle
            && let Some(live) = self.session.as_mut()
        {
            live.buffer.toggle_task(block_index, item_index);
        }
        if let Some(index) = pending_edit {
            self.editing_block = Some(index);
        }
    }

    fn block_is_highlighted(&self, block: &Block) -> bool {
        let Some(target) = &self.highlight_block else {
            return false;
        };
        let target = target.trim_start_matches('^');
        let body = match &block.kind {
            BlockKind::Paragraph { text } => text.as_str(),
            BlockKind::Heading { text, .. } => text.as_str(),
            BlockKind::Quote { lines } => lines.last().map(String::as_str).unwrap_or(""),
            BlockKind::UnorderedList { items } => {
                items.last().map(|i| i.text.as_str()).unwrap_or("")
            }
            BlockKind::OrderedList { items } => items.last().map(|i| i.text.as_str()).unwrap_or(""),
            BlockKind::TaskList { items } => items.last().map(|i| i.text.as_str()).unwrap_or(""),
            _ => "",
        };
        block
            .source_body
            .lines()
            .filter_map(trailing_block_id)
            .any(|id| id == target)
            || body
                .lines()
                .last()
                .and_then(trailing_block_id)
                .is_some_and(|id| id == target)
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(dead_code)]
    fn render_block_display(
        &self,
        ui: &mut egui::Ui,
        block: &Block,
        outbound: &[ResolvedLink],
        interactive: bool,
        block_index: usize,
        source_path: &str,
        pending_embed_open: &mut Option<(String, Option<String>)>,
        pending_toggle: &mut Option<(usize, usize)>,
    ) -> Option<InlineClick> {
        let mut click: Option<InlineClick> = None;
        match &block.kind {
            BlockKind::Blank => {}
            BlockKind::Heading { level, text } => {
                let size = match level {
                    1 => 29.0,
                    2 => 24.0,
                    3 => 20.5,
                    4 => 18.0,
                    5 => 16.5,
                    _ => 15.0,
                };
                let (visible, block_id) = strip_trailing_block_id(text);
                ui.horizontal_wrapped(|ui| {
                    if let Some(c) = inline_ui(ui, &visible, size, outbound) {
                        click = Some(c);
                    }
                    if let Some(id) = block_id {
                        badge(ui, &format!("^{id}"), MUTED);
                    }
                });
            }
            BlockKind::Paragraph { text } => {
                let (visible, block_id) = strip_trailing_block_id(text);
                for line in visible.split('\n') {
                    if line.trim().is_empty() {
                        ui.add_space(6.0);
                        continue;
                    }
                    if let Some(c) = inline_ui(ui, line, 14.5, outbound) {
                        click = Some(c);
                    }
                }
                if let Some(id) = block_id {
                    badge(ui, &format!("^{id}"), MUTED);
                }
            }
            BlockKind::UnorderedList { items } => {
                for item in items {
                    ui.horizontal(|ui| {
                        let indent = item.indent.chars().count() as f32 * 7.0;
                        if indent > 0.0 {
                            ui.add_space(indent);
                        }
                        ui.label(RichText::new("•").color(ACCENT).strong());
                        ui.vertical(|ui| {
                            if let Some(c) = inline_ui(ui, &item.text, 14.5, outbound) {
                                click = Some(c);
                            }
                        });
                    });
                }
            }
            BlockKind::OrderedList { items } => {
                for item in items {
                    ui.horizontal(|ui| {
                        let indent = item.indent.chars().count() as f32 * 7.0;
                        if indent > 0.0 {
                            ui.add_space(indent);
                        }
                        ui.label(
                            RichText::new(format!("{}{}", item.number, item.delimiter))
                                .color(ACCENT)
                                .strong(),
                        );
                        ui.vertical(|ui| {
                            if let Some(c) = inline_ui(ui, &item.text, 14.5, outbound) {
                                click = Some(c);
                            }
                        });
                    });
                }
            }
            BlockKind::TaskList { items } => {
                for (item_index, item) in items.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let indent = item.indent.chars().count() as f32 * 7.0;
                        if indent > 0.0 {
                            ui.add_space(indent);
                        }
                        let mut checked = item.checked;
                        if interactive {
                            if ui
                                .checkbox(&mut checked, "")
                                .on_hover_text("切换任务状态（保存后写回 - [ ] / - [x]）")
                                .changed()
                            {
                                *pending_toggle = Some((block_index, item_index));
                            }
                        } else {
                            ui.label(
                                RichText::new(if item.checked { "☑" } else { "☐" })
                                    .size(15.0)
                                    .color(if item.checked { OK_COLOR } else { MUTED }),
                            );
                        }
                        ui.vertical(|ui| {
                            let text_color = if item.checked {
                                MUTED
                            } else {
                                Color32::from_rgb(30, 34, 42)
                            };
                            // Render checked task text with strikethrough-like muted color.
                            if item.checked {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&item.text).size(14.5).color(text_color),
                                    )
                                    .wrap(),
                                );
                            } else if let Some(c) = inline_ui(ui, &item.text, 14.5, outbound) {
                                click = Some(c);
                            }
                        });
                    });
                }
            }
            BlockKind::CodeFence {
                fence,
                fence_len,
                info,
                code,
            } => {
                let _ = (fence, fence_len);
                ui.horizontal_wrapped(|ui| {
                    badge(ui, "代码块", MUTED);
                    if !info.trim().is_empty() {
                        badge(ui, &format!("lang: {}", info.trim()), ACCENT);
                    }
                });
                egui::Frame::NONE
                    .fill(Color32::from_rgb(242, 244, 247))
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(if code.is_empty() { " " } else { code.as_str() })
                                    .monospace()
                                    .size(13.0),
                            )
                            .wrap(),
                        );
                    });
            }
            BlockKind::Quote { lines } => {
                egui::Frame::NONE
                    .fill(SOFT_ACCENT_BG)
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        for line in lines {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("│").color(ACCENT).strong());
                                ui.vertical(|ui| {
                                    if let Some(c) = inline_ui(ui, line, 14.0, outbound) {
                                        click = Some(c);
                                    }
                                });
                            });
                        }
                    });
            }
            BlockKind::Table(table) => {
                egui::ScrollArea::horizontal()
                    .id_salt(("table_display", block_index))
                    .show(ui, |ui| {
                        egui::Grid::new(("table_grid", block_index))
                            .striped(true)
                            .spacing([18.0, 6.0])
                            .show(ui, |ui| {
                                for (col, cell) in table.header.iter().enumerate() {
                                    let align = table
                                        .alignments
                                        .get(col)
                                        .copied()
                                        .unwrap_or(ColumnAlign::Default);
                                    table_cell_label(ui, cell, true, align);
                                }
                                ui.end_row();
                                for row in &table.rows {
                                    for (col, cell) in row.iter().enumerate() {
                                        let align = table
                                            .alignments
                                            .get(col)
                                            .copied()
                                            .unwrap_or(ColumnAlign::Default);
                                        table_cell_label(ui, cell, false, align);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                if interactive {
                    muted(
                        ui,
                        &format!(
                            "表格 {} 列 × {} 行（对齐：{}）；点击右上角“编辑”按单元格编辑。",
                            table.header.len(),
                            table.rows.len(),
                            table
                                .alignments
                                .iter()
                                .map(|a| a.label())
                                .collect::<Vec<_>>()
                                .join("/")
                        ),
                    );
                }
            }
            BlockKind::Html { text } => {
                ui.horizontal_wrapped(|ui| {
                    badge(ui, "原始 HTML（按文本保留，不执行）", WARN_COLOR);
                });
                egui::Frame::NONE
                    .fill(SOFT_WARN_BG)
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).monospace().size(12.5).color(WARN_COLOR),
                            )
                            .wrap(),
                        );
                    });
            }
            BlockKind::IndentedCode { text } => {
                ui.horizontal_wrapped(|ui| {
                    badge(ui, "未识别块（按源文本保留）", WARN_COLOR);
                });
                egui::Frame::NONE
                    .fill(SOFT_WARN_BG)
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(text).monospace().size(12.5)).wrap());
                    });
            }
            BlockKind::ThematicBreak => {
                ui.separator();
            }
            BlockKind::Embed { raw } => {
                let node = self.resolve_embed_for(source_path, raw);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(raw.as_str())
                                .monospace()
                                .size(11.5)
                                .color(MUTED),
                        )
                        .wrap(),
                    );
                });
                if let Some(EmbedCardAction::OpenSource { path, block_id }) =
                    render_embed_card(ui, &node, 0)
                {
                    *pending_embed_open = Some((path, block_id));
                }
            }
        }
        click
    }

    fn render_block_edit_frame(&mut self, ui: &mut egui::Ui, index: usize, snapshot: &Block) {
        let mut action: Option<BlockEditOutcome> = None;
        egui::Frame::NONE
            .fill(Color32::from_rgb(24, 24, 24))
            .stroke(egui::Stroke::new(1.0, T_HAIRLINE))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    badge(ui, "编辑中", ACCENT);
                    ui.label(RichText::new(snapshot.kind.label()).size(12.0).color(MUTED));
                    if snapshot.edited {
                        badge(ui, "已修改", ACCENT);
                    }
                    if ui
                        .button("完成")
                        .on_hover_text("结束此块编辑（修改保留在缓冲区，保存时写回）")
                        .clicked()
                    {
                        action = Some(BlockEditOutcome::Done);
                    }
                    if ui
                        .button("还原此块")
                        .on_hover_text("丢弃此块修改，恢复为加载时的原文")
                        .clicked()
                    {
                        action = Some(BlockEditOutcome::Revert);
                    }
                });
                if action.is_none() {
                    self.render_block_editor_widgets(ui, index, snapshot);
                }
            });
        match action {
            Some(BlockEditOutcome::Revert) => {
                if let Some(live) = self.session.as_mut() {
                    live.buffer.revert_block(index);
                }
                self.editing_block = None;
            }
            Some(BlockEditOutcome::Done) => {
                self.editing_block = None;
            }
            _ => {}
        }
    }

    /// Replace the real block with a working copy, render its editor widgets,
    /// then write it back (marking it edited when content changed).
    fn render_block_editor_widgets(&mut self, ui: &mut egui::Ui, index: usize, snapshot: &Block) {
        let Some(live) = self.session.as_mut() else {
            return;
        };
        if index >= live.buffer.doc().blocks.len() {
            return;
        }
        let current = live.buffer.doc().blocks[index].clone();
        let mut working =
            std::mem::replace(&mut live.buffer.doc_mut().blocks[index], current.clone());
        render_block_kind_editor(ui, &mut working.kind);
        let changed = working != *snapshot;
        if changed {
            working.edited = true;
        }
        // If the user manually restored the exact original body, clearing the
        // edited flag lets the raw original be written back byte-for-byte.
        if working.edited && rendered_body_equals_original(&working) {
            working.edited = false;
        }
        if let Some(live) = self.session.as_mut()
            && index < live.buffer.doc().blocks.len()
        {
            live.buffer.doc_mut().blocks[index] = working;
        }
    }
}

fn rendered_body_equals_original(block: &Block) -> bool {
    let rendered = block.kind.serialize(note_core::markdown::NewlineStyle::Lf);
    rendered == block.source_body
}

fn table_cell_label(ui: &mut egui::Ui, text: &str, header: bool, align: ColumnAlign) {
    let mut rich = RichText::new(if text.is_empty() { " " } else { text }).size(14.0);
    if header {
        rich = rich.strong();
    }
    let layout = match align {
        ColumnAlign::Right => egui::Layout::right_to_left(egui::Align::Center),
        ColumnAlign::Center => egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        _ => egui::Layout::left_to_right(egui::Align::Center),
    };
    ui.with_layout(layout, |ui| {
        ui.add(egui::Label::new(rich).wrap());
    });
}

fn strip_trailing_block_id(text: &str) -> (String, Option<String>) {
    match text.rsplit_once('\n') {
        Some((head, last)) => {
            if let Some(id) = trailing_block_id(last) {
                let trimmed = last.trim_end();
                let marker = trimmed.rfind('^').unwrap_or(trimmed.len());
                let before = trimmed[..marker].trim_end();
                let mut out = String::new();
                if !head.is_empty() {
                    out.push_str(head);
                    out.push('\n');
                }
                out.push_str(before);
                return (out, Some(id.to_string()));
            }
            (text.to_string(), None)
        }
        None => {
            if let Some(id) = trailing_block_id(text) {
                let trimmed = text.trim_end();
                let marker = trimmed.rfind('^').unwrap_or(trimmed.len());
                (
                    trimmed[..marker].trim_end().to_string(),
                    Some(id.to_string()),
                )
            } else {
                (text.to_string(), None)
            }
        }
    }
}

pub(crate) fn split_block_label(text: &str) -> (String, Option<String>) {
    strip_trailing_block_id(text)
}

/// Block-kind specific edit widgets. Only the structured fields are edited;
/// untouched blocks never reach this function.
fn render_block_kind_editor(ui: &mut egui::Ui, kind: &mut BlockKind) {
    match kind {
        BlockKind::Blank => {}
        BlockKind::Heading { level, text } => {
            ui.horizontal(|ui| {
                ui.label("标题级别");
                egui::ComboBox::from_id_salt("heading_level_edit")
                    .selected_text(format!("H{}", (*level).clamp(1, 6)))
                    .show_ui(ui, |ui| {
                        for lvl in 1u8..=6 {
                            ui.selectable_value(level, lvl, format!("H{lvl}"));
                        }
                    });
            });
            ui.add(
                egui::TextEdit::singleline(text)
                    .desired_width(f32::INFINITY)
                    .hint_text("标题文本（可含行内 Markdown）"),
            );
        }
        BlockKind::Paragraph { text } => {
            let rows = text.lines().count().clamp(2, 18) + 1;
            ui.add(
                egui::TextEdit::multiline(text)
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY)
                    .hint_text("段落文本（块内 Markdown 源码；行内语法在编辑时可见）"),
            );
        }
        BlockKind::UnorderedList { items } => {
            let mut remove: Option<usize> = None;
            let mut add = false;
            for (idx, item) in items.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}-", item.indent)).color(ACCENT));
                    ui.add(
                        egui::TextEdit::singleline(&mut item.text)
                            .desired_width(f32::INFINITY)
                            .hint_text("列表项文本"),
                    );
                    if ui.small_button("删除").clicked() {
                        remove = Some(idx);
                    }
                });
            }
            if ui.small_button("＋ 添加列表项").clicked() {
                add = true;
            }
            if let Some(idx) = remove {
                items.remove(idx);
            }
            if add {
                let indent = items.last().map(|i| i.indent.clone()).unwrap_or_default();
                items.push(crate::markdown_blocks::ListItem {
                    indent,
                    text: String::new(),
                });
            }
        }
        BlockKind::OrderedList { items } => {
            let mut remove: Option<usize> = None;
            let mut add = false;
            for (idx, item) in items.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut item.number)
                            .range(0u64..=99999)
                            .speed(0.2),
                    );
                    ui.label(
                        RichText::new(format!("{}{}", item.number, item.delimiter)).color(ACCENT),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut item.text)
                            .desired_width(f32::INFINITY)
                            .hint_text("列表项文本"),
                    );
                    if ui.small_button("删除").clicked() {
                        remove = Some(idx);
                    }
                });
            }
            if ui.small_button("＋ 添加列表项").clicked() {
                add = true;
            }
            if let Some(idx) = remove {
                items.remove(idx);
            }
            if add {
                let (indent, number, delimiter) = items
                    .last()
                    .map(|i| (i.indent.clone(), i.number + 1, i.delimiter))
                    .unwrap_or_else(|| (String::new(), 1, '.'));
                items.push(OrderedItem {
                    indent,
                    number,
                    delimiter,
                    text: String::new(),
                });
            }
        }
        BlockKind::TaskList { items } => {
            let mut remove: Option<usize> = None;
            let mut add = false;
            for (idx, item) in items.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut item.checked, "");
                    ui.add(
                        egui::TextEdit::singleline(&mut item.text)
                            .desired_width(f32::INFINITY)
                            .hint_text("任务文本"),
                    );
                    if ui.small_button("删除").clicked() {
                        remove = Some(idx);
                    }
                });
            }
            if ui.small_button("＋ 添加任务项").clicked() {
                add = true;
            }
            if let Some(idx) = remove {
                items.remove(idx);
            }
            if add {
                let indent = items.last().map(|i| i.indent.clone()).unwrap_or_default();
                items.push(TaskItem {
                    indent,
                    checked: false,
                    text: String::new(),
                });
            }
        }
        BlockKind::CodeFence {
            fence: _,
            fence_len: _,
            info,
            code,
        } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("语言/信息").size(12.5));
                ui.add(
                    egui::TextEdit::singleline(info)
                        .desired_width(220.0)
                        .hint_text("例如 rust / python"),
                );
            });
            let rows = code.lines().count().clamp(3, 20) + 1;
            ui.add(
                egui::TextEdit::multiline(code)
                    .code_editor()
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY)
                    .hint_text("代码内容（原样保留，不执行）"),
            );
        }
        BlockKind::Quote { lines } => {
            let mut joined = lines.join("\n");
            let rows = lines.len().clamp(2, 12) + 1;
            let resp = ui.add(
                egui::TextEdit::multiline(&mut joined)
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY)
                    .hint_text("引用文本（每行一个 > 引用行；无需输入 > 前缀）"),
            );
            if resp.changed() {
                *lines = joined.split('\n').map(str::to_string).collect();
            }
        }
        BlockKind::Table(table) => {
            render_table_editor(ui, table);
        }
        BlockKind::Html { text } => {
            muted(
                ui,
                "原始 HTML 块：按源文本原样保留并作为文本显示，不执行、不解释；可在此修改源码。",
            );
            let rows = text.lines().count().clamp(2, 12) + 1;
            ui.add(
                egui::TextEdit::multiline(text)
                    .code_editor()
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY),
            );
        }
        BlockKind::IndentedCode { text } => {
            muted(ui, "未识别/缩进块：按源文本原样保留；可在此修改源码。");
            let rows = text.lines().count().clamp(2, 12) + 1;
            ui.add(
                egui::TextEdit::multiline(text)
                    .code_editor()
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY),
            );
        }
        BlockKind::ThematicBreak => {
            muted(
                ui,
                "分隔线（---）没有可编辑内容；如需改为其他语法请切换到 Markdown 源码模式。",
            );
        }
        BlockKind::Embed { raw } => {
            muted(
                ui,
                "嵌入语法：![[笔记]]、![[笔记#^块ID]]、![[笔记#标题]]；只读显示目标内容，检测缺失/歧义/嵌入环；修改并保存刷新后生效。",
            );
            ui.add(
                egui::TextEdit::singleline(raw)
                    .desired_width(f32::INFINITY)
                    .hint_text("![[Note#^block-id]]"),
            );
        }
    }
}

fn render_table_editor(ui: &mut egui::Ui, table: &mut TableBlock) {
    table.normalize_shape();
    let mut remove_row: Option<usize> = None;
    let mut remove_col: Option<usize> = None;
    let mut add_row = false;
    let mut add_col = false;
    let cols = table.header.len();
    // Header cells.
    ui.label(RichText::new("表头（按单元格编辑）").size(12.5).strong());
    egui::ScrollArea::horizontal()
        .id_salt("table_editor_header_scroll")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (col, cell) in table.header.iter_mut().enumerate() {
                    ui.push_id(("table_header_cell", col), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(cell)
                                .desired_width(120.0)
                                .hint_text(format!("列 {}", col + 1)),
                        );
                    });
                }
            });
        });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("列对齐 / 删除列：").size(12.0).color(MUTED));
        for (col, align) in table.alignments.iter_mut().enumerate() {
            ui.push_id(("table_col_ctl", col), |ui| {
                let current = *align;
                egui::ComboBox::from_id_salt("table_align")
                    .selected_text(format!("列{} {}", col + 1, current.label()))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for a in [
                            ColumnAlign::Default,
                            ColumnAlign::Left,
                            ColumnAlign::Center,
                            ColumnAlign::Right,
                        ] {
                            ui.selectable_value(align, a, a.label());
                        }
                    });
                if cols > 1 && ui.small_button("删列").clicked() {
                    remove_col = Some(col);
                }
            });
        }
    });
    ui.label(RichText::new("表格行").size(12.5).strong());
    for (row_idx, row) in table.rows.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.push_id(("table_edit_row", row_idx), |ui| {
                for (col, cell) in row.iter_mut().enumerate() {
                    ui.push_id(("table_edit_cell", col), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(cell)
                                .desired_width(120.0)
                                .hint_text("单元格"),
                        );
                    });
                }
                if ui.small_button("删行").clicked() {
                    remove_row = Some(row_idx);
                }
            });
        });
    }
    ui.horizontal_wrapped(|ui| {
        if ui.small_button("＋ 添加行").clicked() {
            add_row = true;
        }
        if ui.small_button("＋ 添加列").clicked() {
            add_col = true;
        }
        muted(
            ui,
            "序列化保留各列对齐（分隔行按对齐重建）；未编辑时原分隔行与原文逐字节保留。",
        );
    });
    if let Some(idx) = remove_row {
        table.remove_row(idx);
    }
    if let Some(idx) = remove_col {
        table.remove_column(idx);
    }
    if add_row {
        table.add_row();
    }
    if add_col {
        table.add_column();
    }
    table.normalize_shape();
}

fn paint_mode_button(ui: &mut egui::Ui, rect: Rect, icon: Icon, label: &str, active: bool) {
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(44, 44, 44));
    } else if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(255, 255, 255, 12),
        );
    }
    let color = if active {
        Color32::from_rgb(245, 245, 245)
    } else {
        T_MUTED
    };
    icon.paint(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.left() + 14.5, rect.center().y),
            Vec2::splat(13.0),
        ),
        color,
        1.45,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 27.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(12.0, family_regular()),
        color,
    );
}

fn format_updated_label(session: &crate::session::NoteSession) -> String {
    let Some(meta) = &session.metadata else {
        return "刚刚更新".to_string();
    };
    let local = meta.updated_at.with_timezone(&chrono::Local);
    if local.date_naive() == chrono::Local::now().date_naive() {
        format!("今天 {} 更新", local.format("%H:%M"))
    } else {
        format!("{} 更新", local.format("%-m 月 %-d 日"))
    }
}

fn verification_icon_and_color(session: &crate::session::NoteSession) -> (Icon, Color32) {
    if session.trust.effective == TrustState::Trusted {
        (Icon::ShieldCheck, T_TEXT)
    } else if session.trust.declared == TrustState::Trusted
        || matches!(
            session.freshness,
            FreshnessStatus::ReviewDue | FreshnessStatus::Expired
        )
    {
        (Icon::ShieldExclaim, T_SOFT)
    } else {
        (Icon::ShieldPlus, T_MUTED)
    }
}

fn word_stats(body: &str) -> (usize, usize) {
    let count = body
        .chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(c, '#' | '*' | '>' | '`' | '-' | '_' | '[' | ']' | '(' | ')')
        })
        .count();
    let minutes = count.div_ceil(350).max(1);
    (count, minutes)
}
