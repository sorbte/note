//! In-app notification center, presented as a backdrop-free modal over the
//! current editor / graph view: unread list, jump by NavigationTarget, pause /
//! resume notifications, run patrol now, and recent patrol summary.

use std::sync::Arc;

use chrono::Datelike as _;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Layout, Margin,
    RichText, Sense,
};
use note_runtime::patrol::{InAppNotification, PatrolRun};
use note_runtime::settings::NavigationTarget;

use crate::app::NoteApp;
use crate::runtime_glue::patrol_run_summary;
use crate::ui_icons::Icon;
use crate::ui_theme::{self, ACCENT, FAINT, HINT_BG, MODAL_CARD, MUTED, TEXT, TEXT_SOFT};

/// The visible list filter. Kept in egui temporary state so the dialog needs
/// no new `NoteApp` field; reset to `All` whenever the dialog is re-opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeFilter {
    All,
    Unread,
}

#[derive(Default)]
struct NoticeActions {
    close: bool,
    mark_all: bool,
    open_settings: bool,
    toggle_pause: bool,
    patrol_now: bool,
    click_id: Option<String>,
}

/// A measured footer hint line. Long texts are clipped for layout stability;
/// the full text stays available as a hover tooltip.
struct HintBar {
    full: String,
    clipped: String,
    error: bool,
    height: f32,
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn regular_font(size: f32) -> FontId {
    FontId::new(size, ui_theme::family_regular())
}

fn medium_font(size: f32) -> FontId {
    FontId::new(size, ui_theme::family_medium())
}

fn text_width(ui: &egui::Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

/// `InAppNotification` only carries id/title/body/created_at/read/target, so
/// the Chinese kind is derived from the title wording first and from the
/// navigation target second. Nothing beyond those fields is invented.
fn notification_kind(notification: &InAppNotification) -> &'static str {
    let title = notification.title.trim();
    if title.contains("巡检发现") || title.contains("巡检摘要") || title.contains("巡检完成")
    {
        return "巡检摘要";
    }
    if title.contains("复核") || title.contains("评审") || title.contains("信任失效") {
        return "复核提醒";
    }
    if title.contains("过期") {
        return "时效提醒";
    }
    if title.contains("断链") || title.contains("引用") || title.contains("链接") {
        return "断链提醒";
    }
    if title.contains("索引") {
        return "索引提醒";
    }
    match notification.target {
        NavigationTarget::ReviewDue => "复核提醒",
        NavigationTarget::Expired => "时效提醒",
        NavigationTarget::BrokenLink => "断链提醒",
        NavigationTarget::IndexIssue => "索引提醒",
        NavigationTarget::Other => "通知",
    }
}

fn notification_action(target: NavigationTarget) -> &'static str {
    match target {
        NavigationTarget::ReviewDue => "显示评审笔记",
        NavigationTarget::Expired => "显示已过期笔记",
        NavigationTarget::BrokenLink => "查看断链/引用",
        NavigationTarget::IndexIssue => "查看索引异常",
        NavigationTarget::Other => "打开对应视图",
    }
}

fn weekday_label(weekday: chrono::Weekday) -> &'static str {
    match weekday {
        chrono::Weekday::Mon => "周一",
        chrono::Weekday::Tue => "周二",
        chrono::Weekday::Wed => "周三",
        chrono::Weekday::Thu => "周四",
        chrono::Weekday::Fri => "周五",
        chrono::Weekday::Sat => "周六",
        chrono::Weekday::Sun => "周日",
    }
}

/// Local-time label for the card meta row: `09:30`, `昨天 18:00`, `周一 08:15`,
/// then `MM-DD HH:MM` / `YYYY-MM-DD HH:MM` for older entries.
fn notification_time_label(
    created_at: &chrono::DateTime<chrono::Utc>,
    today: chrono::NaiveDate,
) -> String {
    let local = created_at.with_timezone(&chrono::Local);
    let date = local.date_naive();
    if date == today {
        return local.format("%H:%M").to_string();
    }
    let days = (today - date).num_days();
    if days == 1 {
        return format!("昨天 {}", local.format("%H:%M"));
    }
    if (2..=6).contains(&days) {
        return format!(
            "{} {}",
            weekday_label(local.weekday()),
            local.format("%H:%M")
        );
    }
    if date.year() == today.year() {
        local.format("%m-%d %H:%M").to_string()
    } else {
        local.format("%Y-%m-%d %H:%M").to_string()
    }
}

