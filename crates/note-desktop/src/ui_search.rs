//! IDEA-style search popup: a single field, live results, arrow-key selection
//! and Enter to open a note. The popup is an in-window overlay with a light
//! scrim; it never resizes or squeezes the library rail.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2,
    text::{LayoutJob, TextFormat},
};

use crate::app::{NoteApp, View};
use crate::browse::{ListQuery, search_notes};
use crate::ui_icons::Icon;
use crate::ui_theme::{
    ACCENT, CANVAS, FAINT, MUTED, TEXT, TEXT_SOFT, family_medium, family_regular, hand_cursor,
    press_feedback,
};
use crate::ui_workspace::{SearchHitView, WorkspaceState, group_label_for};

const SEARCH_MAX_HITS: usize = 40;

impl NoteApp {
    pub(crate) fn open_search_popup(&mut self) {
        self.workspace.search.open = true;
        self.workspace.search.focus_requested = true;
        self.workspace.search.selected = 0;
        self.workspace.search.last_query = None;
        self.workspace.search.query.clear();
        self.workspace.filter_popup_open = false;
        self.workspace.ai_access_open = false;
        self.workspace.more_menu_open = false;
    }

    fn refresh_search_hits(&mut self) {
        let query = self.workspace.search.query.trim().to_string();
        if self.workspace.search.last_query.as_deref() == Some(query.as_str()) {
            return;
        }
        self.workspace.search.last_query = Some(query.clone());
        self.workspace.search.error = None;
        let mut hits: Vec<SearchHitView> = Vec::new();
        if query.is_empty() {
            for item in self.all_items.iter().take(SEARCH_MAX_HITS) {
                hits.push(SearchHitView {
                    path: item.path.clone(),
                    title: item.title.clone(),
                    group: group_label_for(item),
                    snippet: item
                        .summary
                        .clone()
                        .filter(|summary| !summary.trim().is_empty())
                        .unwrap_or_else(|| item.snippet.clone()),
                    crumb: format!("{} · 笔记", group_label_for(item)),
                });
            }
        } else {
            let note = self.note();
            let request = ListQuery {
                text: query.clone(),
                ..ListQuery::default()
            };
            match search_notes(&note, &request) {
                Ok((items, _omitted, _warnings)) => {
                    let lower = query.to_lowercase();
                    let mut items = items;
                    items.sort_by(|a, b| {
                        let a_title = a.title.to_lowercase().contains(&lower);
                        let b_title = b.title.to_lowercase().contains(&lower);
                        b_title.cmp(&a_title).then_with(|| a.title.cmp(&b.title))
                    });
                    for item in items.into_iter().take(SEARCH_MAX_HITS) {
                        hits.push(SearchHitView {
                            path: item.path.clone(),
                            title: item.title.clone(),
                            group: group_label_for(&item),
                            snippet: if item.snippet.trim().is_empty() {
                                item.summary.clone().unwrap_or_default()
                            } else {
                                item.snippet.clone()
                            },
                            crumb: format!("{} · {}", group_label_for(&item), item.path),
                        });
                    }
                }
                Err(err) => {
                    self.workspace.search.error = Some(format!("搜索失败：{err}"));
                }
            }
        }
        self.workspace.search.last_count = hits.len();
        self.workspace.search.hits = hits;
        self.workspace.search.selected = self
            .workspace
            .search
            .selected
            .min(self.workspace.search.hits.len().saturating_sub(1));
    }

    fn open_search_hit(&mut self, index: usize) {
        let Some(hit) = self.workspace.search.hits.get(index).cloned() else {
            return;
        };
        self.workspace.search.open = false;
        if let Some(id) = self
            .workspace
            .tabs
            .iter()
            .find(|tab| matches!(&tab.kind, crate::ui_workspace::TabKind::Note { path } if path == &hit.path))
            .map(|tab| tab.id)
        {
            self.workspace_activate_tab(id);
        } else if self.open_note_by_path(&hit.path, None) {
            self.workspace.update_note_title(&hit.path, &hit.title);
        }
    }

