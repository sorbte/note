//! Review / pending view: aggregates doctor findings and note-list review
//! categories, plus index status and rebuild.

use eframe::egui::{self, Color32, RichText};

use crate::app::NoteApp;
use crate::browse::{ReviewCategory, ReviewFilter, ReviewItem, review_counts};
use crate::ui_widgets::{
    CARD_BG, ERR_COLOR, MUTED, OK_COLOR, SOFT_ERR_BG, SOFT_WARN_BG, WARN_COLOR, badge, banner,
    muted, section_heading,
};

fn category_color(category: ReviewCategory) -> Color32 {
    match category {
        ReviewCategory::Expired
        | ReviewCategory::Untrusted
        | ReviewCategory::BrokenLink
        | ReviewCategory::Ambiguous
        | ReviewCategory::DuplicateBlockId
        | ReviewCategory::EmbedCycle
        | ReviewCategory::DuplicateId
        | ReviewCategory::IndexIssue => ERR_COLOR,
        ReviewCategory::ReviewDue | ReviewCategory::Unverified | ReviewCategory::Unmanaged => {
            WARN_COLOR
        }
        ReviewCategory::Inactive | ReviewCategory::Other => MUTED,
    }
}

impl NoteApp {
    pub(crate) fn render_review_view(&mut self, ui: &mut egui::Ui) {
        let mut refresh_clicked = false;
        let mut rebuild_clicked = false;
        let mut filter_click: Option<ReviewFilter> = None;
        let mut open_path: Option<String> = None;
        let mut open_id: Option<String> = None;

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("待处理 / 评审").size(18.0).strong());
            if ui
                .button("重新运行体检")
                .on_hover_text("重新运行 note doctor（只读检查 + 对账派生索引），不修改 Markdown")
                .clicked()
            {
                refresh_clicked = true;
            }
            if ui
                .button("重建索引（仅派生缓存）")
                .on_hover_text("note.reindex()：只重建索引缓存，不修改任何 Markdown")
                .clicked()
            {
                rebuild_clicked = true;
            }
            let count = self.review.items.len();
            badge(
                ui,
                &format!("共 {count} 项"),
                if count > 0 { WARN_COLOR } else { OK_COLOR },
            );
            if let Some(report) = &self.review.report {
                badge(ui, &format!("体检日期 {}", report.today), MUTED);
            }
        });
        muted(
            ui,
            "评审视图是时效与正确性复核入口：来自 doctor 与笔记列表（待复核、已过期、未核实、未信任、解析异常/未纳管、重复 ID、断链/缺失块、重复块 ID、歧义、嵌入环、索引异常等）。只读体检，不提供自动修复或清理；点击条目跳转到对应笔记。",
        );
        if let Some(error) = &self.review.error {
            banner(ui, error, SOFT_ERR_BG, ERR_COLOR);
        }
        if let Some(graph_error) = &self.review.graph_error {
            banner(
                ui,
                &format!("派生链接图不可用：{graph_error}"),
                SOFT_WARN_BG,
                WARN_COLOR,
            );
        }
        if refresh_clicked {
            // Doctor + graph recomputation runs in the background worker; the
            // UI thread only submits the request and repaints when it arrives.
            self.request_base_refresh();
            self.set_status("已请求在后台重新运行体检（只读）；完成后自动刷新");
            ui.ctx().request_repaint();
        }
        if rebuild_clicked {
            // note.reindex() + refresh run in the background worker.
            self.request_reindex_refresh();
            self.set_status("已请求在后台重建索引（仅派生缓存）；完成后自动刷新");
            ui.ctx().request_repaint();
        }
        if self.is_refreshing() {
            badge(ui, "后台刷新中…", MUTED);
        }

        // Category filter chips.
        let counts = review_counts(&self.review.items);
        let group_count: usize = self
            .review
            .items
            .iter()
            .filter(|item| item.category.is_link_structure())
            .count();
        egui::Frame::NONE
            .fill(CARD_BG)
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ui
                        .selectable_label(
                            self.review_filter == ReviewFilter::All,
                            format!("全部 ({})", self.review.items.len()),
                        )
                        .clicked()
                    {
                        filter_click = Some(ReviewFilter::All);
                    }
                    if ui
                        .selectable_label(
                            self.review_filter == ReviewFilter::LinkStructure,
                            format!("断链/歧义/块/嵌入环 ({group_count})"),
                        )
                        .clicked()
                    {
                        filter_click = Some(ReviewFilter::LinkStructure);
                    }
                    for category in ReviewCategory::ALL {
                        let n = counts.get(&category).copied().unwrap_or(0);
                        if n == 0 {
                            continue;
                        }
                        let filter = ReviewFilter::Category(category);
                        if ui
                            .selectable_label(
                                self.review_filter == filter,
                                format!("{} ({n})", category.label()),
                            )
                            .clicked()
                        {
                            filter_click = Some(filter);
                        }
                    }
                });
            });
        if let Some(filter) = filter_click {
            self.review_filter = filter;
        }
        ui.add_space(4.0);

        // Index / doctor summary card.
        if let Some(report) = self.review.report.clone() {
            section_heading(ui, "索引与体检摘要");
            egui::Frame::NONE
                .fill(CARD_BG)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    let cache = &report.cache;
                    ui.horizontal_wrapped(|ui| {
                        badge(
                            ui,
                            if cache.available {
                                "索引可用"
                            } else {
                                "索引不可用"
                            },
                            if cache.available { OK_COLOR } else { ERR_COLOR },
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "缓存 generation：{} · 文档数：{} · manifest：{} · 格式版本：{}",
                                    cache.generation.as_deref().unwrap_or("—"),
                                    cache
                                        .documents
                                        .map(|d| d.to_string())
                                        .unwrap_or_else(|| "—".into()),
                                    cache
                                        .manifest_entries
                                        .map(|d| d.to_string())
                                        .unwrap_or_else(|| "—".into()),
                                    cache.format_version
                                ))
                                .size(12.0),
                            )
                            .wrap(),
                        );
                        muted(ui, &format!("缓存目录：{}", cache.cache_dir));
                        if let Some(err) = &cache.error {
                            banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                        }
                    });
                    let s = &report.summary;
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "问题总数 {} · 未纳管 {} · 重复 ID {} · 断链 {} · 失效附件 {} · 歧义链接 {} · 缺失块 {} · 重复块 ID {} · 缺失标题 {} · 嵌入环 {} · 非法替代 {}",
                                s.issues,
                                s.unmanaged,
                                s.duplicate_ids,
                                s.broken_links,
                                s.broken_attachments,
                                s.ambiguous_links,
                                s.missing_blocks,
                                s.duplicate_block_ids,
                                s.missing_headings,
                                s.embed_cycles,
                                s.invalid_superseded_by
                            ))
                            .size(12.0),
                        )
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "待复核 {} · 已过期 {} · 未核实 {} · 未信任 {} · 信任失效 {} · 生效租约 {}",
                                s.review_due,
                                s.expired,
                                s.unverified,
                                s.untrusted,
                                s.trust_invalidated,
                                s.active_leases
                            ))
                            .size(12.0),
                        )
                        .wrap(),
                    );
                    for lease in &report.active_leases {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "AI 正在编辑：笔记 {}（到期 {} UTC，持有者 {}）",
                                    lease.id, lease.expires_at, lease.holder
                                ))
                                .size(12.0)
                                .color(WARN_COLOR),
                            )
                            .wrap(),
                        );
                    }
                });
            ui.add_space(4.0);
        }

        // Items.
        let items: Vec<ReviewItem> = self
            .review
            .items
            .iter()
            .filter(|item| self.review_filter.matches(item.category))
            .cloned()
            .collect();
        let filter_label = self.review_filter.label();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("当前筛选：{filter_label} · {} 项", items.len()))
                    .size(13.0)
                    .strong(),
            );
        });
        if items.is_empty() {
            egui::Frame::NONE
                .fill(CARD_BG)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(12, 12))
                .show(ui, |ui| {
                    muted(
                        ui,
                        "当前筛选下没有待处理项。可点击“重新运行体检”刷新、切换筛选，或到设置页运行巡检。",
                    );
                });
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("review_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (idx, item) in items.iter().enumerate() {
                    let color = category_color(item.category);
                    ui.push_id(("review_item", idx), |ui| {
                        egui::Frame::NONE
                            .fill(CARD_BG)
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    badge(ui, item.category.label(), color);
                                    let title = crate::ui_widgets::truncate_chars(&item.title, 70);
                                    let title_button =
                                        egui::Button::new(RichText::new(title).size(14.0).strong())
                                            .frame(false);
                                    if item.path.is_some() || item.note_id.is_some() {
                                        if ui
                                            .add(title_button)
                                            .on_hover_text("打开该笔记")
                                            .clicked()
                                        {
                                            if let Some(path) = &item.path {
                                                open_path = Some(path.clone());
                                            } else if let Some(id) = &item.note_id {
                                                open_id = Some(id.clone());
                                            }
                                        }
                                    } else {
                                        ui.add(title_button);
                                    }
                                    if let Some(id) = &item.note_id {
                                        muted(
                                            ui,
                                            &format!(
                                                "id {}",
                                                crate::ui_widgets::truncate_chars(id, 26)
                                            ),
                                        );
                                    }
                                });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&item.detail)
                                            .size(12.5)
                                            .color(Color32::from_rgb(62, 68, 80)),
                                    )
                                    .wrap(),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    if let Some(path) = &item.path {
                                        muted(ui, path);
                                    }
                                    if item.path.is_some() && ui.small_button("打开笔记").clicked()
                                    {
                                        open_path = Some(item.path.clone().unwrap_or_default());
                                    }
                                });
                            });
                    });
                    ui.add_space(3.0);
                }
            });

        if let Some(path) = open_path {
            self.open_note_by_path(&path, None);
        } else if let Some(id) = open_id {
            self.open_note_by_id(&id);
        }
    }
}