/// Quiet header `⋯` button: 28×28, hover/open fill, no visible border.
fn more_menu_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::click());
    let popup_id = egui::Popup::default_response_id(&response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    if open || hovered || pressed {
        let fill = if pressed {
            rgba(255, 255, 255, 34)
        } else if open {
            rgba(255, 255, 255, 24)
        } else {
            rgba(255, 255, 255, 16)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    let color = if open || pressed {
        TEXT
    } else if hovered {
        TEXT_SOFT
    } else {
        MUTED
    };
    crate::ui_icons::paint_centered(ui.painter(), rect, Icon::More, color, 16.0, 1.6);
    if pressed {
        ui_theme::press_feedback(ui, rect, 6, &response);
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("更多巡检操作")
}

/// One row in the header `⋯` popup.
fn menu_item(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    active: bool,
    tooltip: Option<&str>,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), sense);
    let hovered = enabled && ui_theme::hand_cursor(ui, &response);
    let pressed = enabled && response.is_pointer_button_down_on();
    if hovered || pressed || active {
        let fill = if pressed {
            rgba(255, 255, 255, 32)
        } else if hovered {
            rgba(255, 255, 255, 18)
        } else {
            rgba(255, 255, 255, 10)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    }
    let text_color = if !enabled {
        FAINT.gamma_multiply(0.6)
    } else if hovered || pressed || active {
        TEXT
    } else {
        TEXT_SOFT
    };
    let icon_color = if !enabled {
        FAINT.gamma_multiply(0.6)
    } else if hovered || pressed || active {
        TEXT
    } else {
        MUTED
    };
    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 8.0, rect.center().y - 8.0),
        egui::vec2(16.0, 16.0),
    );
    crate::ui_icons::paint_centered(ui.painter(), icon_rect, icon, icon_color, 14.0, 1.6);
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        regular_font(12.0),
        text_color,
    );
    if pressed {
        ui_theme::press_feedback(ui, rect, 7, &response);
    }
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    match tooltip {
        Some(tip) if enabled => response.on_hover_text(tip),
        Some(tip) => response.on_disabled_hover_text(tip),
        None => response,
    }
}

/// Header `⋯` menu: run patrol now, pause / resume notifications, and the
/// recent patrol summary (scrollable if a run reported many findings).
fn show_more_menu(
    more: &egui::Response,
    paused: bool,
    patrol_in_flight: bool,
    recent: Option<&PatrolRun>,
    actions: &mut NoticeActions,
    open_layer: &mut Option<egui::LayerId>,
) {
    let frame = egui::Frame::NONE
        .fill(MODAL_CARD)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(10))
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 36,
            spread: 0,
            color: rgba(0, 0, 0, 140),
        });
    let shown = egui::Popup::from_toggle_button_response(more)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(6.0)
        .frame(frame)
        .width(300.0)
        .layout(Layout::top_down(Align::Min))
        .show(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

            let run_tip = if patrol_in_flight {
                "后台巡检进行中…"
            } else {
                "只读体检（待复核/过期、链接结构、索引健康），不修改 Markdown；提交后台后立即返回，完成后自动更新最近运行与通知"
            };
            let run = menu_item(
                ui,
                Icon::Play,
                "立即运行巡检",
                !patrol_in_flight,
                false,
                Some(run_tip),
            );
            if run.clicked() {
                actions.patrol_now = true;
            }
            ui.add_space(2.0);

            let pause_label = if paused { "继续通知" } else { "暂停通知" };
            let pause_icon = if paused { Icon::BellRing } else { Icon::Bell };
            let pause = menu_item(
                ui,
                pause_icon,
                pause_label,
                true,
                paused,
                Some("暂停/恢复系统通知；应用内记录仍按“应用内通知”设置保留"),
            );
            if pause.clicked() {
                actions.toggle_pause = true;
            }

            ui.add_space(6.0);
            let (line, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(line, 0.0, rgba(255, 255, 255, 16));
            ui.add_space(8.0);

            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 16.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_height(16.0);
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new("最近巡检")
                                .size(11.0)
                                .color(FAINT)
                                .line_height(Some(16.0))
                                .extra_letter_spacing(0.6),
                        )
                        .selectable(false),
                    );
                },
            );
            ui.add_space(4.0);

            match recent {
                Some(run) => {
                    egui::ScrollArea::vertical()
                        .id_salt("notifications_patrol_summary")
                        .max_height(260.0)
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(0.0, 4.0);
                            for (idx, text) in patrol_run_summary(run).iter().enumerate() {
                                let (font, color, line_height) = if idx == 0 {
                                    (medium_font(12.0), TEXT_SOFT, 18.0)
                                } else {
                                    (regular_font(11.0), MUTED, 17.0)
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(text)
                                            .font(font)
                                            .color(color)
                                            .line_height(Some(line_height)),
                                    )
                                    .wrap()
                                    .selectable(false),
                                );
                            }
                        });
                }
                None => {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "尚未运行巡检。可立即运行一次，或在设置中开启定时巡检。",
                                    )
                                    .size(11.0)
                                    .color(FAINT)
                                    .line_height(Some(17.0)),
                                )
                                .wrap()
                                .selectable(false),
                            );
                        },
                    );
                }
            }
        });
    if let Some(shown) = shown {
        *open_layer = Some(shown.response.layer_id);
    }
}