    pub(crate) fn render_search_popup(&mut self, ctx: &egui::Context) {
        let open = self.workspace.search.open;
        if !open {
            return;
        }
        let screen = ctx.content_rect();
        if self.view == View::Settings || self.view == View::Notifications {
            self.workspace.search.open = false;
            return;
        }
        self.refresh_search_hits();

        let width = 600.0_f32.min(screen.width() - 40.0).max(300.0);
        let max_height = 540.0_f32.min(screen.height() - 120.0).max(240.0);
        let top = screen.top() + 86.0;
        let left = screen.center().x - width * 0.5;

        // Dimmed backdrop; only this popup is intentionally scrimmed.
        let mut close = false;
        let mut selected_changed = false;
        egui::Area::new(egui::Id::unique("search_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 130));
                if response.clicked() {
                    close = true;
                }
            });

        let down = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            close = true;
        }
        if down || up {
            let len = self.workspace.search.hits.len();
            if len > 0 {
                if down {
                    self.workspace.search.selected = (self.workspace.search.selected + 1) % len;
                } else {
                    self.workspace.search.selected =
                        (self.workspace.search.selected + len - 1) % len;
                }
                selected_changed = true;
            }
        }
        if enter {
            let selected = self.workspace.search.selected;
            self.open_search_hit(selected);
            ctx.request_repaint();
            return;
        }
        if close {
            self.workspace.search.open = false;
            ctx.request_repaint();
            return;
        }

