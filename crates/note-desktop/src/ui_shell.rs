//! Monochrome dark shell: 34 px titlebar, browser-style tab strip, library
//! rail, workspace header and floating search / filter / access popovers.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Vec2,
};

use crate::app::{ConfirmChoice, NoteApp, PendingConfirm, View};
use crate::browse::ReviewCategory;
use crate::metadata_form::kind_label;
use crate::runtime_glue::{http_status_text, stdio_mode_label};
use crate::ui_icons::Icon;
use crate::ui_theme::{
    CANVAS, DIVIDER, FAINT, MUTED, PAPER_TOP, TAB_STRIP, TEXT, TEXT_SOFT, bold_text, family_medium,
    family_regular, fit_text, hand_cursor, icon_button, icon_button_sized, modal, press_feedback,
    text_button,
};
use crate::ui_workspace::{
    SidebarFilter, TabKind, build_note_groups, category_for_secondary, review_counts,
    secondary_index,
};

impl NoteApp {
    // ------------------------------------------------------------------
    // 34 px titlebar: nav, browser-style tabs and controls
    // ------------------------------------------------------------------
    pub(crate) fn render_titlebar(&mut self, ui: &mut egui::Ui) {
        let bar = ui.max_rect();
        let top = bar.top();
        let right = bar.right();
        let screen = ui.ctx().content_rect();
        let lib_visible = self.workspace.library_visible;
        let left_edge = if lib_visible { 10.0 } else { 5.0 };
        let strip_left = if lib_visible {
            self.workspace.library_width.clamp(180.0, 340.0) + 20.0
        } else {
            5.0
        };
        let strip = Rect::from_min_max(
            Pos2::new(strip_left, top),
            Pos2::new(right - 5.0, top + 34.0),
        );
        ui.painter().rect_filled(
            strip,
            CornerRadius {
                nw: 14,
                ne: 14,
                sw: 0,
                se: 0,
            },
            TAB_STRIP,
        );
        // The OS caption bar is removed so the 34 px in-app header can be the
        // one and only header, exactly like the design. This transparent hit
        // surface handles dragging/double-clicking empty header space; later
        // widgets (tabs, icons, caption buttons) sit above it in egui's hit test.
        let drag_rect = Rect::from_min_max(
            Pos2::new(bar.left(), top),
            Pos2::new(bar.right(), top + 34.0),
        );
        let drag_resp = ui.interact(
            drag_rect,
            egui::Id::unique("custom_titlebar_drag"),
            Sense::click_and_drag(),
        );
        if drag_resp.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let maximized_now = ui.input(|input| input.viewport().maximized.unwrap_or(false));
        if drag_resp.double_clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized_now));
        }

        // Left navigation icons: library toggle, settings, notifications.
        let nav_rect = Rect::from_min_max(
            Pos2::new(left_edge, top),
            Pos2::new(left_edge + 88.0, top + 34.0),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("titlebar_nav")
                .max_rect(nav_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let toggle = icon_button(
                    ui,
                    Icon::PanelLeft,
                    false,
                    if self.workspace.library_visible {
                        "收起书库"
                    } else {
                        "展开书库"
                    },
                    MUTED,
                );
                if toggle.clicked() {
                    self.workspace.library_visible = !self.workspace.library_visible;
                    self.workspace.filter_popup_open = false;
                    self.workspace.ai_access_open = false;
                    self.workspace.tab_menu_open = false;
                }
                let settings_active = self.view == View::Settings;
                let settings = icon_button(
                    ui,
                    Icon::Settings,
                    settings_active,
                    if settings_active {
                        "关闭设置"
                    } else {
                        "设置"
                    },
                    MUTED,
                );
                if settings.clicked() {
                    if settings_active {
                        self.close_overlay();
                    } else {
                        self.open_overlay(View::Settings);
                    }
                    self.workspace.filter_popup_open = false;
                    self.workspace.ai_access_open = false;
                    self.workspace.tab_menu_open = false;
                }
                let unread = self.unread_notification_count();
                let notif_active = self.view == View::Notifications;
                let bell_tip = if unread > 0 {
                    format!("通知，{unread} 条未读")
                } else {
                    "通知".to_string()
                };
                let bell = icon_button(ui, Icon::Bell, notif_active, &bell_tip, MUTED);
                if unread > 0 {
                    let dot = Pos2::new(bell.rect.right() - 6.0, bell.rect.top() + 6.0);
                    ui.painter().circle_filled(
                        dot,
                        4.6,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                    );
                    ui.painter().circle_filled(dot, 2.5, TEXT);
                }
                if bell.clicked() {
                    if notif_active {
                        self.close_overlay();
                    } else {
                        self.open_overlay(View::Notifications);
                    }
                    self.workspace.filter_popup_open = false;
                    self.workspace.ai_access_open = false;
                    self.workspace.tab_menu_open = false;
                }
            },
        );

        // Tabs, viewport clips content while controls stay fixed to its right.
        let tabs_start = strip_left + 6.0;
        let controls_w = 64.0;
        // Leave 148px for the custom caption buttons (three 46px targets with
        // a 10px gap), matching the design's `padding-right: 148px`.
        let viewport_right = right - 148.0 - controls_w;
        let max_tab_area = (viewport_right - tabs_start - 4.0).max(80.0);
        let tabs = self.workspace.tabs.clone();
        let mut widths: Vec<f32> = Vec::with_capacity(tabs.len());
        for tab in &tabs {
            let tw = ui
                .painter()
                .layout_no_wrap(tab.title.clone(), FontId::new(12.0, family_medium()), TEXT)
                .size()
                .x;
            widths.push((tw + 12.0 + 24.0 + 12.0).clamp(96.0, 188.0));
        }
        let gap = 2.0;
        let natural_total: f32 =
            widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1) as f32);
        if natural_total > max_tab_area && !widths.is_empty() {
            let min_width = 96.0;
            let available_for_tabs = max_tab_area - gap * (widths.len() - 1) as f32;
            if available_for_tabs > min_width * widths.len() as f32 {
                let factor = available_for_tabs / widths.iter().sum::<f32>();
                for w in &mut widths {
                    *w *= factor;
                }
            }
        }
        let total: f32 = widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1) as f32);
        let scroll_range = (total - max_tab_area).max(0.0);
        let wheel_in_tabs = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| p.x >= tabs_start && p.x <= viewport_right && p.y <= top + 34.0);
        if wheel_in_tabs {
            let delta = ui.input(|i| i.smooth_scroll_delta.y);
            if delta.abs() > 0.1 {
                self.workspace.tab_scroll_x =
                    (self.workspace.tab_scroll_x - delta).clamp(0.0, scroll_range);
            }
        }
        self.workspace.tab_scroll_x = self.workspace.tab_scroll_x.clamp(0.0, scroll_range);
        let mut title_x = tabs_start - self.workspace.tab_scroll_x;
        let clip = Rect::from_min_max(
            Pos2::new(tabs_start, top),
            Pos2::new(viewport_right, top + 34.0),
        );
        let painter = ui.painter().with_clip_rect(clip);
        let mut close_requested: Option<u64> = None;
        let mut activate_requested: Option<u64> = None;
        let pointer_pos = ui.ctx().pointer_latest_pos();
        let mut tab_spans: Vec<(u64, f32, f32)> = Vec::with_capacity(tabs.len());
        let mut context_tab: Option<u64> = None;
        for (index, tab) in tabs.iter().enumerate() {
            let width = widths[index];
            let tab_rect = Rect::from_min_max(
                Pos2::new(title_x, top + 5.0),
                Pos2::new(title_x + width, top + 34.0),
            );
            tab_spans.push((tab.id, title_x, title_x + width));
            if tab_rect.right() >= tabs_start && tab_rect.left() <= viewport_right + 2.0 {
                let active = self.workspace.active_tab == Some(tab.id);
                let resp = ui.interact(
                    tab_rect,
                    egui::Id::unique(("workspace_tab", tab.id)),
                    Sense::click_and_drag(),
                );
                let hovered = hand_cursor(ui, &resp);
                let tab_pressed = resp.is_pointer_button_down_on();
                if active || hovered || tab_pressed {
                    ui.painter().rect_filled(
                        tab_rect,
                        CornerRadius {
                            nw: 10,
                            ne: 10,
                            sw: 0,
                            se: 0,
                        },
                        if tab_pressed {
                            Color32::from_rgb(39, 39, 39)
                        } else {
                            PAPER_TOP
                        },
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(tab_rect.min, Vec2::new(width, 1.0)),
                        CornerRadius::same(1),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 15),
                    );
                }
                let close_rect = Rect::from_center_size(
                    Pos2::new(tab_rect.right() - 12.0, tab_rect.center().y + 0.5),
                    Vec2::splat(18.0),
                );
                let close_resp = ui.interact(
                    close_rect,
                    egui::Id::unique(("workspace_tab_close", tab.id)),
                    Sense::click(),
                );
                let close_hovered = hand_cursor(ui, &close_resp);
                let close_pressed = close_resp.is_pointer_button_down_on();
                let close_visible = active || hovered || close_resp.hovered();
                let text_width = width - 12.0 - 24.0 - 6.0;
                let shown = fit_text(
                    ui,
                    &tab.title,
                    12.0,
                    if active {
                        family_medium()
                    } else {
                        family_regular()
                    },
                    text_width.max(10.0),
                );
                painter.text(
                    Pos2::new(tab_rect.left() + 12.0, tab_rect.center().y),
                    Align2::LEFT_CENTER,
                    shown,
                    FontId::new(
                        12.0,
                        if active {
                            family_medium()
                        } else {
                            family_regular()
                        },
                    ),
                    if active {
                        TEXT
                    } else if hovered {
                        Color32::from_rgb(207, 207, 207)
                    } else {
                        MUTED
                    },
                );
                if close_hovered || close_pressed {
                    ui.painter().rect_filled(
                        close_rect,
                        CornerRadius::same(5),
                        Color32::from_rgba_unmultiplied(
                            255,
                            255,
                            255,
                            if close_pressed { 44 } else { 32 },
                        ),
                    );
                }
                if close_visible {
                    Icon::X.paint(
                        ui.painter(),
                        Rect::from_center_size(close_rect.center(), Vec2::splat(9.5)),
                        if active { MUTED } else { FAINT },
                        1.6,
                    );
                }
                let close_clicked = close_resp.clicked();
                let tab_clicked = resp.clicked();
                let tab_secondary = resp.secondary_clicked();
                let tab_drag_started = resp.drag_started();
                let tab_dragged = resp.dragged();
                let tab_drag_released = resp.drag_stopped();
                if close_clicked {
                    close_requested = Some(tab.id);
                } else if tab_clicked {
                    activate_requested = Some(tab.id);
                }
                if tab_secondary {
                    context_tab = Some(tab.id);
                }
                if tab_drag_started {
                    self.workspace.tab_drag_id = Some(tab.id);
                    self.workspace.tab_drop_index = None;
                    self.workspace.tab_context = None;
                    self.workspace.tab_menu_open = false;
                }
                if tab_dragged || tab_drag_released {
                    self.workspace.tab_drag_id.get_or_insert(tab.id);
                }
            }
            title_x += width + gap;
        }
        if let Some(id) = context_tab
            && let Some(pos) = pointer_pos
        {
            self.workspace.tab_context = Some((id, [pos.x, pos.y, pos.x, pos.y]));
            self.workspace.tab_drag_id = None;
            self.workspace.tab_drop_index = None;
            self.workspace.tab_menu_open = false;
            self.workspace.filter_popup_open = false;
            self.workspace.ai_access_open = false;
        }
        if let Some(drag_id) = self.workspace.tab_drag_id {
            let primary_down = ui.input(|input| input.pointer.primary_down());
            let spans: Vec<(u64, f32, f32)> = tab_spans
                .iter()
                .copied()
                .filter(|(id, _, _)| *id != drag_id)
                .collect();
            if let Some(pos) = pointer_pos {
                // Insertion index among the other tabs, then map to final index.
                let mut insertion = spans.len();
                for (i, (_, left, right)) in spans.iter().enumerate() {
                    if pos.x < (left + right) * 0.5 {
                        insertion = i;
                        break;
                    }
                }
                let target = insertion.min(spans.len());
                self.workspace.tab_drop_index = Some(target);
                // Drop line at the target boundary.
                let line_x = if spans.is_empty() {
                    tabs_start
                } else if target == 0 {
                    spans[0].1 - 1.0
                } else if target >= spans.len() {
                    spans[spans.len() - 1].2 + 1.0
                } else {
                    spans[target].1 - 1.0
                };
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        Pos2::new(line_x.clamp(tabs_start, viewport_right), top + 5.0),
                        Pos2::new(
                            (line_x + 2.0).clamp(tabs_start, viewport_right + 2.0),
                            top + 34.0,
                        ),
                    ),
                    CornerRadius::same(1),
                    Color32::from_rgb(232, 232, 232),
                );
                if !primary_down {
                    if let Some(from) = self.workspace.tabs.iter().position(|tab| tab.id == drag_id)
                    {
                        let mut reordered = self.workspace.tabs.clone();
                        let moved = reordered.remove(from);
                        let insert_at = target.min(reordered.len());
                        reordered.insert(insert_at, moved);
                        self.workspace.tabs = reordered;
                    }
                    self.workspace.tab_drag_id = None;
                    self.workspace.tab_drop_index = None;
                } else if let Some((_, _, width)) = tab_spans
                    .iter()
                    .find(|(id, _, _)| *id == drag_id)
                    .map(|(id, left, right)| (*id, *left, right - left))
                {
                    // Floating ghost of the dragged tab.
                    let ghost = Rect::from_min_size(
                        Pos2::new(
                            (pos.x - width * 0.5)
                                .clamp(tabs_start, (viewport_right - width).max(tabs_start)),
                            top + 3.0,
                        ),
                        Vec2::new(width, 29.0),
                    );
                    ui.painter().rect_filled(
                        ghost,
                        CornerRadius::same(8),
                        Color32::from_rgba_unmultiplied(38, 38, 38, 242),
                    );
                    ui.painter().rect_stroke(
                        ghost,
                        CornerRadius::same(8),
                        egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
                        egui::StrokeKind::Inside,
                    );
                    if let Some(tab) = tabs.iter().find(|tab| tab.id == drag_id) {
                        let title = fit_text(ui, &tab.title, 12.0, family_medium(), width - 24.0);
                        ui.painter().text(
                            Pos2::new(ghost.left() + 12.0, ghost.center().y),
                            Align2::LEFT_CENTER,
                            title,
                            FontId::new(12.0, family_medium()),
                            TEXT,
                        );
                    }
                }
            } else if !primary_down {
                self.workspace.tab_drag_id = None;
                self.workspace.tab_drop_index = None;
            }
        }

        // + / dropdown controls sit after the last tab when space permits.
        let controls_left = if tabs_start + total + 4.0 <= viewport_right {
            tabs_start + total + 4.0
        } else {
            viewport_right
        };
        let plus_rect = Rect::from_min_size(Pos2::new(controls_left, top + 4.0), Vec2::splat(27.0));
        let menu_rect = Rect::from_min_size(
            Pos2::new(controls_left + 27.0, top + 4.0),
            Vec2::splat(27.0),
        );
        let add_resp = ui.interact(
            plus_rect,
            egui::Id::unique("workspace_tab_add"),
            Sense::click(),
        );
        let menu_resp = ui.interact(
            menu_rect,
            egui::Id::unique("workspace_tab_menu"),
            Sense::click(),
        );
        let add_hovered = hand_cursor(ui, &add_resp);
        let menu_hovered = hand_cursor(ui, &menu_resp);
        let add_pressed = add_resp.is_pointer_button_down_on();
        let menu_pressed = menu_resp.is_pointer_button_down_on();
        if add_hovered || add_pressed {
            ui.painter().rect_filled(
                plus_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(255, 255, 255, if add_pressed { 32 } else { 18 }),
            );
        }
        if menu_hovered || menu_pressed || self.workspace.tab_menu_open {
            ui.painter().rect_filled(
                menu_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(255, 255, 255, if menu_pressed { 32 } else { 18 }),
            );
        }
        Icon::Plus.paint(
            ui.painter(),
            Rect::from_center_size(plus_rect.center(), Vec2::splat(14.0)),
            MUTED,
            1.5,
        );
        Icon::ChevronDown.paint(
            ui.painter(),
            Rect::from_center_size(menu_rect.center(), Vec2::splat(12.0)),
            MUTED,
            1.5,
        );
        let add_clicked = add_resp.clicked();
        let menu_clicked = menu_resp.clicked();
        let _ = add_resp.on_hover_text("新建标签页");
        let _ = menu_resp.on_hover_text("标签管理");
        self.workspace.tab_menu_anchor = Some([
            menu_rect.left(),
            menu_rect.top(),
            menu_rect.right(),
            menu_rect.bottom(),
        ]);
        if add_clicked {
            self.workspace_new_empty_tab();
            self.workspace.tab_menu_open = false;
        }
        if menu_clicked {
            self.workspace.tab_menu_open = !self.workspace.tab_menu_open;
        }
        if let Some(id) = close_requested {
            self.workspace_close_tab(id);
        } else if let Some(id) = activate_requested {
            self.workspace_activate_tab(id);
        }

        // Custom Windows-style caption buttons: minimize, maximize/restore,
        // close. They are monochrome like the rest of the app; close is routed
        // through the normal close-request path so unsaved-work protection and
        // tray-resident close behaviour still apply.
        let button_w = 46.0;
        let caption_left = right - button_w * 3.0;
        for (slot, tip) in ["最小化", "最大化或还原", "关闭"].iter().enumerate() {
            let rect = Rect::from_min_size(
                Pos2::new(caption_left + slot as f32 * button_w, top),
                Vec2::new(button_w, 34.0),
            );
            let resp = ui.interact(
                rect,
                egui::Id::unique(("window_caption", slot)),
                Sense::click(),
            );
            let hovered = hand_cursor(ui, &resp);
            let pressed = resp.is_pointer_button_down_on();
            if hovered || pressed {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(if slot == 2 { 6 } else { 0 }),
                    Color32::from_rgba_unmultiplied(255, 255, 255, if pressed { 38 } else { 24 }),
                );
            }
            let color = if hovered || pressed { TEXT } else { TEXT_SOFT };
            let c = rect.center();
            match slot {
                0 => {
                    ui.painter().line_segment(
                        [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)],
                        egui::Stroke::new(1.2, color),
                    );
                }
                1 => {
                    let stroke = egui::Stroke::new(1.2, color);
                    if maximized_now {
                        ui.painter().rect_stroke(
                            Rect::from_min_max(
                                Pos2::new(c.x - 3.0, c.y - 5.5),
                                Pos2::new(c.x + 5.5, c.y + 3.0),
                            ),
                            CornerRadius::same(1),
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                Pos2::new(c.x - 5.5, c.y - 3.0),
                                Pos2::new(c.x + 3.0, c.y + 5.5),
                            ),
                            CornerRadius::same(1),
                            CANVAS,
                        );
                        ui.painter().rect_stroke(
                            Rect::from_min_max(
                                Pos2::new(c.x - 5.5, c.y - 3.0),
                                Pos2::new(c.x + 3.0, c.y + 5.5),
                            ),
                            CornerRadius::same(1),
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                    } else {
                        ui.painter().rect_stroke(
                            Rect::from_center_size(c, Vec2::splat(10.0)),
                            CornerRadius::same(1),
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                _ => {
                    let stroke = egui::Stroke::new(1.2, color);
                    ui.painter().line_segment(
                        [
                            Pos2::new(c.x - 4.5, c.y - 4.5),
                            Pos2::new(c.x + 4.5, c.y + 4.5),
                        ],
                        stroke,
                    );
                    ui.painter().line_segment(
                        [
                            Pos2::new(c.x + 4.5, c.y - 4.5),
                            Pos2::new(c.x - 4.5, c.y + 4.5),
                        ],
                        stroke,
                    );
                }
            }
            let clicked = resp.clicked();
            let _ = resp.on_hover_text(*tip);
            if clicked {
                match slot {
                    0 => ui
                        .ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    1 => ui
                        .ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized_now)),
                    _ => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                }
            }
        }
        let _ = screen;
    }

    // ------------------------------------------------------------------
    // Library rail: graph row, workspace header, note tree, AI access card
    // ------------------------------------------------------------------
    pub(crate) fn render_sidebar_panel(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let width = rect.width();
        if width < 80.0 {
            return;
        }
        let mut y = rect.top();
        // 图谱 nav row.
        let graph_active = self.workspace.is_active_graph();
        let graph_rect = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(width, 32.0));
        let graph_resp = ui.interact(
            graph_rect,
            egui::Id::unique("sidebar_graph_nav"),
            Sense::click(),
        );
        let graph_hovered = hand_cursor(ui, &graph_resp);
        let graph_pressed = graph_resp.is_pointer_button_down_on();
        if graph_hovered || graph_pressed || graph_active {
            ui.painter().rect_filled(
                graph_rect,
                CornerRadius::same(6),
                if graph_pressed {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 32)
                } else if graph_active {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 19)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 11)
                },
            );
        }
        Icon::Graph.paint(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(graph_rect.left() + 16.0, graph_rect.center().y),
                Vec2::splat(16.0),
            ),
            if graph_active || graph_pressed {
                TEXT
            } else {
                MUTED
            },
            1.5,
        );
        ui.painter().text(
            Pos2::new(graph_rect.left() + 34.0, graph_rect.center().y),
            Align2::LEFT_CENTER,
            "图谱",
            FontId::new(13.0, family_regular()),
            if graph_active || graph_pressed {
                TEXT
            } else {
                MUTED
            },
        );
        let graph_clicked = graph_resp.clicked();
        y += 32.0 + 8.0;

        // 工作区 header: label left, search + filter tools right.
        let header_rect = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(width, 32.0));
        ui.painter().text(
            Pos2::new(header_rect.left() + 6.0, header_rect.center().y),
            Align2::LEFT_CENTER,
            "工作区",
            FontId::new(12.0, family_regular()),
            FAINT,
        );
        let tools_left = header_rect.right() - 58.0;
        let search_rect = Rect::from_min_size(
            Pos2::new(tools_left, header_rect.center().y - 14.0),
            Vec2::splat(28.0),
        );
        let filter_rect = Rect::from_min_size(
            Pos2::new(tools_left + 30.0, header_rect.center().y - 14.0),
            Vec2::splat(28.0),
        );
        let search_resp = ui.interact(
            search_rect,
            egui::Id::unique("sidebar_search_button"),
            Sense::click(),
        );
        let filter_resp = ui.interact(
            filter_rect,
            egui::Id::unique("sidebar_filter_button"),
            Sense::click(),
        );
        let search_hovered = hand_cursor(ui, &search_resp);
        let filter_hovered = hand_cursor(ui, &filter_resp);
        let search_pressed = search_resp.is_pointer_button_down_on();
        let filter_pressed = filter_resp.is_pointer_button_down_on();
        let filter_active = self.workspace.filter.is_review() || self.workspace.filter_popup_open;
        if search_hovered || search_pressed {
            ui.painter().rect_filled(
                search_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    if search_pressed { 28 } else { 15 },
                ),
            );
        }
        if filter_hovered || filter_pressed || filter_active {
            ui.painter().rect_filled(
                filter_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    if filter_pressed { 30 } else { 16 },
                ),
            );
        }
        Icon::Search.paint(
            ui.painter(),
            Rect::from_center_size(search_rect.center(), Vec2::splat(16.0)),
            if search_hovered || search_pressed {
                TEXT_SOFT
            } else {
                FAINT
            },
            1.5,
        );
        Icon::Sliders.paint(
            ui.painter(),
            Rect::from_center_size(filter_rect.center(), Vec2::splat(17.0)),
            if filter_active {
                TEXT
            } else if filter_hovered || filter_pressed {
                TEXT_SOFT
            } else {
                FAINT
            },
            1.5,
        );
        let filter_tooltip = format!("视图选项（当前：{}）", self.workspace.filter.label());
        let search_clicked = search_resp.clicked();
        let filter_clicked = filter_resp.clicked();
        let search_resp = search_resp.on_hover_text("搜索笔记（Ctrl+K）");
        let filter_resp = filter_resp.on_hover_text(filter_tooltip);
        let _ = (search_resp, filter_resp);
        self.workspace.filter_button_rect = Some([
            filter_rect.left(),
            filter_rect.top(),
            filter_rect.right(),
            filter_rect.bottom(),
        ]);
        x_overlay_flags(self, search_clicked, filter_clicked);
        y += 32.0;

        // Footer AI access card is drawn at the absolute bottom of the rail.
        let footer_h = 48.0;
        let footer_rect = Rect::from_min_size(
            Pos2::new(rect.left(), rect.bottom() - footer_h),
            Vec2::new(width, footer_h),
        );
        let tree_rect = Rect::from_min_max(
            Pos2::new(rect.left(), y),
            Pos2::new(rect.right(), (footer_rect.top() - 6.0).max(y + 32.0)),
        );

        let visible_items = self
            .workspace
            .review_visible_items(&self.all_items, &self.review.items);
        let groups = build_note_groups(&visible_items);
        let current_path = self.session.as_ref().map(|session| session.path.clone());
        let filter_is_review = self.workspace.filter.is_review();
        let mut toggle_group: Option<String> = None;
        let mut open_note_path: Option<String> = None;

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("library_tree_scope")
                .max_rect(tree_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
            |ui| {
                ui.set_width(tree_rect.width());
                egui::ScrollArea::vertical()
                    .id_salt("library_tree_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(tree_rect.width());
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        if let Some(err) = &self.all_error {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("无法读取笔记：{err}"))
                                        .size(11.5)
                                        .color(TEXT_SOFT),
                                )
                                .wrap(),
                            );
                        }
                        if groups.is_empty() {
                            let (title, subtitle) = if filter_is_review {
                                (
                                    if self.review.items.is_empty() {
                                        "还没有可评审的笔记"
                                    } else {
                                        "没有符合条件的笔记"
                                    },
                                    "切换「全部笔记」查看书库，或调整评审分类。",
                                )
                            } else if self.list_page.error.is_some() {
                                ("读取列表失败", "请检查 vault 权限或稍后重试。")
                            } else {
                                ("还没有笔记", "按 Ctrl+N 或新建笔记开始记录。")
                            };
                            ui.add_space(26.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new(title).size(12.0).color(TEXT_SOFT));
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(subtitle).size(11.0).color(FAINT),
                                    )
                                    .wrap(),
                                );
                            });
                        }
                        let review_items = self.review.items.clone();
                        for group in &groups {
                            let open =
                                filter_is_review || self.workspace.group_open.contains(&group.key);
                            let row_rect = Rect::from_min_size(
                                ui.cursor().min,
                                Vec2::new(tree_rect.width(), 32.0),
                            );
                            let resp = ui.allocate_rect(row_rect, Sense::click());
                            let row_hovered = hand_cursor(ui, &resp);
                            let row_pressed = resp.is_pointer_button_down_on();
                            if row_hovered || row_pressed {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(6),
                                    Color32::from_rgba_unmultiplied(
                                        255,
                                        255,
                                        255,
                                        if row_pressed { 24 } else { 10 },
                                    ),
                                );
                            }
                            let icon = if row_hovered || row_pressed {
                                if open {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                }
                            } else if open {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            };
                            icon.paint(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(row_rect.left() + 14.0, row_rect.center().y),
                                    Vec2::splat(16.0),
                                ),
                                MUTED,
                                1.5,
                            );
                            let label = fit_text(
                                ui,
                                &group.label,
                                12.0,
                                family_regular(),
                                row_rect.width() - 40.0,
                            );
                            ui.painter().text(
                                Pos2::new(row_rect.left() + 28.0, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::new(12.0, family_regular()),
                                TEXT_SOFT,
                            );
                            let group_clicked = resp.clicked();
                            if row_pressed {
                                press_feedback(ui, row_rect, 6, &resp);
                            }
                            let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if group_clicked {
                                toggle_group = Some(group.key.clone());
                            }
                            if !open {
                                continue;
                            }
                            // Vault order is stable: selecting a row must only
                            // move its highlight, never its position inside the
                            // folder (users rely on muscle memory when scanning
                            // sibling notes). Overlays keep the highlight of
                            // the active row underneath them.
                            let notes_underlay = self.view == View::Notes
                                || (matches!(self.view, View::Settings | View::Notifications)
                                    && self.overlay_return_view == View::Notes);
                            for note in &group.notes {
                                let selected = notes_underlay
                                    && current_path.as_deref() == Some(note.path.as_str())
                                    && !self.workspace.is_active_empty();
                                let needs_review = review_items.iter().any(|item| {
                                    item.path.as_deref() == Some(note.path.as_str())
                                        && matches!(
                                            item.category,
                                            ReviewCategory::ReviewDue
                                                | ReviewCategory::Unverified
                                                | ReviewCategory::Expired
                                                | ReviewCategory::Inactive
                                                | ReviewCategory::Untrusted
                                                | ReviewCategory::Unmanaged
                                        )
                                });
                                let note_rect = Rect::from_min_size(
                                    ui.cursor().min,
                                    Vec2::new(tree_rect.width(), 32.0),
                                );
                                let note_resp = ui.allocate_rect(note_rect, Sense::click());
                                // `on_hover_cursor` below (after `clicked`) returns
                                // the consumed response, so read pressed now.
                                let note_pressed = note_resp.is_pointer_button_down_on();
                                if selected {
                                    ui.painter().rect_filled(
                                        note_rect,
                                        CornerRadius::same(6),
                                        Color32::from_rgba_unmultiplied(
                                            255,
                                            255,
                                            255,
                                            if note_pressed { 38 } else { 25 },
                                        ),
                                    );
                                } else if note_resp.hovered() || note_pressed {
                                    ui.painter().rect_filled(
                                        note_rect,
                                        CornerRadius::same(6),
                                        Color32::from_rgba_unmultiplied(
                                            255,
                                            255,
                                            255,
                                            if note_pressed { 26 } else { 10 },
                                        ),
                                    );
                                }
                                if needs_review {
                                    Icon::ShieldAlert.paint(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            Pos2::new(
                                                note_rect.left() + 14.0,
                                                note_rect.center().y,
                                            ),
                                            Vec2::splat(15.0),
                                        ),
                                        if selected { TEXT_SOFT } else { MUTED },
                                        1.4,
                                    );
                                }
                                let title = fit_text(
                                    ui,
                                    &note.title,
                                    12.0,
                                    if selected {
                                        family_medium()
                                    } else {
                                        family_regular()
                                    },
                                    note_rect.width() - 38.0,
                                );
                                ui.painter().text(
                                    Pos2::new(note_rect.left() + 28.0, note_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    title,
                                    FontId::new(
                                        12.0,
                                        if selected {
                                            family_medium()
                                        } else {
                                            family_regular()
                                        },
                                    ),
                                    if selected {
                                        Color32::from_rgb(246, 246, 246)
                                    } else {
                                        MUTED
                                    },
                                );
                                let needs = if needs_review { " · 需要评审" } else { "" };
                                let note_clicked = note_resp.clicked();
                                if note_pressed {
                                    press_feedback(ui, note_rect, 6, &note_resp);
                                }
                                let _ = note_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(format!("{}{}", note.title, needs));
                                if note_clicked {
                                    open_note_path = Some(note.path.clone());
                                }
                            }
                        }
                        ui.add_space(8.0);
                    });
            },
        );

        // AI access card (footer).
        let ai_resp = ui.interact(
            footer_rect,
            egui::Id::unique("sidebar_ai_access"),
            Sense::click(),
        );
        let ai_hovered = hand_cursor(ui, &ai_resp);
        let ai_pressed = ai_resp.is_pointer_button_down_on();
        ui.painter().rect_filled(
            footer_rect,
            CornerRadius::same(12),
            if ai_pressed {
                Color32::from_rgb(39, 39, 39)
            } else if self.workspace.ai_access_open {
                Color32::from_rgb(32, 32, 32)
            } else if ai_hovered {
                Color32::from_rgb(28, 28, 28)
            } else {
                Color32::from_rgb(22, 22, 22)
            },
        );
        ui.painter().rect_filled(
            Rect::from_min_size(footer_rect.min, Vec2::new(width, 1.0)),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(255, 255, 255, 12),
        );
        let orb = Pos2::new(footer_rect.left() + 24.0, footer_rect.center().y);
        ui.painter()
            .circle_filled(orb, 14.0, Color32::from_rgb(35, 35, 35));
        Icon::Sparkle.paint(
            ui.painter(),
            Rect::from_center_size(orb, Vec2::splat(14.0)),
            TEXT_SOFT,
            0.0,
        );
        ui.painter().text(
            Pos2::new(footer_rect.left() + 48.0, footer_rect.center().y - 7.0),
            Align2::LEFT_CENTER,
            "AI 可读",
            FontId::new(12.0, family_medium()),
            TEXT_SOFT,
        );
        let settings = self.runtime.settings();
        let access_sub = if self.http_status.running {
            if settings.http.write_enabled {
                "可写 · 本机 HTTP"
            } else {
                "只读 · 本机 HTTP"
            }
        } else {
            "只读 · 本机 MCP"
        };
        ui.painter().text(
            Pos2::new(footer_rect.left() + 48.0, footer_rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            access_sub,
            FontId::new(11.0, family_regular()),
            FAINT,
        );
        Icon::ChevronRight.paint(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(footer_rect.right() - 14.0, footer_rect.center().y),
                Vec2::splat(12.0),
            ),
            FAINT,
            1.5,
        );
        let ai_clicked = ai_resp.clicked();
        if ai_pressed {
            press_feedback(ui, footer_rect, 12, &ai_resp);
        }
        let _ = ai_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        self.workspace.ai_button_rect = Some([
            footer_rect.left(),
            footer_rect.top(),
            footer_rect.right(),
            footer_rect.bottom(),
        ]);

        if let Some(key) = toggle_group {
            if self.workspace.group_open.contains(&key) {
                self.workspace.group_open.remove(&key);
            } else {
                self.workspace.group_open.insert(key);
            }
        }
        if let Some(path) = open_note_path {
            self.workspace_open_note_from_tree(&path);
        }
        if graph_clicked {
            self.workspace_open_graph_tab();
        }
        if ai_clicked {
            self.workspace.ai_access_open = !self.workspace.ai_access_open;
            self.workspace.filter_popup_open = false;
            self.workspace.tab_menu_open = false;
            self.workspace.search.open = false;
        }
    }

    fn workspace_open_note_from_tree(&mut self, path: &str) {
        if let Some(id) = self
            .workspace
            .tabs
            .iter()
            .find(|tab| matches!(&tab.kind, TabKind::Note { path: p } if p == path))
            .map(|tab| tab.id)
        {
            self.workspace_activate_tab(id);
            return;
        }
        let title = self
            .all_items
            .iter()
            .find(|item| item.path == path)
            .map(|item| item.title.clone())
            .unwrap_or_default();
        self.workspace_open_note_path(path, &title);
    }

    // ------------------------------------------------------------------
    // Overlays above the workspace: filter popup, tab manager, access card
    // ------------------------------------------------------------------
    pub(crate) fn render_workspace_overlays(&mut self, ctx: &egui::Context) {
        if matches!(self.view, View::Settings | View::Notifications) {
            self.workspace.filter_popup_open = false;
            self.workspace.ai_access_open = false;
            self.workspace.tab_menu_open = false;
            self.workspace.search.open = false;
            return;
        }
        self.render_tab_context_menu(ctx);
        self.render_filter_popup(ctx);
        self.render_tab_manager_popup(ctx);
        self.render_ai_access_popup(ctx);
        self.render_search_popup(ctx);
    }

    fn render_tab_context_menu(&mut self, ctx: &egui::Context) {
        let Some((tab_id, anchor)) = self.workspace.tab_context else {
            return;
        };
        let screen = ctx.content_rect();
        let tabs = self.workspace.tabs.clone();
        let tab_index = tabs.iter().position(|tab| tab.id == tab_id);
        let Some(index) = tab_index else {
            self.workspace.tab_context = None;
            return;
        };
        let has_right = index + 1 < tabs.len();
        let has_others = tabs.len() > 1;
        let has_closed = !self.workspace.closed_tabs.is_empty();
        let width = 204.0;
        let item_h = 30.0;
        let rows = 5usize;
        let height = 8.0 * 2.0 + item_h * rows as f32 + 9.0 + 2.0;
        let x = anchor[0].clamp(8.0, (screen.right() - width - 8.0).max(8.0));
        let y = (anchor[1] + 4.0).clamp(8.0, (screen.bottom() - height - 8.0).max(8.0));
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, height));

        let mut outside_clicked = false;
        egui::Area::new(egui::Id::unique("tab_context_outside"))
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
        let mut action: Option<&'static str> = None;
        egui::Area::new(egui::Id::unique("tab_context_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(32, 32, 32))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 160),
                    })
                    .inner_margin(egui::Margin::symmetric(8, 8));
                frame.show(ui, |ui| {
                    ui.set_width(width - 16.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let row = |ui: &mut egui::Ui, label: &str, enabled: bool| -> bool {
                        let (r, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 28.0),
                            if enabled {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        let hovered = enabled && hand_cursor(ui, &resp);
                        let pressed = enabled && resp.is_pointer_button_down_on();
                        if hovered || pressed {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(6),
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if pressed { 32 } else { 18 },
                                ),
                            );
                        }
                        ui.painter().text(
                            Pos2::new(r.left() + 8.0, r.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::new(12.0, family_regular()),
                            if enabled {
                                if hovered || pressed { TEXT } else { TEXT_SOFT }
                            } else {
                                Color32::from_rgb(98, 98, 98)
                            },
                        );
                        if pressed {
                            press_feedback(ui, r, 6, &resp);
                        }
                        enabled && resp.clicked()
                    };
                    if row(ui, "关闭标签页", true) {
                        action = Some("close");
                    }
                    if row(ui, "关闭其它标签页", has_others) {
                        action = Some("close-others");
                    }
                    if row(ui, "关闭右侧标签页", has_right) {
                        action = Some("close-right");
                    }
                    ui.add_space(3.0);
                    let (sep, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(sep, 0.0, DIVIDER);
                    ui.add_space(3.0);
                    if row(ui, "新建笔记", true) {
                        action = Some("new-note");
                    }
                    if row(ui, "重新打开已关闭的标签页", has_closed) {
                        action = Some("reopen");
                    }
                });
            });
        let esc = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if outside_clicked || esc {
            self.workspace.tab_context = None;
            return;
        }
        let Some(action) = action else {
            return;
        };
        self.workspace.tab_context = None;
        match action {
            "close" => self.workspace_close_tab(tab_id),
            "close-others" => {
                if self.workspace.active_tab != Some(tab_id) {
                    self.workspace_activate_tab(tab_id);
                    if self.workspace.active_tab != Some(tab_id) {
                        return;
                    }
                }
                let others: Vec<u64> = self
                    .workspace
                    .tabs
                    .iter()
                    .filter(|tab| tab.id != tab_id)
                    .map(|tab| tab.id)
                    .collect();
                for id in others {
                    self.workspace.remove_tab(id);
                }
            }
            "close-right" => {
                let right: Vec<u64> = self
                    .workspace
                    .tabs
                    .iter()
                    .skip(index + 1)
                    .map(|tab| tab.id)
                    .collect();
                for id in right.into_iter().rev() {
                    self.workspace_close_tab(id);
                }
            }
            "new-note" => self.workspace_new_note(),
            "reopen" => self.reopen_closed_tab(),
            _ => {}
        }
    }

    fn render_filter_popup(&mut self, ctx: &egui::Context) {
        let pointer = ctx.pointer_latest_pos();
        let open = self.workspace.filter_popup_open;
        let lib_visible = self.workspace.library_visible;
        if !open || !lib_visible {
            self.workspace.filter_sub_hovered = false;
            return;
        }
        let Some(anchor) = self.workspace.filter_button_rect else {
            return;
        };
        let anchor = Rect::from_min_max(
            Pos2::new(anchor[0], anchor[1]),
            Pos2::new(anchor[2], anchor[3]),
        );
        let screen = ctx.content_rect();
        let counts = review_counts(&self.review.items, self.all_items.len());
        let main_rect = Rect::from_min_size(
            Pos2::new((anchor.right() - 200.0).max(12.0), anchor.bottom() + 6.0),
            Vec2::new(200.0, 95.0),
        );
        let row_height = 30.0;
        let parent_row_rect = Rect::from_min_size(
            Pos2::new(main_rect.left() + 6.0, main_rect.top() + 30.0 + row_height),
            Vec2::new(main_rect.width() - 12.0, row_height),
        );
        let selected_secondary = secondary_index(self.workspace.filter);
        let sub_rect = {
            let mut x = main_rect.right() + 6.0;
            if x + 186.0 > screen.right() - 8.0 {
                x = (main_rect.left() - 6.0 - 186.0).max(8.0);
            }
            let y = (parent_row_rect.top())
                .min(screen.bottom() - 8.0 - 185.0)
                .max(screen.top() + 8.0);
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(186.0, 185.0))
        };
        // Keyboard model: ArrowUp/Down move inside the active column,
        // ArrowRight opens the secondary review menu from “仅显示评审”,
        // ArrowLeft returns to it, Enter chooses, Esc/outside closes.
        let main_focus = self.workspace.filter_kb_main.unwrap_or_else(|| {
            if self.workspace.filter == SidebarFilter::All {
                0
            } else {
                1
            }
        });
        self.workspace.filter_kb_main = Some(main_focus.min(1));
        let mut sub_focus = self.workspace.filter_kb_sub.map(|i| i.min(4));
        let arrow_down =
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let arrow_up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let arrow_right =
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight));
        let arrow_left =
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft));
        let home = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Home));
        let end = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::End));
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let esc_pressed =
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let pointer_in_sub_family =
            pointer.is_some_and(|p| parent_row_rect.contains(p) || sub_rect.contains(p));
        if pointer_in_sub_family {
            self.workspace.filter_kb_sub_suppressed = false;
        }
        if arrow_right && sub_focus.is_none() && self.workspace.filter_kb_main == Some(1) {
            sub_focus = Some(selected_secondary.unwrap_or(0));
            self.workspace.filter_kb_sub_suppressed = false;
        }
        if arrow_left && sub_focus.is_some() {
            sub_focus = None;
            self.workspace.filter_kb_main = Some(1);
            self.workspace.filter_kb_sub_suppressed = true;
        }
        if arrow_down || arrow_up || home || end {
            if let Some(index) = sub_focus {
                let next = if home {
                    0
                } else if end {
                    4
                } else if arrow_down {
                    (index + 1) % 5
                } else {
                    (index + 4) % 5
                };
                sub_focus = Some(next);
            } else {
                let index = self.workspace.filter_kb_main.unwrap_or(0);
                let toggled = if home {
                    0
                } else if end {
                    1
                } else {
                    1usize.saturating_sub(index)
                };
                self.workspace.filter_kb_main = Some(toggled);
            }
        }
        self.workspace.filter_kb_sub = sub_focus;
        let show_sub = !self.workspace.filter_kb_sub_suppressed
            && (selected_secondary.is_some()
                || pointer_in_sub_family
                || self.workspace.filter_sub_hovered
                || sub_focus.is_some());
        if esc_pressed {
            if sub_focus.is_some() {
                // First Escape in the secondary column returns to the
                // “仅显示评审” row and hides the column without closing the menu.
                self.workspace.filter_kb_sub = None;
                self.workspace.filter_kb_main = Some(1);
                self.workspace.filter_kb_sub_suppressed = true;
                self.workspace.filter_sub_hovered = false;
            } else {
                self.workspace.filter_popup_open = false;
                self.workspace.filter_sub_hovered = false;
                self.workspace.filter_kb_main = None;
                self.workspace.filter_kb_sub = None;
                self.workspace.filter_kb_sub_suppressed = false;
            }
            ctx.request_repaint();
            return;
        }
        if enter {
            let chosen = if let Some(index) = sub_focus {
                category_for_secondary(index)
            } else if self.workspace.filter_kb_main == Some(0) {
                SidebarFilter::All
            } else {
                SidebarFilter::Review
            };
            self.workspace.filter = chosen;
            self.workspace.filter_popup_open = false;
            self.workspace.filter_sub_hovered = false;
            self.workspace.filter_kb_main = None;
            self.workspace.filter_kb_sub = None;
            self.workspace.filter_kb_sub_suppressed = false;
            ctx.request_repaint();
            return;
        }

        // Transparent scrim: outside clicks close the whole family.
        let mut outside_clicked = false;
        egui::Area::new(egui::Id::unique("filter_popup_outside"))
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

        let mut choose: Option<SidebarFilter> = None;
        egui::Area::new(egui::Id::unique("filter_popup_main"))
            .order(egui::Order::Foreground)
            .fixed_pos(main_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(main_rect.size());
                ui.set_max_size(main_rect.size());
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(32, 32, 32))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                    })
                    .inner_margin(egui::Margin::ZERO);
                frame.show(ui, |ui| {
                    ui.set_min_size(main_rect.size());
                    ui.set_max_size(main_rect.size());
                    let origin = ui.max_rect().min;
                    let title_pos = origin + Vec2::new(12.0, 15.0);
                    ui.painter().text(
                        title_pos,
                        Align2::LEFT_CENTER,
                        "筛选笔记",
                        FontId::new(10.0, family_regular()),
                        FAINT,
                    );
                    let rows = [
                        (0usize, "全部笔记", Icon::List, counts.all),
                        (1usize, "仅显示评审", Icon::ListChecks, counts.review),
                    ];
                    for (index, label, icon, count) in rows {
                        let row = Rect::from_min_size(
                            origin + Vec2::new(6.0, 30.0 + index as f32 * row_height),
                            Vec2::new(main_rect.width() - 12.0, row_height),
                        );
                        let resp = ui.interact(
                            row,
                            egui::Id::unique(("filter_main_row", index)),
                            Sense::click(),
                        );
                        let pointer_hovered = hand_cursor(ui, &resp);
                        let pressed = resp.is_pointer_button_down_on();
                        let selected = if index == 0 {
                            self.workspace.filter == SidebarFilter::All
                        } else {
                            self.workspace.filter.is_review()
                        };
                        let hovered = pointer_hovered
                            || (self.workspace.filter_kb_sub.is_none()
                                && self.workspace.filter_kb_main == Some(index));
                        if hovered || pressed {
                            ui.painter().rect_filled(
                                row,
                                CornerRadius::same(6),
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if pressed { 32 } else { 18 },
                                ),
                            );
                        }
                        icon.paint(
                            ui.painter(),
                            Rect::from_center_size(
                                Pos2::new(row.left() + 16.0, row.center().y),
                                Vec2::splat(14.0),
                            ),
                            if selected || hovered || pressed {
                                TEXT_SOFT
                            } else {
                                MUTED
                            },
                            1.45,
                        );
                        ui.painter().text(
                            Pos2::new(row.left() + 30.0, row.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::new(
                                11.0,
                                if selected {
                                    family_medium()
                                } else {
                                    family_regular()
                                },
                            ),
                            if selected || hovered || pressed {
                                TEXT
                            } else {
                                TEXT_SOFT
                            },
                        );
                        if selected {
                            Icon::Check.paint(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(row.right() - 14.0, row.center().y),
                                    Vec2::splat(12.0),
                                ),
                                TEXT_SOFT,
                                1.5,
                            );
                        } else {
                            paint_count_badge(
                                ui.painter(),
                                row.right() - 10.0,
                                row.center().y,
                                count,
                            );
                        }
                        if resp.clicked() {
                            choose = Some(if index == 0 {
                                SidebarFilter::All
                            } else {
                                SidebarFilter::Review
                            });
                        }
                        if pressed {
                            press_feedback(ui, row, 6, &resp);
                        }
                    }
                });
            });

        let mut choose_secondary: Option<SidebarFilter> = None;
        if show_sub {
            egui::Area::new(egui::Id::unique("filter_popup_sub"))
                .order(egui::Order::Foreground)
                .fixed_pos(sub_rect.min)
                .interactable(true)
                .show(ctx, |ui| {
                    ui.set_min_size(sub_rect.size());
                    ui.set_max_size(sub_rect.size());
                    let frame = egui::Frame::NONE
                        .fill(Color32::from_rgb(32, 32, 32))
                        .corner_radius(CornerRadius::same(12))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 18],
                            blur: 48,
                            spread: 0,
                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                        })
                        .inner_margin(egui::Margin::ZERO);
                    frame.show(ui, |ui| {
                        ui.set_min_size(sub_rect.size());
                        ui.set_max_size(sub_rect.size());
                        let origin = ui.max_rect().min;
                        ui.painter().text(
                            origin + Vec2::new(12.0, 16.0),
                            Align2::LEFT_CENTER,
                            "评审显示分类",
                            FontId::new(10.0, family_regular()),
                            FAINT,
                        );
                        let labels = ["待复核", "未核实", "已过期", "非活跃", "断链/引用"];
                        let icons = [
                            Icon::ShieldExclaim,
                            Icon::ShieldPlus,
                            Icon::Clock,
                            Icon::Folder,
                            Icon::Link,
                        ];
                        let counts = counts.secondary();
                        for i in 0..5 {
                            let row = Rect::from_min_size(
                                origin + Vec2::new(6.0, 32.0 + i as f32 * row_height),
                                Vec2::new(sub_rect.width() - 12.0, row_height),
                            );
                            let resp = ui.interact(
                                row,
                                egui::Id::unique(("filter_sub_row", i)),
                                Sense::click(),
                            );
                            let pointer_hovered = hand_cursor(ui, &resp);
                            let pressed = resp.is_pointer_button_down_on();
                            let filter = category_for_secondary(i);
                            let selected = self.workspace.filter == filter;
                            let hovered =
                                pointer_hovered || self.workspace.filter_kb_sub == Some(i);
                            if hovered || pressed {
                                ui.painter().rect_filled(
                                    row,
                                    CornerRadius::same(6),
                                    Color32::from_rgba_unmultiplied(
                                        255,
                                        255,
                                        255,
                                        if pressed { 32 } else { 18 },
                                    ),
                                );
                            }
                            icons[i].paint(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(row.left() + 16.0, row.center().y),
                                    Vec2::splat(14.0),
                                ),
                                if selected || hovered || pressed {
                                    TEXT_SOFT
                                } else {
                                    MUTED
                                },
                                1.45,
                            );
                            ui.painter().text(
                                Pos2::new(row.left() + 30.0, row.center().y),
                                Align2::LEFT_CENTER,
                                labels[i],
                                FontId::new(
                                    11.0,
                                    if selected {
                                        family_medium()
                                    } else {
                                        family_regular()
                                    },
                                ),
                                if selected || hovered || pressed {
                                    TEXT
                                } else {
                                    TEXT_SOFT
                                },
                            );
                            if selected {
                                Icon::Check.paint(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        Pos2::new(row.right() - 14.0, row.center().y),
                                        Vec2::splat(12.0),
                                    ),
                                    TEXT_SOFT,
                                    1.5,
                                );
                            } else {
                                paint_count_badge(
                                    ui.painter(),
                                    row.right() - 10.0,
                                    row.center().y,
                                    counts[i],
                                );
                            }
                            if resp.clicked() {
                                choose_secondary = Some(filter);
                            }
                            if pressed {
                                press_feedback(ui, row, 6, &resp);
                            }
                        }
                    });
                });
        }
        // Remember whether the pointer is currently in the submenu; this is
        // the only memory needed for the hover-bridge across the 6 px gap.
        self.workspace.filter_sub_hovered = show_sub
            && pointer.is_some_and(|p| sub_rect.contains(p) || parent_row_rect.contains(p));

        if let Some(filter) = choose.or(choose_secondary) {
            self.workspace.filter = filter;
            self.workspace.filter_popup_open = false;
            self.workspace.filter_sub_hovered = false;
            self.workspace.filter_kb_main = None;
            self.workspace.filter_kb_sub = None;
            self.workspace.filter_kb_sub_suppressed = false;
            ctx.request_repaint();
        } else if outside_clicked {
            self.workspace.filter_popup_open = false;
            self.workspace.filter_sub_hovered = false;
            self.workspace.filter_kb_main = None;
            self.workspace.filter_kb_sub = None;
            self.workspace.filter_kb_sub_suppressed = false;
        }
    }

    fn render_tab_manager_popup(&mut self, ctx: &egui::Context) {
        if !self.workspace.tab_menu_open {
            return;
        }
        let Some(anchor) = self.workspace.tab_menu_anchor else {
            return;
        };
        let screen = ctx.content_rect();
        let tabs = self.workspace.tabs.clone();
        let has_closed = !self.workspace.closed_tabs.is_empty();
        let can_close_others = tabs.len() > 1;
        let height = 92.0
            + tabs.len() as f32 * 32.0
            + if can_close_others { 30.0 } else { 0.0 }
            + if has_closed { 30.0 } else { 0.0 };
        let width = 280.0;
        let x = (anchor[2] + 6.0 - width).clamp(8.0, (screen.right() - width - 8.0).max(8.0));
        let y = (anchor[3] + 4.0).min((screen.bottom() - height - 8.0).max(8.0));
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, height));

        let mut outside_clicked = false;
        egui::Area::new(egui::Id::unique("tab_manager_outside"))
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

        let pointer = ctx.pointer_latest_pos();
        let mut action: Option<u64> = None;
        let mut close_action: Option<u64> = None;
        let mut new_note = false;
        let mut reopen = false;
        let mut new_empty = false;
        let mut close_others = false;
        egui::Area::new(egui::Id::unique("tab_manager_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(36, 36, 36))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 160),
                    })
                    .inner_margin(egui::Margin::ZERO);
                frame.show(ui, |ui| {
                    ui.set_min_size(rect.size());
                    ui.set_max_size(rect.size());
                    let origin = ui.max_rect().min;
                    let mut row_y = 8.0;
                    let new_rect = Rect::from_min_size(
                        origin + Vec2::new(6.0, row_y),
                        Vec2::new(width - 12.0, 30.0),
                    );
                    let nr =
                        ui.interact(new_rect, egui::Id::unique("tab_new_note"), Sense::click());
                    let nr_hovered = hand_cursor(ui, &nr);
                    let nr_pressed = nr.is_pointer_button_down_on();
                    if nr_hovered || nr_pressed {
                        ui.painter().rect_filled(
                            new_rect,
                            CornerRadius::same(6),
                            Color32::from_rgba_unmultiplied(
                                255,
                                255,
                                255,
                                if nr_pressed { 32 } else { 18 },
                            ),
                        );
                    }
                    Icon::FilePlus.paint(
                        ui.painter(),
                        Rect::from_center_size(
                            Pos2::new(new_rect.left() + 16.0, new_rect.center().y),
                            Vec2::splat(14.0),
                        ),
                        if nr_hovered || nr_pressed {
                            TEXT
                        } else {
                            MUTED
                        },
                        1.4,
                    );
                    ui.painter().text(
                        Pos2::new(new_rect.left() + 30.0, new_rect.center().y),
                        Align2::LEFT_CENTER,
                        "新建笔记",
                        FontId::new(12.0, family_medium()),
                        if nr_hovered || nr_pressed {
                            TEXT
                        } else {
                            TEXT_SOFT
                        },
                    );
                    if nr_pressed {
                        press_feedback(ui, new_rect, 6, &nr);
                    }
                    if nr.clicked() {
                        new_note = true;
                    }
                    row_y += 34.0;
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            origin + Vec2::new(10.0, row_y),
                            Vec2::new(width - 20.0, 1.0),
                        ),
                        0.0,
                        DIVIDER,
                    );
                    row_y += 4.0;
                    for tab in &tabs {
                        let row = Rect::from_min_size(
                            origin + Vec2::new(6.0, row_y),
                            Vec2::new(width - 12.0, 30.0),
                        );
                        let resp = ui.interact(
                            row,
                            egui::Id::unique(("tab_mgr_row", tab.id)),
                            Sense::click(),
                        );
                        let row_hovered = hand_cursor(ui, &resp);
                        let row_pressed = resp.is_pointer_button_down_on();
                        let selected = self.workspace.active_tab == Some(tab.id);
                        if row_hovered || row_pressed || selected {
                            ui.painter().rect_filled(
                                row,
                                CornerRadius::same(6),
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if row_pressed {
                                        34
                                    } else if selected {
                                        22
                                    } else {
                                        14
                                    },
                                ),
                            );
                        }
                        let icon = match &tab.kind {
                            TabKind::Note { .. } => Icon::FileText,
                            TabKind::Graph => Icon::Graph,
                            TabKind::Empty => Icon::FileText,
                        };
                        icon.paint(
                            ui.painter(),
                            Rect::from_center_size(
                                Pos2::new(row.left() + 16.0, row.center().y),
                                Vec2::splat(14.0),
                            ),
                            if selected || row_pressed || row_hovered {
                                TEXT_SOFT
                            } else {
                                MUTED
                            },
                            1.4,
                        );
                        let title =
                            fit_text(ui, &tab.title, 12.0, family_regular(), row.width() - 56.0);
                        ui.painter().text(
                            Pos2::new(row.left() + 30.0, row.center().y),
                            Align2::LEFT_CENTER,
                            title,
                            FontId::new(12.0, family_regular()),
                            if selected || row_pressed || row_hovered {
                                TEXT
                            } else {
                                TEXT_SOFT
                            },
                        );
                        let x_rect = Rect::from_center_size(
                            Pos2::new(row.right() - 14.0, row.center().y),
                            Vec2::splat(22.0),
                        );
                        let xr = ui.interact(
                            x_rect,
                            egui::Id::unique(("tab_mgr_close", tab.id)),
                            Sense::click(),
                        );
                        let xr_hovered = hand_cursor(ui, &xr);
                        let xr_pressed = xr.is_pointer_button_down_on();
                        if xr_hovered || xr_pressed {
                            ui.painter().rect_filled(
                                x_rect,
                                CornerRadius::same(5),
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if xr_pressed { 42 } else { 28 },
                                ),
                            );
                        }
                        Icon::X.paint(
                            ui.painter(),
                            Rect::from_center_size(x_rect.center(), Vec2::splat(9.5)),
                            if xr_hovered || xr_pressed {
                                TEXT
                            } else {
                                FAINT
                            },
                            1.6,
                        );
                        if xr.clicked() {
                            close_action = Some(tab.id);
                        } else if resp.clicked() {
                            action = Some(tab.id);
                        }
                        if row_pressed {
                            press_feedback(ui, row, 6, &resp);
                        }
                        row_y += 32.0;
                    }
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            origin + Vec2::new(10.0, row_y + 2.0),
                            Vec2::new(width - 20.0, 1.0),
                        ),
                        0.0,
                        DIVIDER,
                    );
                    row_y += 7.0;
                    let empty_rect = Rect::from_min_size(
                        origin + Vec2::new(6.0, row_y),
                        Vec2::new(width - 12.0, 28.0),
                    );
                    let er = ui.interact(
                        empty_rect,
                        egui::Id::unique("tab_mgr_new_empty"),
                        Sense::click(),
                    );
                    let er_hovered = hand_cursor(ui, &er);
                    let er_pressed = er.is_pointer_button_down_on();
                    if er_hovered || er_pressed {
                        ui.painter().rect_filled(
                            empty_rect,
                            CornerRadius::same(6),
                            Color32::from_rgba_unmultiplied(
                                255,
                                255,
                                255,
                                if er_pressed { 28 } else { 14 },
                            ),
                        );
                    }
                    ui.painter().text(
                        Pos2::new(empty_rect.left() + 14.0, empty_rect.center().y),
                        Align2::LEFT_CENTER,
                        "＋ 新建空标签页",
                        FontId::new(11.5, family_regular()),
                        if er_hovered || er_pressed {
                            TEXT_SOFT
                        } else {
                            MUTED
                        },
                    );
                    if er_pressed {
                        press_feedback(ui, empty_rect, 6, &er);
                    }
                    if er.clicked() {
                        new_empty = true;
                    }
                    let mut bottom_y = row_y + 30.0;
                    if can_close_others {
                        let others_rect = Rect::from_min_size(
                            origin + Vec2::new(6.0, bottom_y),
                            Vec2::new(width - 12.0, 28.0),
                        );
                        let or = ui.interact(
                            others_rect,
                            egui::Id::unique("tab_mgr_close_others"),
                            Sense::click(),
                        );
                        let or_hovered = hand_cursor(ui, &or);
                        let or_pressed = or.is_pointer_button_down_on();
                        if or_hovered || or_pressed {
                            ui.painter().rect_filled(
                                others_rect,
                                CornerRadius::same(6),
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if or_pressed { 28 } else { 14 },
                                ),
                            );
                        }
                        ui.painter().text(
                            Pos2::new(others_rect.left() + 14.0, others_rect.center().y),
                            Align2::LEFT_CENTER,
                            "关闭其它标签页",
                            FontId::new(11.5, family_regular()),
                            if or_hovered || or_pressed {
                                TEXT_SOFT
                            } else {
                                MUTED
                            },
                        );
                        if or_pressed {
                            press_feedback(ui, others_rect, 6, &or);
                        }
                        if or.clicked() {
                            close_others = true;
                        }
                        bottom_y += 30.0;
                    }
                    if has_closed {
                        let reopen_rect = Rect::from_min_size(
                            origin + Vec2::new(6.0, bottom_y),
                            Vec2::new(width - 12.0, 28.0),
                        );
                        let rr = ui.interact(
                            reopen_rect,
                            egui::Id::unique("tab_mgr_reopen"),
                            Sense::click(),
                        );
                        let rr_hovered = hand_cursor(ui, &rr);
                        let rr_pressed = rr.is_pointer_button_down_on();
                        if rr_hovered || rr_pressed {
                            ui.painter().rect_filled(
                                reopen_rect,
                                CornerRadius::same(6),
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if rr_pressed { 28 } else { 14 },
                                ),
                            );
                        }
                        ui.painter().text(
                            Pos2::new(reopen_rect.left() + 14.0, reopen_rect.center().y),
                            Align2::LEFT_CENTER,
                            "重新打开已关闭的标签页",
                            FontId::new(11.5, family_regular()),
                            if rr_hovered || rr_pressed {
                                TEXT_SOFT
                            } else {
                                MUTED
                            },
                        );
                        if rr_pressed {
                            press_feedback(ui, reopen_rect, 6, &rr);
                        }
                        if rr.clicked() {
                            reopen = true;
                        }
                    }
                });
            });
        let _ = pointer;
        let esc = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if new_note {
            self.workspace.tab_menu_open = false;
            self.workspace_new_note();
        } else if new_empty {
            self.workspace.tab_menu_open = false;
            self.workspace_new_empty_tab();
        } else if reopen {
            self.workspace.tab_menu_open = false;
            self.reopen_closed_tab();
        } else if let Some(id) = close_action {
            self.workspace.tab_menu_open = false;
            self.workspace_close_tab(id);
        } else if let Some(id) = action {
            self.workspace.tab_menu_open = false;
            self.workspace_activate_tab(id);
        } else if close_others {
            let active = self.workspace.active_tab;
            let ids: Vec<u64> = self
                .workspace
                .tabs
                .iter()
                .filter(|tab| Some(tab.id) != active)
                .map(|tab| tab.id)
                .collect();
            for id in ids {
                self.workspace.remove_tab(id);
            }
            self.workspace.tab_menu_open = false;
        } else if outside_clicked || esc {
            self.workspace.tab_menu_open = false;
        }
    }

    fn reopen_closed_tab(&mut self) {
        let Some(entry) = self.workspace.closed_tabs.pop() else {
            return;
        };
        match &entry.kind {
            TabKind::Graph => {
                let id = self.workspace.ensure_graph_tab();
                self.workspace_activate_tab(id);
            }
            TabKind::Empty => {
                self.workspace.add_empty_tab();
            }
            TabKind::Note { path } => {
                self.workspace_open_note_path(path, &entry.title);
            }
        }
    }

    fn render_ai_access_popup(&mut self, ctx: &egui::Context) {
        if !self.workspace.ai_access_open {
            return;
        }
        let Some(anchor) = self.workspace.ai_button_rect else {
            return;
        };
        let screen = ctx.content_rect();
        let width = 300.0;
        let height = 226.0;
        let x = (anchor[2] + 8.0).min(screen.right() - width - 8.0);
        let y = (anchor[1] + anchor[3]) * 0.5 - height * 0.5;
        let y = y.clamp(
            screen.top() + 44.0,
            (screen.bottom() - height - 8.0).max(screen.top() + 44.0),
        );
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, height));
        let mut outside_clicked = false;
        egui::Area::new(egui::Id::unique("ai_access_outside"))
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

        let settings = self.runtime.settings().clone();
        let http_status = self.http_status.clone();
        let mut open_settings = false;
        let mut exit_clicked = false;
        let mut toggle_pause = false;
        egui::Area::new(egui::Id::unique("ai_access_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(32, 32, 32))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 160),
                    })
                    .inner_margin(egui::Margin::symmetric(16, 12));
                frame.show(ui, |ui| {
                    ui.set_min_size(Vec2::new(width - 32.0, height - 24.0));
                    ui.set_max_size(Vec2::new(width - 32.0, height - 24.0));
                    ui.label(bold_text("AI 访问权限", 11.0, FAINT));
                    ui.add_space(2.0);
                    ui.label(bold_text("AI 可读", 14.0, TEXT));
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "MCP 入口默认关闭。stdio 由本地客户端按需拉起；HTTP 由桌面应用托管，默认只读。",
                            )
                            .size(11.0)
                            .color(MUTED),
                        )
                        .wrap(),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("stdio").size(12.0).color(TEXT_SOFT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(if self.stdio_enabled {
                                    format!("已开启 · {}", stdio_mode_label(self.stdio_mode))
                                } else {
                                    "已关闭".to_string()
                                })
                                .size(11.0)
                                .color(MUTED),
                            );
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("本机 HTTP").size(12.0).color(TEXT_SOFT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let status = if http_status.running {
                                if settings.http.write_enabled {
                                    "运行中 · 可写"
                                } else {
                                    "运行中 · 只读"
                                }
                            } else if http_status.error.is_some() {
                                "错误"
                            } else {
                                "已关闭"
                            };
                            ui.label(RichText::new(status).size(11.0).color(MUTED))
                                .on_hover_text(http_status_text(&http_status));
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if text_button(ui, "打开设置", true, true).clicked() {
                            open_settings = true;
                        }
                        let paused = settings.background.patrol.notifications_paused;
                        if ui.add(egui::Button::new(
                            RichText::new(if paused { "继续通知" } else { "暂停通知" })
                                .size(12.0)
                                .color(TEXT_SOFT),
                        )
                        .fill(Color32::from_rgb(48, 48, 48))
                        .corner_radius(8)
                        .min_size(Vec2::new(0.0, 30.0))
                        )
                        .clicked()
                        {
                            toggle_pause = true;
                        }
                    });
                    ui.add_space(2.0);
                    if crate::ui_theme::quiet_button(ui, "退出应用…")
                        .on_hover_text("停止 HTTP、巡检与托盘并退出；有未保存修改时先确认")
                        .clicked()
                    {
                        exit_clicked = true;
                    }
                });
            });
        if open_settings {
            self.workspace.ai_access_open = false;
            self.open_overlay(View::Settings);
        } else if exit_clicked {
            self.workspace.ai_access_open = false;
            self.request_exit(ctx);
        } else if toggle_pause {
            self.toggle_notifications_paused();
        } else if outside_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.workspace.ai_access_open = false;
        }
    }

    // ------------------------------------------------------------------
    // New note and save/discard confirmations in the dark modal language
    // ------------------------------------------------------------------
    pub(crate) fn render_dialogs(&mut self, ctx: &egui::Context) {
        if self.new_note_open {
            let mut create_clicked = false;
            let mut cancel_clicked = false;
            let response = modal(
                ctx,
                egui::Id::unique("new_note_modal"),
                Vec2::new(600.0, 560.0),
                |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.label(bold_text(
                            "新建笔记",
                            14.0,
                            Color32::from_rgb(237, 237, 237),
                        ));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button_sized(ui, Icon::X, 30.0, 16.0, "关闭新建笔记").clicked()
                            {
                                cancel_clicked = true;
                            }
                            ui.add_space(10.0);
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.vertical(|ui| {
                            ui.set_width(552.0);
                            ui.label(RichText::new("标题（必填）").size(12.0).color(TEXT_SOFT));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_note_form.title)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("例如：把知识写进一张网"),
                            );
                            ui.add_space(4.0);
                            ui.label(RichText::new("路径（可选，vault 内 .md 相对路径）").size(12.0).color(TEXT_SOFT));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_note_form.path)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("留空由服务端分配到 notes/<slug>.md"),
                            );
                            ui.add_space(4.0);
                            ui.label(RichText::new("正文（Markdown，不含 frontmatter）").size(12.0).color(TEXT_SOFT));
                            ui.add(
                                egui::TextEdit::multiline(&mut self.new_note_form.body)
                                    .desired_rows(9)
                                    .desired_width(f32::INFINITY)
                                    .code_editor()
                                    .hint_text("正文 Markdown"),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("类型").size(12.0).color(TEXT_SOFT));
                                let mut kind = self.new_note_form.kind;
                                let kind_combo = egui::ComboBox::from_id_salt("new_note_kind")
                                    .selected_text(kind_label(kind))
                                    .show_ui(ui, |ui| {
                                        for candidate in [
                                            note_core::model::NoteKind::Knowledge,
                                            note_core::model::NoteKind::Project,
                                            note_core::model::NoteKind::Log,
                                        ] {
                                            ui.selectable_value(&mut kind, candidate, kind_label(candidate));
                                        }
                                    });
                                let _ = kind_combo
                                    .response
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                self.new_note_form.kind = kind;
                                ui.add_space(8.0);
                                ui.label(RichText::new("标签（逗号分隔）").size(12.0).color(TEXT_SOFT));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_note_form.tags)
                                        .desired_width(170.0)
                                        .hint_text("设计原则, 可靠性"),
                                );
                            });
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new("新笔记默认为未核实、未信任；ID、创建/更新时间、路径由服务端生成；相同提交键的重试是幂等的。")
                                        .size(11.0)
                                        .color(MUTED),
                                )
                                .wrap(),
                            );
                            if let Some(err) = &self.new_note_error {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(err).size(12.0).color(TEXT_SOFT),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if text_button(ui, "创建笔记", true, true).clicked() {
                                    create_clicked = true;
                                }
                                if text_button(ui, "取消", false, true).clicked() {
                                    cancel_clicked = true;
                                }
                            });
                        });
                    });
                },
            );
            if response.close_requested || cancel_clicked {
                self.new_note_open = false;
            }
            if create_clicked {
                self.create_note_from_form();
            }
        }

        if let Some(kind) = self.pending_confirm {
            let mut choice: Option<ConfirmChoice> = None;
            let (title, warning, save_label, discard_label) = match kind {
                PendingConfirm::Exit => (
                    "确认退出应用",
                    "当前笔记有未保存的正文/元数据修改或未解决的冲突。请选择保存并退出、放弃修改并退出，或取消。保存失败（含冲突）时不会退出，本地内容保留。",
                    "保存并退出",
                    "放弃修改并退出",
                ),
                PendingConfirm::Reload => (
                    "确认重新加载",
                    "重新加载会丢弃本地未保存的正文/元数据草稿（或未解决的冲突）。请选择保存并重新加载、放弃修改并重新加载，或取消。保存失败时不会重新加载，本地内容保留。",
                    "保存并重新加载",
                    "放弃修改并重新加载",
                ),
            };
            let response = modal(
                ctx,
                egui::Id::unique("confirm_modal"),
                Vec2::new(520.0, 250.0),
                |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.label(bold_text(title, 16.0, TEXT));
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.vertical(|ui| {
                            ui.set_width(472.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(warning).size(13.0).color(TEXT_SOFT),
                                )
                                .wrap(),
                            );
                            if let Some(err) = &self.pending_confirm_error {
                                ui.add_space(8.0);
                                ui.add(
                                    egui::Label::new(RichText::new(err).size(12.0).color(TEXT))
                                        .wrap(),
                                );
                            }
                            ui.add_space(14.0);
                            ui.horizontal_wrapped(|ui| {
                                if text_button(ui, save_label, true, true).clicked() {
                                    choice = Some(ConfirmChoice::Save);
                                }
                                if text_button(ui, discard_label, false, true).clicked() {
                                    choice = Some(ConfirmChoice::Discard);
                                }
                                if text_button(ui, "取消", false, true).clicked() {
                                    choice = Some(ConfirmChoice::Cancel);
                                }
                            });
                        });
                    });
                },
            );
            if choice.is_none() && response.close_requested {
                choice = Some(ConfirmChoice::Cancel);
            }
            if let Some(choice) = choice {
                self.apply_confirm_choice(ctx, choice);
            }
        }

        // Any transient overlay closes when a blocking dialog opens.
        if self.new_note_open || self.pending_confirm.is_some() {
            self.workspace.filter_popup_open = false;
            self.workspace.ai_access_open = false;
            self.workspace.tab_menu_open = false;
            self.workspace.more_menu_open = false;
            self.workspace.verify_popover_open = false;
        }
    }
}