/// `全部 N / 未读 M` segmented filter: 32px tall, 2px outer padding, 2px gap,
/// 28px buttons, 10px count badge. Returns the newly selected filter.
fn segmented_filter(
    ui: &mut egui::Ui,
    current: NoticeFilter,
    total: usize,
    unread: usize,
) -> Option<NoticeFilter> {
    let label_font = regular_font(12.0);
    let count_font = regular_font(10.0);
    let specs = [
        ("全部", total, NoticeFilter::All),
        ("未读", unread, NoticeFilter::Unread),
    ];
    let mut buttons = Vec::with_capacity(specs.len());
    for (label, count, filter) in specs {
        let label_w = text_width(ui, label, label_font.clone());
        let count_text = count.to_string();
        let count_w = text_width(ui, &count_text, count_font.clone());
        let badge_w = (count_w + 8.0).max(16.0);
        let width = 11.0 + label_w + 6.0 + badge_w + 11.0;
        buttons.push((label, count, filter, width, label_w, badge_w));
    }
    let buttons_w: f32 = buttons.iter().map(|b| b.3).sum();
    let outer_w = 4.0 + buttons_w + 2.0 * (buttons.len().saturating_sub(1)) as f32;
    let (outer_rect, _) = ui.allocate_exact_size(egui::vec2(outer_w, 32.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(outer_rect, CornerRadius::same(9), rgba(255, 255, 255, 13));

    let mut clicked = None;
    let mut x = outer_rect.left() + 2.0;
    for (idx, (label, count, filter, width, label_w, badge_w)) in buttons.into_iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            egui::pos2(x, outer_rect.top() + 2.0),
            egui::vec2(width, 28.0),
        );
        x += width + 2.0;
        let response = ui.interact(
            rect,
            ui.scope_id().with(("notice_filter", idx)),
            Sense::click(),
        );
        let active = current == filter;
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        if active {
            painter.rect_filled(
                rect,
                CornerRadius::same(7),
                rgba(255, 255, 255, if pressed { 39 } else { 27 }),
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 7.0, rect.top()),
                    egui::pos2(rect.right() - 7.0, rect.top() + 1.0),
                ),
                0.0,
                rgba(255, 255, 255, 11),
            );
        } else if hovered || pressed {
            painter.rect_filled(
                rect,
                CornerRadius::same(7),
                rgba(255, 255, 255, if pressed { 24 } else { 10 }),
            );
        }
        let text_color = if active || pressed {
            TEXT
        } else if hovered {
            TEXT_SOFT
        } else {
            MUTED
        };
        painter.text(
            egui::pos2(rect.left() + 11.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            label_font.clone(),
            text_color,
        );
        let badge_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 11.0 + label_w + 6.0, rect.center().y - 8.0),
            egui::vec2(badge_w, 16.0),
        );
        let badge_fill = if active {
            rgba(255, 255, 255, 33)
        } else {
            rgba(255, 255, 255, 19)
        };
        painter.rect_filled(badge_rect, CornerRadius::same(5), badge_fill);
        painter.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            count.to_string(),
            count_font.clone(),
            if active { TEXT } else { TEXT_SOFT },
        );
        if pressed {
            ui_theme::press_feedback(ui, rect, 7, &response);
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            clicked = Some(filter);
        }
    }
    clicked
}