        let results_height =
            (self.workspace.search.hits.len() as f32 * 64.0).min(max_height - 102.0);
        let height = if self.workspace.search.hits.is_empty() {
            94.0 + 128.0 + 8.0
        } else {
            (94.0 + results_height + 8.0).min(max_height)
        };
        let dialog_rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height));

        egui::Area::new(egui::Id::unique("search_dialog"))
            .order(egui::Order::Foreground)
            .fixed_pos(dialog_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(width, height));
                ui.set_max_size(Vec2::new(width, height));
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(32, 32, 32))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 24],
                        blur: 70,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 170),
                    })
                    .inner_margin(egui::Margin::ZERO);
                frame.show(ui, |ui| {
                    ui.set_min_size(Vec2::new(width, height));
                    ui.set_max_size(Vec2::new(width, height));
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                    // Field.
                    let field_rect = Rect::from_min_size(
                        ui.cursor().min + Vec2::new(10.0, 10.0),
                        Vec2::new(width - 20.0, 46.0),
                    );
                    ui.allocate_rect(field_rect, Sense::hover());
                    ui.painter().rect_filled(
                        field_rect,
                        CornerRadius::same(8),
                        Color32::from_rgb(22, 22, 22),
                    );
                    Icon::Search.paint(
                        ui.painter(),
                        Rect::from_center_size(
                            Pos2::new(field_rect.left() + 19.0, field_rect.center().y),
                            Vec2::splat(17.0),
                        ),
                        MUTED,
                        1.6,
                    );
                    let esc_rect = Rect::from_center_size(
                        Pos2::new(field_rect.right() - 24.0, field_rect.center().y),
                        Vec2::new(32.0, 24.0),
                    );
                    let clear_rect = Rect::from_center_size(
                        Pos2::new(field_rect.right() - 64.0, field_rect.center().y),
                        Vec2::splat(24.0),
                    );
                    let input_rect = Rect::from_min_max(
                        Pos2::new(field_rect.left() + 34.0, field_rect.top() + 2.0),
                        Pos2::new(clear_rect.left() - 4.0, field_rect.bottom() - 2.0),
                    );
                    let mut input_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("search_input_ui")
                            .max_rect(input_rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    let edit = egui::TextEdit::singleline(&mut self.workspace.search.query)
                        .frame(egui::Frame::NONE)
                        .desired_width(input_rect.width())
                        .hint_text("搜索笔记、标签与正文…")
                        .font(FontId::new(14.0, family_regular()))
                        .text_color(TEXT);
                    let response = input_ui.add(edit);
                    if self.workspace.search.focus_requested {
                        response.request_focus();
                        self.workspace.search.focus_requested = false;
                    }
                    let query_changed = response.changed();
                    if query_changed {
                        self.workspace.search.selected = 0;
                    }
                    let clear_visible = !self.workspace.search.query.is_empty();
                    let clear_resp = ui.interact(
                        clear_rect,
                        egui::Id::unique("search_clear"),
                        if clear_visible {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    );
                    let clear_hovered = clear_visible && hand_cursor(ui, &clear_resp);
                    let clear_pressed = clear_visible && clear_resp.is_pointer_button_down_on();
                    let clear_clicked = clear_visible && clear_resp.clicked();
                    if clear_visible {
                        let _ = clear_resp.on_hover_text("清空搜索");
                    }
                    if clear_clicked {
                        self.workspace.search.query.clear();
                        self.workspace.search.selected = 0;
                        self.workspace.search.last_query = None;
                        self.workspace.search.focus_requested = true;
                    }
                    let esc_resp =
                        ui.interact(esc_rect, egui::Id::unique("search_esc"), Sense::click());
                    let esc_hovered = hand_cursor(ui, &esc_resp);
                    let esc_pressed = esc_resp.is_pointer_button_down_on();
                    ui.painter().rect_filled(
                        esc_rect,
                        CornerRadius::same(5),
                        Color32::from_rgba_unmultiplied(
                            255,
                            255,
                            255,
                            if esc_pressed {
                                34
                            } else if esc_hovered {
                                26
                            } else {
                                18
                            },
                        ),
                    );
                    ui.painter().text(
                        esc_rect.center(),
                        Align2::CENTER_CENTER,
                        "Esc",
                        FontId::new(11.0, FontFamily::Monospace),
                        if esc_hovered || esc_pressed {
                            TEXT
                        } else {
                            MUTED
                        },
                    );
                    if esc_resp.clicked() {
                        self.workspace.search.open = false;
                    }
                    if clear_clicked || response.changed() {
                        self.workspace.search.last_query = None;
                        self.workspace.search.open = true;
                    }
                    if !self.workspace.search.query.is_empty() {
                        if clear_hovered || clear_pressed {
                            ui.painter().rect_filled(
                                clear_rect,
                                CornerRadius::same(5),
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if clear_pressed { 30 } else { 16 },
                                ),
                            );
                        }
                        Icon::X.paint(
                            ui.painter(),
                            Rect::from_center_size(clear_rect.center(), Vec2::splat(12.0)),
                            if clear_hovered || clear_pressed {
                                TEXT
                            } else {
                                FAINT
                            },
                            1.7,
                        );
                    }
                    // Meta row.
                    let meta_top = field_rect.bottom() + 8.0;
                    let count = self.workspace.search.hits.len();
                    let summary = if self.workspace.search.query.trim().is_empty() {
                        format!("全部笔记 · {} 篇", count)
                    } else if count == 0 {
                        "没有匹配结果".to_string()
                    } else {
                        format!("{count} 个结果")
                    };
                    ui.painter().text(
                        Pos2::new(field_rect.left() + 5.0, meta_top + 12.0),
                        Align2::LEFT_CENTER,
                        summary,
                        FontId::new(11.0, family_regular()),
                        MUTED,
                    );
                    ui.painter().text(
                        Pos2::new(field_rect.right() - 5.0, meta_top + 12.0),
                        Align2::RIGHT_CENTER,
                        "↑ ↓ 选择   Enter 打开",
                        FontId::new(11.0, FontFamily::Monospace),
                        FAINT,
                    );
                    // Results.
                    let list_rect = Rect::from_min_max(
                        Pos2::new(dialog_rect.left() + 6.0, meta_top + 30.0),
                        Pos2::new(dialog_rect.right() - 6.0, dialog_rect.bottom() - 8.0),
                    );
                    if let Some(err) = &self.workspace.search.error {
                        ui.painter().text(
                            list_rect.center(),
                            Align2::CENTER_CENTER,
                            err,
                            FontId::new(12.0, family_regular()),
                            MUTED,
                        );
                    } else if self.workspace.search.hits.is_empty() {
                        let center = list_rect.center() + Vec2::new(0.0, -14.0);
                        Icon::Search.paint(
                            ui.painter(),
                            Rect::from_center_size(
                                center - Vec2::new(0.0, 28.0),
                                Vec2::splat(24.0),
                            ),
                            FAINT,
                            1.4,
                        );
                        ui.painter().text(
                            center + Vec2::new(0.0, 2.0),
                            Align2::CENTER_CENTER,
                            if self.workspace.search.query.trim().is_empty() {
                                "还没有笔记"
                            } else {
                                "没有找到匹配的笔记"
                            },
                            FontId::new(13.0, family_medium()),
                            TEXT_SOFT,
                        );
                        ui.painter().text(
                            center + Vec2::new(0.0, 22.0),
                            Align2::CENTER_CENTER,
                            "试试更短的关键词，或按 Esc 返回工作区",
                            FontId::new(11.0, family_regular()),
                            FAINT,
                        );
                    } else {
                        let visible_rows = ((list_rect.height() / 64.0).floor() as usize).max(1);
                        let mut scroll =
                            (self.workspace.search.selected / visible_rows) * visible_rows;
                        if scroll + visible_rows > self.workspace.search.hits.len() {
                            scroll = self
                                .workspace
                                .search
                                .hits
                                .len()
                                .saturating_sub(visible_rows);
                        }
                        let mut open_index: Option<usize> = None;
                        for (row_offset, (index, hit)) in self
                            .workspace
                            .search
                            .hits
                            .iter()
                            .enumerate()
                            .skip(scroll)
                            .take(visible_rows)
                            .enumerate()
                        {
                            let row_rect = Rect::from_min_size(
                                Pos2::new(
                                    list_rect.left(),
                                    list_rect.top() + row_offset as f32 * 64.0,
                                ),
                                Vec2::new(list_rect.width(), 62.0),
                            );
                            let selected = index == self.workspace.search.selected;
                            let resp = ui.interact(
                                row_rect,
                                egui::Id::unique(("search_hit", index, &hit.path)),
                                Sense::click(),
                            );
                            let row_hovered = hand_cursor(ui, &resp);
                            let row_pressed = resp.is_pointer_button_down_on();
                            let fill = if selected {
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if row_pressed { 34 } else { 20 },
                                )
                            } else if row_hovered || row_pressed {
                                Color32::from_rgba_unmultiplied(
                                    255,
                                    255,
                                    255,
                                    if row_pressed { 24 } else { 11 },
                                )
                            } else {
                                Color32::TRANSPARENT
                            };
                            if fill != Color32::TRANSPARENT {
                                ui.painter()
                                    .rect_filled(row_rect, CornerRadius::same(6), fill);
                            }
                            Icon::FileText.paint(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(row_rect.left() + 17.0, row_rect.top() + 19.0),
                                    Vec2::splat(15.0),
                                ),
                                if selected { TEXT_SOFT } else { FAINT },
                                1.45,
                            );
                            let title = truncate_text(
                                ui,
                                &hit.title,
                                13.0,
                                if selected {
                                    family_medium()
                                } else {
                                    family_regular()
                                },
                                row_rect.width() - 54.0,
                            );
                            paint_search_text(
                                ui.painter(),
                                Pos2::new(row_rect.left() + 34.0, row_rect.top() + 15.0),
                                &title,
                                FontId::new(
                                    13.0,
                                    if selected {
                                        family_medium()
                                    } else {
                                        family_regular()
                                    },
                                ),
                                if selected || row_pressed {
                                    TEXT
                                } else {
                                    TEXT_SOFT
                                },
                                &self.workspace.search.query,
                            );
                            let crumb = truncate_text(
                                ui,
                                &hit.crumb,
                                11.0,
                                family_regular(),
                                row_rect.width() - 130.0,
                            );
                            ui.painter().text(
                                Pos2::new(row_rect.left() + 34.0, row_rect.top() + 34.0),
                                Align2::LEFT_CENTER,
                                crumb,
                                FontId::new(11.0, family_regular()),
                                FAINT,
                            );
                            if selected {
                                ui.painter().text(
                                    Pos2::new(row_rect.right() - 14.0, row_rect.top() + 32.0),
                                    Align2::RIGHT_CENTER,
                                    "Enter ↵",
                                    FontId::new(10.5, FontFamily::Monospace),
                                    MUTED,
                                );
                            }
                            if resp.clicked() {
                                open_index = Some(index);
                            }
                            if !hit.snippet.trim().is_empty() {
                                let snippet = truncate_text(
                                    ui,
                                    &hit.snippet.replace(['\n', '\r'], " "),
                                    11.0,
                                    family_regular(),
                                    row_rect.width() - 54.0,
                                );
                                paint_search_text(
                                    ui.painter(),
                                    Pos2::new(row_rect.left() + 34.0, row_rect.top() + 51.0),
                                    &snippet,
                                    FontId::new(11.0, family_regular()),
                                    MUTED,
                                    &self.workspace.search.query,
                                );
                            }
                            if row_pressed {
                                press_feedback(ui, row_rect, 6, &resp);
                            }
                        }
                        if let Some(index) = open_index {
                            self.open_search_hit(index);
                            ctx.request_repaint();
                        }
                    }
                    if selected_changed {
                        ctx.request_repaint();
                    }
                });
            });
    }
}

