//! In-app notification center: unread list, jump by NavigationTarget, pause /
//! resume notifications, run patrol now, and recent patrol summary.

use eframe::egui::{self, Color32, RichText};

use crate::app::NoteApp;
use crate::runtime_glue::{nav_target_label, patrol_run_summary};
use crate::ui_widgets::{
    ACCENT, ACCENT_DARK, CARD_BG, MUTED, OK_COLOR, SOFT_ACCENT_BG, SOFT_ERR_BG, SOFT_OK_BG,
    SOFT_WARN_BG, WARN_COLOR, badge, banner, muted, section_heading,
};

impl NoteApp {
    pub(crate) fn render_notifications_view(&mut self, ui: &mut egui::Ui) {
        let mut mark_all = false;
        let mut toggle_pause = false;
        let mut patrol_now = false;
        let mut click_id: Option<String> = None;
        let mut mark_id: Option<String> = None;
        let mut jump_target: Option<note_runtime::settings::NavigationTarget> = None;

        let notifications = self.runtime.notifications().to_vec();
        let unread = notifications.iter().filter(|n| !n.read).count();
        let settings = self.runtime.settings().clone();
        let paused = settings.background.patrol.notifications_paused;
        let recent = self.runtime.recent_patrol().cloned();
        let patrol_in_flight = self.patrol_in_flight();

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("通知中心").size(18.0).strong());
            badge(
                ui,
                &format!("未读 {unread} / 共 {}", notifications.len()),
                if unread > 0 { ACCENT } else { MUTED },
            );
            if paused {
                badge(ui, "通知已暂停", WARN_COLOR);
            }
            if ui
                .add_enabled(unread > 0, egui::Button::new("全部标为已读"))
                .clicked()
            {
                mark_all = true;
            }
            if ui
                .button(if paused {
                    "继续通知"
                } else {
                    "暂停通知"
                })
                .on_hover_text("暂停/恢复系统通知；应用内记录仍按“应用内通知”设置保留")
                .clicked()
            {
                toggle_pause = true;
            }
            if ui
                .button("立即运行巡检")
                .on_hover_text("只读体检（待复核/过期、链接结构、索引健康），不修改 Markdown。提交到后台调度线程后立即返回，完成后自动更新最近运行/通知；不阻塞界面")
                .clicked()
            {
                patrol_now = true;
            }
            if patrol_in_flight {
                badge(ui, "巡检进行中…（后台）", ACCENT);
            }
        });
        muted(
            ui,
            "后台巡检只读、不修改笔记、不调用 AI；同一批问题按去重键只通知一次；系统通知默认仅摘要/数量（是否含标题由设置决定）；点击通知按 NavigationTarget 跳转到评审视图对应筛选。",
        );
        if patrol_in_flight {
            muted(
                ui,
                "已提交立即巡检：后台调度线程正在执行（只读，不阻塞界面）；完成后自动更新“最近一次巡检”和通知。",
            );
        }
        if let Some(message) = &self.notif_message {
            banner(ui, message, SOFT_ACCENT_BG, ACCENT_DARK);
        }
        if paused {
            banner(
                ui,
                "通知已暂停：不会发送系统通知；应用内通知记录仍按设置保留（如开启）。可在上方“继续通知”或在托盘菜单恢复。",
                SOFT_WARN_BG,
                WARN_COLOR,
            );
        }
        if let Some(err) = &self.patrol_error {
            banner(ui, err, SOFT_ERR_BG, crate::ui_widgets::ERR_COLOR);
        }
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .id_salt("notifications_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if notifications.is_empty() {
                    egui::Frame::NONE
                        .fill(CARD_BG)
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(12, 12))
                        .show(ui, |ui| {
                            muted(
                                ui,
                                "暂无应用内通知。开启后台巡检（设置页）并运行一次后，巡检摘要会出现在这里；也可点击上方“立即运行巡检”。",
                            );
                        });
                }
                for (idx, notification) in notifications.iter().enumerate() {
                    ui.push_id(("notification", idx), |ui| {
                        egui::Frame::NONE
                            .fill(if notification.read {
                                CARD_BG
                            } else {
                                SOFT_ACCENT_BG
                            })
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if notification.read {
                                        badge(ui, "已读", MUTED);
                                    } else {
                                        badge(ui, "未读", ACCENT);
                                    }
                                    ui.label(
                                        RichText::new(&notification.title)
                                            .size(14.0)
                                            .strong(),
                                    );
                                    badge(
                                        ui,
                                        &format!(
                                            "跳转：{}",
                                            nav_target_label(notification.target)
                                        ),
                                        ACCENT_DARK,
                                    );
                                    muted(
                                        ui,
                                        &format!(
                                            "{} UTC",
                                            notification.created_at.format("%Y-%m-%d %H:%M:%S")
                                        ),
                                    );
                                });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&notification.body)
                                            .size(12.5)
                                            .color(Color32::from_rgb(58, 64, 76)),
                                    )
                                    .wrap(),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    if notification.read {
                                        if ui.button("查看对应视图").clicked() {
                                            jump_target = Some(notification.target);
                                        }
                                    } else {
                                        if ui
                                            .button("标为已读并跳转")
                                            .on_hover_text("标记已读并跳到评审视图对应筛选")
                                            .clicked()
                                        {
                                            click_id = Some(notification.id.clone());
                                        }
                                        if ui.small_button("仅标为已读").clicked() {
                                            mark_id = Some(notification.id.clone());
                                        }
                                    }
                                });
                            });
                    });
                    ui.add_space(3.0);
                }

                // Recent patrol result.
                ui.add_space(8.0);
                section_heading(ui, "最近一次巡检");
                match &recent {
                    Some(run) => {
                        egui::Frame::NONE
                            .fill(SOFT_OK_BG)
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                for (idx, line) in patrol_run_summary(run).iter().enumerate() {
                                    let rich = if idx == 0 {
                                        RichText::new(line).size(13.0).strong().color(OK_COLOR)
                                    } else {
                                        RichText::new(line).size(12.0)
                                    };
                                    ui.push_id(("patrol_line", idx), |ui| {
                                        ui.add(egui::Label::new(rich).wrap());
                                    });
                                }
                            });
                    }
                    None => {
                        muted(
                            ui,
                            "尚未运行过巡检。可在上方点击“立即运行巡检”，或在设置页启用定时巡检。",
                        );
                    }
                }
            });

        if mark_all {
            self.mark_all_notifications_read();
        }
        if toggle_pause {
            self.toggle_notifications_paused();
        }
        if patrol_now {
            self.request_patrol_now();
            ui.ctx().request_repaint();
        }
        if let Some(id) = click_id {
            self.click_notification(&id);
            ui.ctx().request_repaint();
        } else if let Some(id) = mark_id {
            match self.runtime.mark_notification_read(&id) {
                Ok(()) => self.notif_message = Some("已标为已读".to_string()),
                Err(err) => self.notif_message = Some(format!("标记已读失败：{err}")),
            }
        } else if let Some(target) = jump_target {
            self.apply_navigation_target(target);
            ui.ctx().request_repaint();
        }
    }
}