/// Fill-only 32px action button (`✓ 全部标为已读` and the empty-state actions).
fn filled_action_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<Icon>,
    enabled: bool,
) -> egui::Response {
    let font = regular_font(12.0);
    let label_w = text_width(ui, label, font.clone());
    let icon_w = if icon.is_some() { 14.0 + 6.0 } else { 0.0 };
    let width = 13.0 + icon_w + label_w + 13.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 32.0), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let fill = if !enabled {
        rgba(255, 255, 255, 8)
    } else if pressed {
        rgba(255, 255, 255, 38)
    } else if hovered {
        rgba(255, 255, 255, 28)
    } else {
        rgba(255, 255, 255, 17)
    };
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    let color = if !enabled {
        FAINT.gamma_multiply(0.6)
    } else if hovered || pressed {
        TEXT
    } else {
        TEXT_SOFT
    };
    let mut x = rect.left() + 13.0;
    if let Some(icon) = icon {
        let icon_rect =
            egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 7.0), egui::vec2(14.0, 14.0));
        crate::ui_icons::paint_centered(&painter, icon_rect, icon, color, 14.0, 1.6);
        x += 14.0 + 6.0;
    }
    painter.text(
        egui::pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Quiet 24px link with a trailing `ChevronRight`, used as the card action.
fn quiet_action_button(ui: &mut egui::Ui, label: &str) -> bool {
    let font = regular_font(12.0);
    let label_w = text_width(ui, label, font.clone());
    let width = 4.0 + label_w + 2.0 + 16.0 + 2.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let painter = ui.painter().clone();
    if hovered || pressed {
        painter.rect_filled(
            rect,
            CornerRadius::same(6),
            rgba(255, 255, 255, if pressed { 20 } else { 15 }),
        );
    }
    let color = if hovered || pressed { TEXT } else { TEXT_SOFT };
    painter.text(
        egui::pos2(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    let chevron_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 4.0 + label_w + 2.0, rect.center().y - 8.0),
        egui::vec2(16.0, 16.0),
    );
    crate::ui_icons::paint_centered(&painter, chevron_rect, Icon::ChevronRight, color, 12.0, 1.5);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// `通知已暂停` quiet pill shown in the toolbar while notifications are paused.
fn paused_badge(ui: &mut egui::Ui) {
    let font = regular_font(11.0);
    let label = "通知已暂停";
    let width = text_width(ui, label, font.clone()) + 18.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(7), rgba(255, 255, 255, 10));
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, MUTED);
    let _ = response.on_hover_text("系统通知已暂停；应用内记录仍按“应用内通知”设置保留");
}