fn paint_count_badge(painter: &egui::Painter, right: f32, center_y: f32, count: usize) {
    let text = count.to_string();
    let width = (text.chars().count() as f32 * 7.0 + 7.0).max(16.0);
    let rect = Rect::from_min_size(
        Pos2::new(right - width, center_y - 8.0),
        Vec2::new(width, 16.0),
    );
    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(47, 47, 47));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::new(9.0, family_regular()),
        TEXT_SOFT,
    );
}

/// Toolbar toggles are handled after painting the sidebar; split out so the
/// borrow checker sees no overlapping mutable access.
fn x_overlay_flags(app: &mut NoteApp, search_clicked: bool, filter_clicked: bool) {
    if search_clicked {
        app.open_search_popup();
        app.workspace.filter_popup_open = false;
        app.workspace.ai_access_open = false;
        app.workspace.tab_menu_open = false;
    }
    if filter_clicked {
        let was_open = app.workspace.filter_popup_open;
        app.workspace.filter_popup_open = !was_open;
        if !was_open {
            app.workspace.filter_kb_main = Some(if app.workspace.filter == SidebarFilter::All {
                0
            } else {
                1
            });
            app.workspace.filter_kb_sub = None;
            app.workspace.filter_kb_sub_suppressed = false;
        } else {
            app.workspace.filter_kb_main = None;
            app.workspace.filter_kb_sub = None;
            app.workspace.filter_kb_sub_suppressed = false;
        }
        app.workspace.search.open = false;
        app.workspace.ai_access_open = false;
        app.workspace.tab_menu_open = false;
        app.workspace.filter_sub_hovered = false;
    }
}

/// Status messages become quiet transient toasts (not a permanent footer bar).
pub(crate) fn render_status_toast(ctx: &egui::Context, status: Option<&str>) {
    let Some(text) = status else { return };
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let screen = ctx.content_rect();
    let width = 560.0_f32.min(screen.width() - 40.0);
    egui::Area::new(egui::Id::unique("status_toast"))
        .order(egui::Order::Tooltip)
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -22.0))
        .interactable(false)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(Color32::from_rgb(42, 42, 42))
                .corner_radius(CornerRadius::same(8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                })
                .inner_margin(egui::Margin::symmetric(12, 7));
            frame.show(ui, |ui| {
                ui.set_max_width(width);
                ui.add(
                    egui::Label::new(RichText::new(text).size(12.0).color(TEXT_SOFT))
                        .wrap_mode(egui::TextWrapMode::Wrap),
                );
            });
        });
}
