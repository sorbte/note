//! Full-vault / current-note-neighborhood link graph view (egui self-drawn).

use std::collections::HashMap;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Stroke, Vec2};
use note_core::links::LinkKind;

use crate::app::NoteApp;
use crate::browse::ReviewFilter;
use crate::graph::GraphLayout;
use crate::runtime_glue::try_update_settings;
use crate::ui_widgets::{
    ACCENT, ACCENT_DARK, CARD_BG, ERR_COLOR, MUTED, SOFT_ERR_BG, WARN_COLOR, badge, banner, muted,
};

fn edge_color(kind: LinkKind) -> Color32 {
    match kind {
        LinkKind::Wikilink => Color32::from_rgb(47, 111, 237),
        LinkKind::Standard => Color32::from_rgb(96, 125, 160),
        LinkKind::BlockRef => Color32::from_rgb(142, 86, 196),
        LinkKind::Embed => Color32::from_rgb(46, 140, 100),
    }
}

fn link_kind_label(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Standard => "标准链接",
        LinkKind::Wikilink => "wikilink",
        LinkKind::BlockRef => "块引用",
        LinkKind::Embed => "嵌入",
    }
}

impl NoteApp {
    fn persist_graph_prefs(&mut self) {
        let mut settings = self.runtime.settings().clone();
        let layout = self.graph_filter.layout.as_str().to_string();
        let tag = self.graph_filter.tag.trim().to_string();
        if settings.ui.graph_layout == layout
            && settings.ui.graph_show_isolated == self.graph_filter.show_isolated
            && settings.ui.graph_show_broken == self.graph_filter.show_broken
            && settings.ui.graph_tag_filter == tag
        {
            return;
        }
        settings.ui.graph_layout = layout;
        settings.ui.graph_show_isolated = self.graph_filter.show_isolated;
        settings.ui.graph_show_broken = self.graph_filter.show_broken;
        settings.ui.graph_tag_filter = tag;
        match try_update_settings(&mut self.runtime, settings) {
            Ok(_) => self.graph_error = None,
            Err(err) => self.graph_error = Some(err),
        }
    }