/// One notification card. Returns true when the card body or its quiet action
/// button was clicked.
fn notification_card(
    ui: &mut egui::Ui,
    notification: &InAppNotification,
    kind: &str,
    time: &str,
    width: f32,
) -> bool {
    let unread = !notification.read;
    let painter = ui.painter().clone();
    // The background is inserted before the content, then filled in once the
    // card's final rect and hover state are known.
    let bg_idx = painter.add(egui::Shape::Noop);
    let highlight_idx = painter.add(egui::Shape::Noop);

    let scope = ui.scope_builder(egui::UiBuilder::new().sense(Sense::click()), |ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        let mut action_clicked = false;
        egui::Frame::NONE
            .inner_margin(Margin {
                left: 16,
                right: 16,
                top: 12,
                bottom: 11,
            })
            .show(ui, |ui| {
                ui.set_width(width - 32.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    // 6px dot column; read cards reserve the same width but
                    // paint nothing.
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
                    if unread {
                        let center = egui::pos2(dot_rect.center().x, dot_rect.top() + 10.0);
                        ui.painter()
                            .circle_filled(center, 6.0, rgba(255, 255, 255, 22));
                        ui.painter().circle_filled(center, 3.0, ACCENT);
                    }
                    ui.add_space(10.0);
                    let body_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(body_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                            ui.set_width(body_w);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(9.0, 0.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(kind)
                                            .size(11.0)
                                            .color(TEXT_SOFT)
                                            .line_height(Some(16.5))
                                            .extra_letter_spacing(0.3),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(time)
                                            .size(11.0)
                                            .color(FAINT)
                                            .line_height(Some(16.5)),
                                    )
                                    .selectable(false),
                                );
                                if unread {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new("· 未读")
                                                .size(11.0)
                                                .color(FAINT)
                                                .line_height(Some(16.5)),
                                        )
                                        .selectable(false),
                                    );
                                }
                            });
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(notification.title.as_str())
                                        .size(14.0)
                                        .family(ui_theme::family_medium())
                                        .color(if unread { TEXT } else { TEXT_SOFT })
                                        .line_height(Some(21.0)),
                                )
                                .wrap()
                                .selectable(false),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(notification.body.as_str())
                                        .size(12.0)
                                        .color(MUTED)
                                        .line_height(Some(20.4)),
                                )
                                .wrap()
                                .selectable(false),
                            );
                            ui.add_space(6.0);
                            action_clicked =
                                quiet_action_button(ui, notification_action(notification.target));
                        },
                    );
                });
            });
        action_clicked
    });

    let rect = scope.response.rect;
    let hovered = scope.response.container_contains_pointer();
    let pressed = hovered && ui.input(|input| input.pointer.primary_down());
    let fill = match (unread, hovered, pressed) {
        (true, true, true) => rgba(255, 255, 255, 34),
        (false, true, true) => rgba(255, 255, 255, 25),
        (true, false, _) => rgba(255, 255, 255, 15),
        (true, true, false) => rgba(255, 255, 255, 22),
        (false, false, _) => rgba(255, 255, 255, 7),
        (false, true, false) => rgba(255, 255, 255, 13),
    };
    painter.set(
        bg_idx,
        egui::Shape::rect_filled(rect, CornerRadius::same(13), fill),
    );
    if unread {
        let line = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 14.0, rect.top() + 0.5),
            egui::pos2(rect.right() - 14.0, rect.top() + 1.5),
        );
        painter.set(
            highlight_idx,
            egui::Shape::rect_filled(line, 0.0, rgba(255, 255, 255, 11)),
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    scope.response.clicked() || scope.inner
}

fn clip_hint(text: &str) -> String {
    const MAX_CHARS: usize = 160;
    if text.chars().count() <= MAX_CHARS {
        return text.to_owned();
    }
    let mut clipped: String = text.chars().take(MAX_CHARS - 1).collect();
    clipped.push('…');
    clipped
}

fn hint_text_width(body_width: f32) -> f32 {
    // 12px bar padding each side, 13px icon, 7px icon/text gap.
    (body_width - 24.0 - 13.0 - 7.0).max(80.0)
}

fn make_hint_bar(ui: &egui::Ui, text: &str, error: bool, body_width: f32) -> Option<HintBar> {
    let full = text.trim();
    if full.is_empty() {
        return None;
    }
    let clipped = clip_hint(full);
    let galley = ui.painter().layout(
        clipped.clone(),
        regular_font(11.5),
        TEXT_SOFT,
        hint_text_width(body_width),
    );
    let height = galley.size().y + 16.0;
    Some(HintBar {
        full: full.to_owned(),
        clipped,
        error,
        height,
    })
}

fn paint_hint_bar(ui: &mut egui::Ui, width: f32, hint: &HintBar) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, hint.height), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(8), HINT_BG);
    let icon = if hint.error { Icon::Alert } else { Icon::Info };
    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.top() + 8.0),
        egui::vec2(18.0, 18.0),
    );
    crate::ui_icons::paint_centered(&painter, icon_rect, icon, MUTED, 13.0, 1.5);
    let galley = painter.layout(
        hint.clipped.clone(),
        regular_font(11.5),
        TEXT_SOFT,
        hint_text_width(width),
    );
    painter.galley(
        egui::pos2(rect.left() + 12.0 + 13.0 + 7.0, rect.top() + 8.0),
        galley,
        TEXT_SOFT,
    );
    if hint.full != hint.clipped {
        let _ = response.on_hover_text(&hint.full);
    }
}