fn truncate_text(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    family: FontFamily,
    max_width: f32,
) -> String {
    if max_width <= 8.0 {
        return String::new();
    }
    let measure = |value: &str| -> f32 {
        ui.painter()
            .layout_no_wrap(
                value.to_owned(),
                FontId::new(size, family.clone()),
                Color32::WHITE,
            )
            .size()
            .x
    };
    if measure(text) <= max_width {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let candidate = format!("{}…", chars.iter().collect::<String>());
        if measure(&candidate) <= max_width {
            return candidate;
        }
    }
    "…".to_string()
}

/// Draw a single-line search label with every query occurrence highlighted
/// using the same `LayoutJob` section mechanism as the document renderer.
fn paint_search_text(
    painter: &egui::Painter,
    anchor: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    query: &str,
) {
    let needle = query.trim();
    let mut job = LayoutJob::default();
    let normal = TextFormat::simple(font.clone(), color);
    let mut hit = normal.clone();
    if !needle.is_empty() {
        hit.color = Color32::from_rgb(255, 255, 255);
        hit.background = Color32::from_rgba_unmultiplied(255, 255, 255, 38);
        hit.background_corner_radius = CornerRadius::same(3);
        hit.background_margin = egui::Margin::symmetric(1, 0);
    }
    let hay: Vec<char> = text.chars().map(|ch| ch.to_ascii_lowercase()).collect();
    let needle_lower: Vec<char> = needle.chars().map(|ch| ch.to_ascii_lowercase()).collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    if !needle_lower.is_empty() && needle_lower.len() <= hay.len() {
        let mut i = 0usize;
        while i + needle_lower.len() <= hay.len() {
            if hay[i..i + needle_lower.len()] == needle_lower[..] {
                ranges.push((i, i + needle_lower.len()));
                i += needle_lower.len();
            } else {
                i += 1;
            }
        }
    }
    let chars: Vec<char> = text.chars().collect();
    let mut cursor = 0usize;
    for (start, end) in ranges {
        if start > cursor {
            let chunk: String = chars[cursor..start].iter().collect();
            job.append(&chunk, 0.0, normal.clone());
        }
        let matched: String = chars[start..end].iter().collect();
        job.append(&matched, 0.0, hit.clone());
        cursor = end;
    }
    if cursor < chars.len() {
        let rest: String = chars[cursor..].iter().collect();
        job.append(&rest, 0.0, normal);
    }
    let galley = painter.layout_job(job);
    let top_left = Pos2::new(anchor.x, anchor.y - galley.size().y * 0.5);
    painter.galley(top_left, galley, color);
}

impl WorkspaceState {
    /// True when the popup can be opened without dismissing a modal dialog.
    pub fn search_available(&self) -> bool {
        !matches!(
            self.active_entry().map(|entry| &entry.kind),
            Some(crate::ui_workspace::TabKind::Empty)
        )
    }
}

// Keep a couple of public names referenced by other modules.
#[allow(dead_code)]
const _SEARCH_SURFACE: Color32 = CANVAS;
#[allow(dead_code)]
const _SEARCH_ACCENT: Color32 = ACCENT;
#[allow(dead_code)]
const _SEARCH_STROKE: Stroke = Stroke::NONE;