    pub(crate) fn render_graph_view(&mut self, ui: &mut egui::Ui) {
        let mut open_path: Option<String> = None;
        let mut goto_review = false;
        let mut filter_changed = false;
        let mut persist_requested = false;

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("链接图谱").size(18.0).strong());
            muted(
                ui,
                "完整链接图谱 / 当前笔记邻域：节点=笔记，边=解析成功的链接/嵌入；自绘节点与边，点击节点打开笔记。",
            );
        });
        muted(
            ui,
            "布局偏好与筛选保存在本机 UI 设置（UiSettings.graph_layout / graph_show_isolated / graph_show_broken / graph_tag_filter），不写入笔记或 frontmatter。",
        );

        // Filter / layout controls.
        egui::Frame::NONE
            .fill(CARD_BG)
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("视图：");
                    let mut neighborhood = self.graph_filter.neighborhood;
                    let has_current = self.session.is_some();
                    if ui
                        .add_enabled(
                            has_current,
                            egui::Button::new("全库").selected(!neighborhood),
                        )
                        .clicked()
                        && neighborhood
                    {
                        neighborhood = false;
                    }
                    if ui
                        .add_enabled(
                            has_current,
                            egui::Button::new("当前笔记邻域").selected(neighborhood),
                        )
                        .on_hover_text("只显示当前笔记与直接相连的邻居")
                        .clicked()
                        && !neighborhood
                    {
                        neighborhood = true;
                    }
                    if !has_current {
                        muted(ui, "（打开一篇笔记后可用邻域视图）");
                    }
                    if neighborhood != self.graph_filter.neighborhood {
                        self.graph_filter.neighborhood = neighborhood;
                        filter_changed = true;
                        persist_requested = true;
                    }
                    ui.separator();
                    ui.label("布局：");
                    let mut layout = self.graph_filter.layout;
                    egui::ComboBox::from_id_salt("graph_layout_combo")
                        .selected_text(layout.label())
                        .show_ui(ui, |ui| {
                            for candidate in [GraphLayout::Circle, GraphLayout::Grid] {
                                ui.selectable_value(&mut layout, candidate, candidate.label());
                            }
                        });
                    if layout != self.graph_filter.layout {
                        self.graph_filter.layout = layout;
                        filter_changed = true;
                        persist_requested = true;
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut self.graph_filter.show_isolated, "显示孤立笔记")
                        .changed()
                    {
                        filter_changed = true;
                        persist_requested = true;
                    }
                    if ui
                        .checkbox(&mut self.graph_filter.show_broken, "显示断链/未解析引用")
                        .changed()
                    {
                        filter_changed = true;
                        persist_requested = true;
                    }
                    ui.separator();
                    ui.label("标签过滤：");
                    let tag_response = ui.add(
                        egui::TextEdit::singleline(&mut self.graph_filter.tag)
                            .desired_width(150.0)
                            .hint_text("例如 rust（留空=全部）"),
                    );
                    if tag_response.changed() {
                        filter_changed = true;
                    }
                    if tag_response.lost_focus() {
                        persist_requested = true;
                    }
                });
            });
        if filter_changed {
            self.refresh_graph();
        }
        if persist_requested {
            self.persist_graph_prefs();
        }
        if let Some(err) = &self.graph_error {
            banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
        }
        ui.add_space(4.0);

        let data = self.graph_data.clone();
        let focus_path = self.session.as_ref().map(|s| s.path.clone());
        ui.horizontal_wrapped(|ui| {
            badge(
                ui,
                &format!(
                    "节点 {} / 全库 {}（已隐藏孤立 {}）",
                    data.nodes.len(),
                    data.total_nodes,
                    data.hidden_isolated
                ),
                ACCENT,
            );
            badge(ui, &format!("边 {}", data.edges.len()), MUTED);
            if data.layout == GraphLayout::Grid {
                badge(ui, "网格布局 grid", MUTED);
            } else {
                badge(ui, "圆形布局 circle", MUTED);
            }
            if self.graph_filter.neighborhood {
                badge(ui, "当前笔记邻域", WARN_COLOR);
            }
            if !data.broken.is_empty() {
                badge(
                    ui,
                    &format!("断链/未解析引用 {}", data.broken.len()),
                    ERR_COLOR,
                );
            }
        });
        ui.add_space(4.0);

        // Canvas.
        let available = ui.available_size();
        let desired = Vec2::new(available.x.max(320.0), (available.y - 170.0).max(340.0));
        let (response, painter) = ui.allocate_painter(desired, egui::Sense::click());
        let rect = response.rect;
        painter.rect_filled(rect, egui::CornerRadius::same(8), CARD_BG);
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(8),
            Stroke::new(1.0, Color32::from_rgb(225, 229, 236)),
            egui::StrokeKind::Inside,
        );
        let pad_x = 70.0f32.min(rect.width() * 0.16);
        let pad_y = 52.0f32.min(rect.height() * 0.14);
        let mut positions: HashMap<&str, Pos2> = HashMap::new();
        for node in &data.nodes {
            let x = rect.left() + pad_x + node.x * (rect.width() - 2.0 * pad_x).max(1.0);
            let y = rect.top() + pad_y + node.y * (rect.height() - 2.0 * pad_y - 12.0).max(1.0);
            positions.insert(node.path.as_str(), Pos2::new(x, y));
        }
        // Edges first.
        for edge in &data.edges {
            let (Some(&from), Some(&to)) = (
                positions.get(edge.from.as_str()),
                positions.get(edge.to.as_str()),
            ) else {
                continue;
            };
            let color = edge_color(edge.kind);
            painter.line_segment([from, to], Stroke::new(1.4, color.gamma_multiply(0.6)));
        }
        // Node hit testing.
        let hit_radius = 16.0f32;
        let nearest = |pointer: Pos2,
                       data: &crate::graph::GraphViewData,
                       positions: &HashMap<&str, Pos2>|
         -> Option<String> {
            let mut best: Option<(f32, String)> = None;
            for node in &data.nodes {
                let Some(pos) = positions.get(node.path.as_str()) else {
                    continue;
                };
                let dist = pos.distance(pointer);
                let radius = if node.is_focus {
                    10.0
                } else {
                    7.0 + (node.degree.min(6) as f32) * 0.8
                };
                if dist <= radius + 8.0 && best.as_ref().is_none_or(|(d, _)| dist < *d) {
                    best = Some((dist, node.path.clone()));
                }
            }
            best.map(|(_, path)| path)
        };
        let clicked_path = if response.clicked() {
            response
                .interact_pointer_pos()
                .and_then(|pos| nearest(pos, &data, &positions))
        } else {
            None
        };
        let hovered_path = response
            .hover_pos()
            .and_then(|pos| nearest(pos, &data, &positions));
        let _ = hit_radius;
        // Nodes.
        for node in &data.nodes {
            let Some(&pos) = positions.get(node.path.as_str()) else {
                continue;
            };
            let radius = if node.is_focus {
                10.0
            } else if node.isolated {
                6.0
            } else {
                7.0 + (node.degree.min(6) as f32) * 0.8
            };
            let hovered = hovered_path.as_deref() == Some(node.path.as_str());
            let fill = if node.is_focus {
                ACCENT
            } else if hovered {
                Color32::from_rgb(90, 140, 240)
            } else if node.isolated {
                Color32::from_rgb(150, 158, 172)
            } else {
                Color32::from_rgb(64, 104, 190)
            };
            if node.has_broken {
                painter.circle_stroke(pos, radius + 3.5, Stroke::new(2.0, ERR_COLOR));
            }
            if node.is_focus || hovered {
                painter.circle_stroke(
                    pos,
                    radius + 4.5,
                    Stroke::new(1.5, if node.is_focus { ACCENT_DARK } else { MUTED }),
                );
            }
            painter.circle_filled(pos, radius, fill);
            let label_color = if node.is_focus {
                ACCENT_DARK
            } else if node.isolated {
                MUTED
            } else {
                Color32::from_rgb(40, 46, 58)
            };
            painter.text(
                pos + Vec2::new(0.0, radius + 5.0),
                Align2::CENTER_TOP,
                crate::ui_widgets::truncate_chars(&node.title, 14),
                FontId::proportional(11.5),
                label_color,
            );
        }
        if data.nodes.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                if data.total_nodes == 0 {
                    "库中还没有笔记"
                } else if !self.graph_filter.tag.trim().is_empty() {
                    "当前标签/筛选下没有可显示的节点"
                } else if self.graph_filter.neighborhood {
                    "当前笔记在筛选后没有可显示的邻域节点"
                } else {
                    "当前筛选下没有可显示的节点（可勾选“显示孤立笔记”）"
                },
                FontId::proportional(14.0),
                MUTED,
            );
        }
        if let Some(path) = hovered_path
            && let Some(node) = data.nodes.iter().find(|n| n.path == path)
        {
            let extra = if node.has_broken {
                " · 有断链/未解析引用（红圈）"
            } else {
                ""
            };
            let _ = response.clone().on_hover_text(format!(
                "{}\n路径：{}\n连接数：{} · {}{}",
                node.title,
                node.path,
                node.degree,
                if node.isolated {
                    "孤立节点"
                } else {
                    "已连接"
                },
                extra
            ));
        }
        if let Some(path) = clicked_path {
            open_path = Some(path);
        }
        if response.clicked() && open_path.is_none() {
            // Click on empty canvas: no-op (keeps current note).
        }

        // Legend.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            badge(ui, "当前笔记（高亮）", ACCENT);
            badge(ui, "普通节点", ACCENT_DARK);
            badge(ui, "孤立节点", MUTED);
            badge(ui, "红圈=有断链/未解析引用", ERR_COLOR);
            for kind in [
                LinkKind::Standard,
                LinkKind::Wikilink,
                LinkKind::BlockRef,
                LinkKind::Embed,
            ] {
                let color = edge_color(kind);
                ui.label(
                    RichText::new(format!("— {}", link_kind_label(kind)))
                        .size(11.5)
                        .color(color),
                );
            }
        });
        if focus_path.is_none() {
            muted(
                ui,
                "提示：打开一篇笔记后，可切换到“当前笔记邻域”查看它的一跳关系。",
            );
        }

        // Broken refs list.
        if !data.broken.is_empty() {
            ui.add_space(4.0);
            egui::CollapsingHeader::new(format!("断链 / 未解析引用（{}）", data.broken.len()))
                .default_open(false)
                .show(ui, |ui| {
                    let mut open_src: Option<String> = None;
                    for (idx, broken) in data.broken.iter().enumerate() {
                        ui.push_id(("broken_ref", idx), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                badge(ui, broken.status, ERR_COLOR);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{} · {}",
                                            broken.raw,
                                            crate::ui_widgets::truncate_chars(
                                                &broken.source_path,
                                                48
                                            )
                                        ))
                                        .size(12.0),
                                    )
                                    .wrap(),
                                );
                                if ui.small_button("打开来源").clicked() {
                                    open_src = Some(broken.source_path.clone());
                                }
                            });
                        });
                    }
                    if ui.button("在评审视图查看链接结构问题").clicked() {
                        goto_review = true;
                    }
                    if let Some(path) = open_src {
                        open_path = Some(path);
                    }
                });
        }

        if let Some(path) = open_path {
            self.open_note_by_path(&path, None);
        }
        if goto_review {
            self.goto_review(ReviewFilter::LinkStructure);
        }
    }
}