fn paint_in_flight_line(ui: &mut egui::Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 18.0), Sense::hover());
    let painter = ui.painter().clone();
    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 1.0, rect.center().y - 6.0),
        egui::vec2(12.0, 12.0),
    );
    crate::ui_icons::paint_centered(&painter, icon_rect, Icon::Refresh, MUTED, 12.0, 1.5);
    painter.text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        "后台巡检进行中…",
        regular_font(11.5),
        MUTED,
    );
}

/// Centered empty state inside the list viewport. Returns true when its
/// primary action button was clicked.
fn paint_empty_state(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    title: &str,
    description: &str,
    button_label: &str,
) -> bool {
    let mut clicked = false;
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        Layout::top_down(Align::Center),
        |ui| {
            ui.set_min_size(egui::vec2(width, height));
            let card_rect = ui.max_rect();
            ui.painter()
                .rect_filled(card_rect, CornerRadius::same(14), rgba(255, 255, 255, 7));

            let desc_width = (width - 96.0).clamp(160.0, 420.0);
            let desc_galley: Arc<Galley> = ui.painter().layout(
                description.to_owned(),
                regular_font(12.0),
                FAINT,
                desc_width,
            );
            let desc_lines = desc_galley.rows.len().max(1) as f32;
            let content_h = 28.0 + 9.0 + 24.0 + 5.0 + desc_lines * 20.4 + 14.0 + 32.0;
            ui.add_space(((height - content_h) * 0.5).max(20.0));

            let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
            Icon::Bell.paint(ui.painter(), icon_rect, MUTED, 1.6);
            ui.add_space(9.0);
            ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .size(16.0)
                        .family(ui_theme::family_medium())
                        .color(TEXT_SOFT)
                        .line_height(Some(24.0)),
                )
                .selectable(false),
            );
            ui.add_space(5.0);
            ui.allocate_ui_with_layout(
                egui::vec2(desc_width, 0.0),
                Layout::top_down(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(description)
                                .size(12.0)
                                .color(FAINT)
                                .line_height(Some(20.4)),
                        )
                        .wrap()
                        .selectable(false),
                    );
                },
            );
            ui.add_space(14.0);
            clicked = filled_action_button(ui, button_label, None, true).clicked();
        },
    );
    clicked
}

impl NoteApp {
    pub(crate) fn render_notifications_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();

        // Snapshot everything the modal needs before entering the UI closures;
        // the actual mutations run through the existing NoteApp methods after
        // the modal returns.
        let notifications = self.runtime.notifications().to_vec();
        let paused = self
            .runtime
            .settings()
            .background
            .patrol
            .notifications_paused;
        let recent = self.runtime.recent_patrol().cloned();
        let patrol_in_flight = self.patrol_in_flight();
        let notif_message = self.notif_message.clone();
        let patrol_error = self.patrol_error.clone();
        let now_local = chrono::Local::now();
        let today = now_local.date_naive();

        let filter_id = egui::Id::unique("notifications_modal_filter");
        let seen_id = egui::Id::unique("notifications_modal_seen_frame");
        let frame_nr = ctx.cumulative_frame_nr();
        let reopened = ctx.data(|d| {
            d.get_temp::<u64>(seen_id)
                .is_none_or(|last| frame_nr > last.saturating_add(1))
        });
        if reopened {
            ctx.data_mut(|d| d.insert_temp(filter_id, NoticeFilter::All));
        }
        ctx.data_mut(|d| d.insert_temp(seen_id, frame_nr));
        let mut filter = ctx
            .data(|d| d.get_temp::<NoticeFilter>(filter_id))
            .unwrap_or(NoticeFilter::All);
        let unread = unread_count(&notifications);
        let mut open_popup_layer: Option<egui::LayerId> = None;

        #[allow(deprecated)]
        let modal_id = egui::Id::unique("notifications_modal");
        #[allow(deprecated)]
        let modal = crate::ui_theme::modal(&ctx, modal_id, egui::vec2(640.0, 640.0), |ui| {
            let mut actions = NoticeActions::default();
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            let modal_w = ui.available_width();
            let body_w = (modal_w - 24.0 - 20.0).max(120.0);
            let card_w = (modal_w - 24.0 - 24.0).max(96.0);

            // ── Header: 「通知」 + quiet ⋯ menu + close X ───────────────
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: 24,
                    right: 20,
                    top: 20,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    let row_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(row_w, 30.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_height(30.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new("通知")
                                        .size(14.0)
                                        .family(ui_theme::family_medium())
                                        .color(TEXT)
                                        .line_height(Some(19.6))
                                        .extra_letter_spacing(0.14),
                                )
                                .selectable(false),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let close = crate::ui_theme::icon_button_sized(
                                    ui,
                                    Icon::X,
                                    30.0,
                                    16.0,
                                    "关闭通知中心",
                                );
                                if close.clicked() {
                                    actions.close = true;
                                }
                                ui.add_space(4.0);
                                let more = more_menu_button(ui);
                                show_more_menu(
                                    &more,
                                    paused,
                                    patrol_in_flight,
                                    recent.as_ref(),
                                    &mut actions,
                                    &mut open_popup_layer,
                                );
                            });
                        },
                    );
                });

            // ── Toolbar: segmented filter / paused hint / mark all ───
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: 24,
                    right: 20,
                    top: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    let row_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(row_w, 32.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_height(32.0);
                            if let Some(selected) =
                                segmented_filter(ui, filter, notifications.len(), unread)
                            {
                                filter = selected;
                                ui.ctx().data_mut(|d| d.insert_temp(filter_id, selected));
                            }
                            if paused {
                                ui.add_space(10.0);
                                paused_badge(ui);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let mark = filled_action_button(
                                    ui,
                                    "全部标为已读",
                                    Some(Icon::Check),
                                    unread > 0,
                                );
                                let mark = if unread > 0 {
                                    mark
                                } else {
                                    mark.on_disabled_hover_text("没有未读通知")
                                };
                                if mark.clicked() {
                                    actions.mark_all = true;
                                }
                            });
                        },
                    );
                });
            ui.add_space(10.0);

            // ── Footer messages: in-flight status + hints ───────────
            let mut hint_bars = Vec::new();
            if let Some(text) = notif_message.as_deref() {
                let error =
                    text.contains("失败") || text.contains("无法") || text.contains("不存在");
                if let Some(bar) = make_hint_bar(ui, text, error, body_w) {
                    hint_bars.push(bar);
                }
            }
            if let Some(text) = patrol_error.as_deref()
                && let Some(bar) = make_hint_bar(ui, text, true, body_w)
            {
                hint_bars.push(bar);
            }
            let mut footer_items = 0usize;
            let mut footer_content_h = 0.0_f32;
            if patrol_in_flight {
                footer_content_h += 18.0;
                footer_items += 1;
            }
            for bar in &hint_bars {
                if footer_items > 0 {
                    footer_content_h += 6.0;
                }
                footer_content_h += bar.height;
                footer_items += 1;
            }
            let footer_block_h = if footer_items > 0 {
                footer_content_h + 8.0
            } else {
                0.0
            };
            let list_h = (ui.available_height() - 20.0 - footer_block_h).max(140.0);

            let visible: Vec<&InAppNotification> = if filter == NoticeFilter::Unread {
                notifications.iter().filter(|n| !n.read).collect()
            } else {
                notifications.iter().collect()
            };

            if visible.is_empty() {
                egui::Frame::NONE
                        .inner_margin(Margin {
                            left: 24,
                            right: 20,
                            top: 0,
                            bottom: 0,
                        })
                        .show(ui, |ui| {
                            let width = ui.available_width();
                            let (title, description, button_label) = if notifications.is_empty() {
                                (
                                    "暂无通知",
                                    "还没有巡检摘要或复核提醒。可在设置中开启后台巡检，或从右上角菜单立即运行一次。",
                                    "前往设置",
                                )
                            } else {
                                (
                                    "暂无未读通知",
                                    "新的巡检摘要与复核提醒会出现在这里。",
                                    "查看全部通知",
                                )
                            };
                            if paint_empty_state(ui, width, list_h, title, description, button_label)
                            {
                                if notifications.is_empty() {
                                    actions.open_settings = true;
                                } else {
                                    filter = NoticeFilter::All;
                                    ui.ctx()
                                        .data_mut(|d| d.insert_temp(filter_id, NoticeFilter::All));
                                    ui.ctx().request_repaint();
                                }
                            }
                        });
            } else {
                let today_items: Vec<&InAppNotification> = visible
                    .iter()
                    .copied()
                    .filter(|n| n.created_at.with_timezone(&chrono::Local).date_naive() == today)
                    .collect();
                let earlier_items: Vec<&InAppNotification> = visible
                    .iter()
                    .copied()
                    .filter(|n| n.created_at.with_timezone(&chrono::Local).date_naive() != today)
                    .collect();

                let scroll = crate::ui_theme::vscroll("notifications_scroll").max_height(list_h);
                scroll.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let mut first_group = true;
                    for (group_label, items) in [("今天", today_items), ("更早", earlier_items)]
                    {
                        if items.is_empty() {
                            continue;
                        }
                        if first_group {
                            ui.add_space(1.0);
                        } else {
                            ui.add_space(12.0);
                        }
                        first_group = false;
                        ui.horizontal(|ui| {
                            ui.add_space(26.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(group_label)
                                        .size(11.0)
                                        .color(FAINT)
                                        .line_height(Some(16.5))
                                        .extra_letter_spacing(1.1),
                                )
                                .selectable(false),
                            );
                        });
                        ui.add_space(6.0);
                        for (idx, notification) in items.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(6.0);
                            }
                            ui.horizontal(|ui| {
                                ui.add_space(24.0);
                                ui.push_id(("notification", notification.id.as_str()), |ui| {
                                    let kind = notification_kind(notification);
                                    let time =
                                        notification_time_label(&notification.created_at, today);
                                    if notification_card(ui, notification, kind, &time, card_w) {
                                        actions.click_id = Some(notification.id.clone());
                                    }
                                });
                            });
                        }
                    }
                    ui.add_space(2.0);
                });
            }

            if footer_items > 0 {
                ui.add_space(8.0);
                egui::Frame::NONE
                    .inner_margin(Margin {
                        left: 24,
                        right: 20,
                        top: 0,
                        bottom: 0,
                    })
                    .show(ui, |ui| {
                        let width = ui.available_width();
                        let mut painted = 0usize;
                        if patrol_in_flight {
                            paint_in_flight_line(ui, width);
                            painted += 1;
                        }
                        for bar in &hint_bars {
                            if painted > 0 {
                                ui.add_space(6.0);
                            }
                            paint_hint_bar(ui, width, bar);
                            painted += 1;
                        }
                    });
            }
            ui.add_space(20.0);

            actions
        });

        // egui keeps two newly-visible Areas of the same `Order` in their old
        // relative order. When the dialog is re-opened after an outside-click
        // close, the transparent outside-click observer from the helper could
        // otherwise stay above the card and swallow the next click. Re-assert
        // the dialog (or its open ⋯ menu, which must stay above the card) as
        // the top Foreground layer while it is visible.
        let top_layer = open_popup_layer
            .unwrap_or_else(|| egui::LayerId::new(egui::Order::Foreground, modal_id));
        ctx.move_to_top(top_layer);

        let actions = modal.inner;
        let mut repaint = false;
        if let Some(id) = actions.click_id {
            // Existing semantics: mark read (idempotent) then apply the
            // record's NavigationTarget, which switches to the review view.
            self.click_notification(&id);
            repaint = true;
        } else if actions.close || modal.close_requested {
            // Restore whatever editor / graph view was underneath the modal.
            self.close_overlay();
            repaint = true;
        } else {
            if actions.mark_all {
                self.mark_all_notifications_read();
                repaint = true;
            }
            if actions.toggle_pause {
                self.toggle_notifications_paused();
                repaint = true;
            }
            if actions.patrol_now {
                self.request_patrol_now();
                ctx.request_repaint();
            }
            if actions.open_settings {
                self.open_overlay(crate::app::View::Settings);
                repaint = true;
            }
        }
        if repaint {
            ctx.request_repaint();
        }
    }
}

fn unread_count(notifications: &[InAppNotification]) -> usize {
    notifications.iter().filter(|n| !n.read).count()
}
