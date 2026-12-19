//! Right side panel: metadata / verification / trust review / backlinks /
//! note actions (export, archive, move, delete).

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Vec2,
};
use note_core::config::ReviewPolicy;
use note_core::links::LinkKind;
use note_core::model::{Actor, FreshnessStatus, NoteKind, NoteStatus};

use crate::app::NoteApp;
use crate::browse::ReviewFilter;
use crate::metadata_form::{
    ExpiresAction, freshness_detail, kind_label, lease_banner_text, status_label,
    trust_summary_lines, verification_basis_label, verification_label,
};
use crate::ui_theme::{
    FAINT as T_FAINT, MUTED as T_MUTED, TEXT as T_TEXT, TEXT_SOFT as T_SOFT, family_medium,
    family_regular, fit_text, hand_cursor, press_feedback,
};
use crate::ui_widgets::{
    ACCENT, ERR_COLOR, MUTED, OK_COLOR, SOFT_ACCENT_BG, SOFT_ERR_BG, SOFT_OK_BG, SOFT_WARN_BG,
    WARN_COLOR, badge, banner, muted, section_heading,
};
use crate::ui_workspace::ContextTab;

fn link_kind_label(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Standard => "标准链接",
        LinkKind::Wikilink => "wikilink",
        LinkKind::BlockRef => "块引用",
        LinkKind::Embed => "嵌入",
    }
}

impl NoteApp {
    /// Reading-mode context rail: "脉络 · N 节" with 大纲 / 反向链接 tabs.
    pub(crate) fn render_context_panel(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let headings: Vec<String> = session
            .buffer
            .doc()
            .blocks
            .iter()
            .filter_map(|block| match &block.kind {
                crate::markdown_blocks::BlockKind::Heading { text, .. } => {
                    let (visible, _) = crate::ui_notes::split_block_label(text);
                    Some(visible)
                }
                _ => None,
            })
            .collect();
        let heading_count = headings.len();
        let backlink_count = self
            .backlinks
            .as_ref()
            .map(|result| result.backlinks.len())
            .unwrap_or(0);
        let left = rect.left() + 14.0;
        let width = rect.width() - 28.0;
        let mut y = rect.top() + 13.0;
        ui.painter().text(
            Pos2::new(left, y + 12.0),
            Align2::LEFT_CENTER,
            "脉络",
            FontId::new(17.0, family_medium()),
            T_TEXT,
        );
        ui.painter().text(
            Pos2::new(left + 42.0, y + 13.0),
            Align2::LEFT_CENTER,
            format!("· {heading_count} 节"),
            FontId::new(11.0, family_regular()),
            T_FAINT,
        );
        y += 34.0;

        // Segmented tabs.
        let tabs_rect = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 30.0));
        ui.painter().rect_filled(
            tabs_rect,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(0, 0, 0, 54),
        );
        let tab_w = (width - 5.0) * 0.5;
        let outline_rect = Rect::from_min_size(
            Pos2::new(tabs_rect.left() + 2.0, tabs_rect.top() + 2.0),
            Vec2::new(tab_w, 26.0),
        );
        let links_rect = Rect::from_min_size(
            Pos2::new(outline_rect.right() + 1.0, tabs_rect.top() + 2.0),
            Vec2::new(tab_w, 26.0),
        );
        let outline_active = self.workspace.context_tab == ContextTab::Outline;
        for (tab_rect, label, count, active, tab) in [
            (
                outline_rect,
                "大纲",
                heading_count,
                outline_active,
                ContextTab::Outline,
            ),
            (
                links_rect,
                "反向链接",
                backlink_count,
                !outline_active,
                ContextTab::Backlinks,
            ),
        ] {
            let resp = ui.interact(
                tab_rect,
                egui::Id::unique(("context_tab", matches!(tab, ContextTab::Backlinks))),
                Sense::click(),
            );
            let tab_hovered = hand_cursor(ui, &resp);
            let tab_pressed = resp.is_pointer_button_down_on();
            if active {
                ui.painter().rect_filled(
                    tab_rect,
                    CornerRadius::same(6),
                    if tab_pressed {
                        Color32::from_rgb(55, 55, 55)
                    } else {
                        Color32::from_rgb(41, 41, 41)
                    },
                );
            } else if tab_hovered || tab_pressed {
                ui.painter().rect_filled(
                    tab_rect,
                    CornerRadius::same(6),
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        if tab_pressed { 22 } else { 10 },
                    ),
                );
            }
            let label_w = ui
                .painter()
                .layout_no_wrap(
                    label.to_string(),
                    FontId::new(12.0, family_regular()),
                    T_TEXT,
                )
                .size()
                .x;
            let count_text = count.to_string();
            let count_w = ui
                .painter()
                .layout_no_wrap(
                    count_text.clone(),
                    FontId::new(10.0, family_regular()),
                    T_FAINT,
                )
                .size()
                .x
                + 8.0;
            let total_w = label_w + 5.0 + count_w;
            let start = tab_rect.center().x - total_w * 0.5;
            ui.painter().text(
                Pos2::new(start, tab_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::new(12.0, family_regular()),
                if active || tab_pressed {
                    T_TEXT
                } else {
                    T_MUTED
                },
            );
            let pill = Rect::from_min_size(
                Pos2::new(start + label_w + 5.0, tab_rect.center().y - 7.5),
                Vec2::new(count_w, 15.0),
            );
            ui.painter().rect_filled(
                pill,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    if active || tab_pressed { 22 } else { 11 },
                ),
            );
            ui.painter().text(
                pill.center(),
                Align2::CENTER_CENTER,
                count_text,
                FontId::new(10.0, family_regular()),
                if active || tab_pressed {
                    T_TEXT
                } else {
                    T_FAINT
                },
            );
            if resp.clicked() {
                self.workspace.context_tab = tab;
            }
            if tab_pressed {
                press_feedback(ui, tab_rect, 6, &resp);
            }
        }
        y += 38.0;

        let panel_rect = Rect::from_min_max(
            Pos2::new(left, y),
            Pos2::new(left + width, rect.bottom() - 10.0),
        );
        let mut open_source: Option<(String, String)> = None;
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("context_body_scope")
                .max_rect(panel_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("context_body_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        match self.workspace.context_tab {
                            ContextTab::Outline => {
                                if headings.is_empty() {
                                    ui.add_space(8.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new("这篇笔记还没有小节标题。")
                                                .size(12.0)
                                                .color(T_FAINT),
                                        )
                                        .wrap(),
                                    );
                                } else {
                                    for (index, heading) in headings.iter().enumerate() {
                                        let row_rect = Rect::from_min_size(
                                            ui.cursor().min,
                                            Vec2::new(width, 30.0),
                                        );
                                        let resp = ui.allocate_rect(row_rect, Sense::click());
                                        let row_hovered = hand_cursor(ui, &resp);
                                        let row_pressed = resp.is_pointer_button_down_on();
                                        let active = self.workspace.outline_active == index;
                                        if active {
                                            ui.painter().rect_filled(
                                                row_rect,
                                                CornerRadius::same(6),
                                                Color32::from_rgba_unmultiplied(
                                                    255,
                                                    255,
                                                    255,
                                                    if row_pressed { 28 } else { 15 },
                                                ),
                                            );
                                        } else if row_hovered || row_pressed {
                                            ui.painter().rect_filled(
                                                row_rect,
                                                CornerRadius::same(6),
                                                Color32::from_rgba_unmultiplied(
                                                    255,
                                                    255,
                                                    255,
                                                    if row_pressed { 22 } else { 9 },
                                                ),
                                            );
                                        }
                                        let text = fit_text(
                                            ui,
                                            heading,
                                            12.0,
                                            family_medium(),
                                            width - 22.0,
                                        );
                                        ui.painter().text(
                                            Pos2::new(row_rect.left() + 12.0, row_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            text,
                                            FontId::new(12.0, family_medium()),
                                            if active || row_pressed {
                                                T_TEXT
                                            } else {
                                                T_SOFT
                                            },
                                        );
                                        let clicked = resp.clicked();
                                        if row_pressed {
                                            press_feedback(ui, row_rect, 6, &resp);
                                        }
                                        let _ =
                                            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if clicked {
                                            self.workspace.outline_active = index;
                                            self.workspace.scroll_to_heading = Some(index);
                                        }
                                    }
                                }
                            }
                            ContextTab::Backlinks => {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                let backlinks = self.backlinks.clone();
                                match backlinks {
                                    None => {
                                        if let Some(err) = &self.backlinks_error {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "反向链接读取失败：{err}"
                                                    ))
                                                    .size(11.5)
                                                    .color(T_MUTED),
                                                )
                                                .wrap(),
                                            );
                                        } else {
                                            ui.add_space(6.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new("正在读取反向链接…")
                                                        .size(12.0)
                                                        .color(T_FAINT),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    }
                                    Some(result) if result.backlinks.is_empty() => {
                                        ui.add_space(6.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new("还没有其它笔记链接到这里。")
                                                    .size(12.0)
                                                    .color(T_FAINT),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    Some(result) => {
                                        for (index, link) in result.backlinks.iter().enumerate() {
                                            let shell = egui::Frame::NONE
                                                .fill(Color32::from_rgba_unmultiplied(
                                                    255, 255, 255, 10,
                                                ))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(egui::Margin::symmetric(10, 9))
                                                .show(ui, |ui| {
                                                    ui.set_width(width - 20.0);
                                                    ui.horizontal(|ui| {
                                                        let source = fit_text(
                                                            ui,
                                                            &link.source_title,
                                                            12.0,
                                                            family_medium(),
                                                            width - 82.0,
                                                        );
                                                        ui.label(
                                                            RichText::new(source)
                                                                .size(12.0)
                                                                .family(family_medium())
                                                                .color(T_SOFT),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                let kind = match link.kind {
                                                                    LinkKind::BlockRef => "块引用",
                                                                    LinkKind::Embed => "嵌入",
                                                                    _ => "引用",
                                                                };
                                                                let pill = Rect::from_min_size(
                                                                    ui.cursor().min,
                                                                    Vec2::new(36.0, 17.0),
                                                                );
                                                                ui.allocate_rect(
                                                                    pill,
                                                                    Sense::hover(),
                                                                );
                                                                ui.painter().rect_filled(
                                                                    pill,
                                                                    CornerRadius::same(4),
                                                                    Color32::from_rgba_unmultiplied(
                                                                        255, 255, 255, 14,
                                                                    ),
                                                                );
                                                                ui.painter().text(
                                                                    pill.center(),
                                                                    Align2::CENTER_CENTER,
                                                                    kind,
                                                                    FontId::new(
                                                                        10.0,
                                                                        family_medium(),
                                                                    ),
                                                                    T_FAINT,
                                                                );
                                                            },
                                                        );
                                                    });
                                                    ui.add_space(4.0);
                                                    let quote = if link.context.trim().is_empty() {
                                                        link.raw.clone()
                                                    } else {
                                                        link.context.clone()
                                                    };
                                                    ui.add(
                                                            egui::Label::new(
                                                                RichText::new(format!(
                                                                    "“{}”",
                                                                    quote.trim()
                                                                ))
                                                                .size(12.0)
                                                                .color(Color32::from_rgb(
                                                                    195, 195, 195,
                                                                )),
                                                            )
                                                            .wrap(),
                                                        );
                                                });
                                            let cr = ui.interact(
                                                shell.response.rect,
                                                egui::Id::unique(("backlink_card", index)),
                                                Sense::click(),
                                            );
                                            let cr_hovered = hand_cursor(ui, &cr);
                                            let cr_pressed = cr.is_pointer_button_down_on();
                                            if cr_hovered || cr_pressed {
                                                ui.painter().rect_filled(
                                                    shell.response.rect,
                                                    CornerRadius::same(8),
                                                    Color32::from_rgba_unmultiplied(
                                                        255,
                                                        255,
                                                        255,
                                                        if cr_pressed { 26 } else { 8 },
                                                    ),
                                                );
                                            }
                                            if cr_pressed {
                                                press_feedback(ui, shell.response.rect, 8, &cr);
                                            }
                                            if cr.clicked() {
                                                open_source = Some((
                                                    link.source_path.clone(),
                                                    link.source_title.clone(),
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    });
            },
        );
        if let Some((path, title)) = open_source {
            self.workspace_open_note_path(&path, &title);
        }
    }

    #[allow(dead_code)]
    pub(crate) fn render_right_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("note_right_panel")
            .resizable(true)
            .default_size(370.0)
            .min_size(310.0)
            .max_size(600.0)
            .show(ui, |ui| {
                let Some(session) = self.session.clone() else {
                    ui.add_space(10.0);
                    muted(ui, "未打开笔记");
                    return;
                };
                egui::ScrollArea::vertical()
                    .id_salt("right_panel_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Header.
                        ui.label(
                            RichText::new(&session.title)
                                .size(17.0)
                                .strong()
                                .color(ACCENT),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} · revision {}",
                                    session.path,
                                    short_revision(&session.revision)
                                ))
                                .size(11.0)
                                .color(MUTED),
                            )
                            .wrap(),
                        );
                        let fcolor = match session.freshness {
                            FreshnessStatus::Fresh => OK_COLOR,
                            FreshnessStatus::ReviewDue => WARN_COLOR,
                            FreshnessStatus::Unverified => MUTED,
                            FreshnessStatus::Expired => ERR_COLOR,
                            FreshnessStatus::Inactive => MUTED,
                        };
                        ui.horizontal_wrapped(|ui| {
                            badge(
                                ui,
                                &freshness_detail(session.freshness, session.inactive_reason),
                                fcolor,
                            );
                            badge(
                                ui,
                                &crate::metadata_form::trust_state_label(&session.trust),
                                if session.trust.effective == note_core::model::TrustState::Trusted {
                                    OK_COLOR
                                } else {
                                    WARN_COLOR
                                },
                            );
                            if session.unmanaged {
                                badge(ui, "未纳管", WARN_COLOR);
                            }
                            if session.conflict.is_some() {
                                badge(ui, "存在冲突：请在正文上方处理", ERR_COLOR);
                            }
                            if session.external_deleted {
                                badge(ui, "文件已在外部删除", ERR_COLOR);
                            }
                        });

                        // Lease banner.
                        if let Some(lease) = &session.lease {
                            egui::Frame::NONE
                                .fill(SOFT_WARN_BG)
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(lease_banner_text(lease))
                                                .size(12.5)
                                                .strong()
                                                .color(WARN_COLOR),
                                        )
                                        .wrap(),
                                    );
                                    muted(
                                        ui,
                                        "AI 持有有效任务租约；人工保存、接管、删除或移动都会使租约失效（旧 AI token 随即被 core 拒绝）。",
                                    );
                                    if ui
                                        .button("接管并继续编辑（使 AI 租约失效）")
                                        .clicked()
                                    {
                                        self.take_over_lease();
                                    }
                                });
                            ui.add_space(4.0);
                        }
                        if session.external_deleted {
                            banner(
                                ui,
                                "磁盘上的笔记文件已被删除或移走。本地缓冲区保留用于查看，但无法保存；请关闭此笔记（如文件恢复后会自动重新加载）。",
                                SOFT_ERR_BG,
                                ERR_COLOR,
                            );
                            if ui.button("关闭此笔记（不保存）").clicked() {
                                self.close_session();
                                return;
                            }
                        }

                        // Metadata / freshness panel.
                        let mut do_adopt = false;
                        let mut save_metadata_clicked = false;
                        egui::CollapsingHeader::new("元数据 / 时效")
                            .default_open(true)
                            .show(ui, |ui| {
                                let today = session.today;
                                muted(
                                    ui,
                                    &format!(
                                        "派生时效：{}（今天 {today}；状态由日期实时计算，不落盘）",
                                        freshness_detail(session.freshness, session.inactive_reason)
                                    ),
                                );
                                match (&session.metadata, self.metadata_form.as_mut()) {
                                    (Some(meta), Some(form)) => {
                                        egui::Grid::new("metadata_grid")
                                            .num_columns(2)
                                            .spacing([8.0, 6.0])
                                            .show(ui, |ui| {
                                                ui.label("标题");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.title)
                                                        .desired_width(f32::INFINITY),
                                                );
                                                ui.end_row();

                                                ui.label("kind");
                                                egui::ComboBox::from_id_salt("meta_kind")
                                                    .selected_text(kind_label(form.kind))
                                                    .show_ui(ui, |ui| {
                                                        for k in [
                                                            NoteKind::Knowledge,
                                                            NoteKind::Project,
                                                            NoteKind::Log,
                                                        ] {
                                                            ui.selectable_value(
                                                                &mut form.kind,
                                                                k,
                                                                kind_label(k),
                                                            );
                                                        }
                                                    });
                                                ui.end_row();

                                                ui.label("status");
                                                egui::ComboBox::from_id_salt("meta_status")
                                                    .selected_text(status_label(form.status))
                                                    .show_ui(ui, |ui| {
                                                        for s in [
                                                            NoteStatus::Active,
                                                            NoteStatus::Deprecated,
                                                            NoteStatus::Archived,
                                                        ] {
                                                            ui.selectable_value(
                                                                &mut form.status,
                                                                s,
                                                                status_label(s),
                                                            );
                                                        }
                                                    });
                                                ui.end_row();

                                                ui.label("tags");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.tags)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("逗号分隔，自动小写去重"),
                                                );
                                                ui.end_row();

                                                ui.label("summary");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.summary)
                                                        .desired_width(f32::INFINITY),
                                                );
                                                ui.end_row();

                                                ui.label("applies_to");
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut form.applies_to)
                                                        .desired_rows(2)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("每行一项：适用环境/版本"),
                                                );
                                                ui.end_row();

                                                ui.label("sources");
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut form.sources)
                                                        .desired_rows(2)
                                                        .desired_width(f32::INFINITY)
                                                        .hint_text("每行一项：来源链接/记录"),
                                                );
                                                ui.end_row();

                                                ui.label("review_after");
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut form.review_after,
                                                    )
                                                    .desired_width(f32::INFINITY)
                                                    .hint_text("YYYY-MM-DD；留空=清空"),
                                                );
                                                ui.end_row();

                                                ui.label("expires_at");
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut form.expires_at,
                                                    )
                                                    .desired_width(f32::INFINITY)
                                                    .hint_text("YYYY-MM-DD；留空=清空"),
                                                );
                                                ui.end_row();

                                                ui.label("superseded_by");
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut form.superseded_by,
                                                    )
                                                    .desired_width(f32::INFINITY)
                                                    .hint_text("替代它的新笔记 ID；留空=清空"),
                                                );
                                                ui.end_row();
                                            });
                                        muted(
                                            ui,
                                            &format!(
                                                "只保存改动字段（未改动字段不提交）；当前已核实：{}；核实依据：{}；来源：{}",
                                                verification_label(Some(meta)),
                                                verification_basis_label(Some(meta)),
                                                if meta.sources.is_empty() {
                                                    "—".to_string()
                                                } else {
                                                    meta.sources.join("；")
                                                }
                                            ),
                                        );
                                        ui.horizontal(|ui| {
                                            if ui
                                                .button("保存元数据（仅改动字段）")
                                                .on_hover_text("只提交与当前基线不同的元数据字段，不重写正文")
                                                .clicked()
                                            {
                                                save_metadata_clicked = true;
                                            }
                                        });
                                    }
                                    (None, _) => {
                                        banner(
                                            ui,
                                            "未纳管笔记：缺少有效 frontmatter/ID，不能通过 note 保存或评审。可点击“纳管（adopt）”：保留原文件全部文本作为正文，由 core 分配新 ID 与系统字段。",
                                            SOFT_WARN_BG,
                                            WARN_COLOR,
                                        );
                                        if ui
                                            .button("纳管（adopt，保留原文）")
                                            .on_hover_text("仅人工入口：保留原文件全部文本作为正文后分配新 ID 与 frontmatter")
                                            .clicked()
                                        {
                                            do_adopt = true;
                                        }
                                    }
                                    _ => {}
                                }
                                if let Some(err) = &self.metadata_error {
                                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                                }
                            });
                        if do_adopt {
                            self.adopt_current();
                        }
                        if save_metadata_clicked {
                            self.save_metadata_only();
                        }

                        // Verification panel.
                        let mut do_verify = false;
                        egui::CollapsingHeader::new("核实（标记已核实）")
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(verification_label(session.metadata.as_ref()))
                                            .strong()
                                            .size(13.0),
                                    )
                                    .wrap(),
                                );
                                muted(
                                    ui,
                                    &format!(
                                        "核实依据：{}。核实记录的是人工声明；AI 核实会显示为“AI 已核实”，不会显示为人工认证。经本界面核实记为 human。",
                                        verification_basis_label(session.metadata.as_ref())
                                    ),
                                );
                                let expired = session.freshness == FreshnessStatus::Expired;
                                if expired {
                                    banner(
                                        ui,
                                        "笔记已过期：core 要求核实同时给出新的未来 expires_at，或显式清空 expires_at，否则返回 INVALID_INPUT。",
                                        SOFT_WARN_BG,
                                        WARN_COLOR,
                                    );
                                }
                                let form = &mut self.verify_form;
                                ui.label("核实依据 verification_basis（可选，建议填写）");
                                ui.add(
                                    egui::TextEdit::singleline(&mut form.basis)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("实测/查证依据"),
                                );
                                ui.horizontal(|ui| {
                                    ui.label("复核策略");
                                    egui::ComboBox::from_id_salt("verify_policy")
                                        .selected_text(match form.review_policy {
                                            None => "使用 vault 默认策略",
                                            Some(ReviewPolicy::Fast) => "fast",
                                            Some(ReviewPolicy::Normal) => "normal",
                                            Some(ReviewPolicy::Slow) => "slow",
                                            Some(ReviewPolicy::None) => "none（不安排复核）",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut form.review_policy,
                                                None,
                                                "使用 vault 默认策略",
                                            );
                                            ui.selectable_value(
                                                &mut form.review_policy,
                                                Some(ReviewPolicy::Fast),
                                                "fast",
                                            );
                                            ui.selectable_value(
                                                &mut form.review_policy,
                                                Some(ReviewPolicy::Normal),
                                                "normal",
                                            );
                                            ui.selectable_value(
                                                &mut form.review_policy,
                                                Some(ReviewPolicy::Slow),
                                                "slow",
                                            );
                                            ui.selectable_value(
                                                &mut form.review_policy,
                                                Some(ReviewPolicy::None),
                                                "none（不安排复核）",
                                            );
                                        });
                                });
                                muted(
                                    ui,
                                    "复核策略与“自定义复核日期”只能二选一（或都留空使用 vault 默认策略）。",
                                );
                                ui.label("自定义复核日期 review_after（可选，YYYY-MM-DD）");
                                ui.add(
                                    egui::TextEdit::singleline(&mut form.review_after)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("留空则按策略计算"),
                                );
                                // Expires action.
                                let mut mode = match &form.expires_action {
                                    ExpiresAction::Keep => 0u8,
                                    ExpiresAction::Clear => 1,
                                    ExpiresAction::Set(_) => 2,
                                };
                                let mut date_text = match &form.expires_action {
                                    ExpiresAction::Set(s) => s.clone(),
                                    _ => String::new(),
                                };
                                let before_mode = mode;
                                ui.horizontal_wrapped(|ui| {
                                    ui.radio_value(&mut mode, 0, "保持 expires_at 不变");
                                    ui.radio_value(&mut mode, 1, "清空 expires_at");
                                    ui.radio_value(&mut mode, 2, "设置新的 expires_at");
                                });
                                if mode == 2 || before_mode == 2 {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut date_text)
                                            .desired_width(f32::INFINITY)
                                            .hint_text("新的未来日期 YYYY-MM-DD"),
                                    );
                                }
                                form.expires_action = match mode {
                                    0 => ExpiresAction::Keep,
                                    1 => ExpiresAction::Clear,
                                    _ => ExpiresAction::Set(date_text),
                                };
                                if let Some(err) = &self.verify_error {
                                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                                }
                                if ui
                                    .button("标记已核实（记为人工资质）")
                                    .on_hover_text("调用 note.verify，verification_basis 为核实依据，verified_by=human")
                                    .clicked()
                                {
                                    do_verify = true;
                                }
                            });
                        if do_verify {
                            self.submit_verify();
                        }

                        // Trust review panel.
                        let mut do_promote = false;
                        let mut do_demote = false;
                        egui::CollapsingHeader::new("信任评审")
                            .default_open(false)
                            .show(ui, |ui| {
                                for line in trust_summary_lines(&session.trust) {
                                    ui.add(
                                        egui::Label::new(RichText::new(line).size(12.5)).wrap(),
                                    );
                                }
                                if session.trust.reviewed_by == Some(Actor::Ai) {
                                    muted(
                                        ui,
                                        "注意：这是 AI 评审记录（trust_reviewed_by=ai），不是人工认证；AI 自主评审不能替代人工判断。",
                                    );
                                }
                                muted(
                                    ui,
                                    "提升为可信必须填写评审依据（basis）；通过本界面评审记为 human。正文变化后信任自动失效，需重新评审。",
                                );
                                ui.label("评审依据 basis（提升时必填）");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.trust_basis)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("例如：已核对来源并实测"),
                                );
                                if let Some(err) = &self.trust_error {
                                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button("提升为可信（人工评审）").clicked() {
                                        do_promote = true;
                                    }
                                    if ui.button("降为未信任（人工评审）").clicked() {
                                        do_demote = true;
                                    }
                                });
                            });
                        if do_promote {
                            self.submit_trust(true);
                        }
                        if do_demote {
                            self.submit_trust(false);
                        }

                        // Backlinks panel.
                        egui::CollapsingHeader::new("反向链接")
                            .default_open(true)
                            .show(ui, |ui| {
                                let backlinks = self.backlinks.clone();
                                let backlinks_error = self.backlinks_error.clone();
                                let outbound = self.outbound.clone();
                                let link_graph = self.link_graph.clone();
                                let session_title = session.title.clone();
                                let session_path = session.path.clone();
                                let session_aliases: Vec<String> = session
                                    .metadata
                                    .as_ref()
                                    .map(|m| {
                                        m.aliases
                                            .iter()
                                            .map(|a| a.trim().to_lowercase())
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let mut open_source: Option<String> = None;
                                if let Some(err) = &backlinks_error {
                                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                                }
                                match &backlinks {
                                    Some(result) if !result.backlinks.is_empty() => {
                                        muted(
                                            ui,
                                            &format!(
                                                "共 {} 条入站链接（来源笔记 / 块或标题上下文 / 链接类型）；点击打开来源笔记。",
                                                result.backlinks.len()
                                            ),
                                        );
                                        for (idx, link) in result.backlinks.iter().enumerate() {
                                            egui::Frame::NONE
                                                .fill(SOFT_ACCENT_BG)
                                                .corner_radius(egui::CornerRadius::same(5))
                                                .inner_margin(egui::Margin::symmetric(8, 6))
                                                .show(ui, |ui| {
                                                    ui.push_id(("backlink", idx), |ui| {
                                                        ui.horizontal_wrapped(|ui| {
                                                            let source_title = if link.source_title.trim().is_empty() {
                                                                link.source_path.clone()
                                                            } else {
                                                                link.source_title.clone()
                                                            };
                                                            if ui
                                                                .add(
                                                                    egui::Button::new(
                                                                        RichText::new(source_title)
                                                                            .strong()
                                                                            .size(12.5),
                                                                    )
                                                                    .frame(false),
                                                                )
                                                                .on_hover_text(format!(
                                                                    "打开来源：{}",
                                                                    link.source_path
                                                                ))
                                                                .clicked()
                                                            {
                                                                open_source = Some(link.source_path.clone());
                                                            }
                                                            badge(ui, link_kind_label(link.kind), ACCENT);
                                                            if let Some(block) = &link.target_block {
                                                                badge(ui, &format!("目标块 #^{block}"), ACCENT);
                                                            }
                                                            if let Some(block) = &link.source_block_id {
                                                                badge(ui, &format!("来源块 #^{block}"), MUTED);
                                                            }
                                                            if let Some(heading) = &link.source_heading {
                                                                badge(ui, &format!("来源标题「{heading}」"), MUTED);
                                                            }
                                                        });
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(format!(
                                                                    "上下文：{}",
                                                                    crate::ui_widgets::truncate_chars(&link.context, 140)
                                                                ))
                                                                .size(12.0)
                                                                .color(MUTED),
                                                            )
                                                            .wrap(),
                                                        );
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(format!(
                                                                    "{} · 状态：{}",
                                                                    link.raw,
                                                                    link.status_label()
                                                                ))
                                                                .size(11.0)
                                                                .color(MUTED),
                                                            )
                                                            .wrap(),
                                                        );
                                                    });
                                                });
                                            ui.add_space(2.0);
                                        }
                                    }
                                    Some(_) => {
                                        muted(ui, "暂无入站链接（或尚未建立引用）。");
                                    }
                                    None => {}
                                }
                                let unresolved: Vec<_> =
                                    outbound.iter().filter(|l| !l.resolved).collect();
                                if !unresolved.is_empty() {
                                    ui.add_space(4.0);
                                    banner(
                                        ui,
                                        &format!(
                                            "本笔记有 {} 条断链 / 歧义 / 缺失目标链接（标红显示）：",
                                            unresolved.len()
                                        ),
                                        SOFT_ERR_BG,
                                        ERR_COLOR,
                                    );
                                    for link in unresolved {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "· {}（{}）",
                                                    link.raw,
                                                    link.status_label()
                                                ))
                                                .size(12.0)
                                                .color(ERR_COLOR),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    if ui.button("在评审视图查看链接问题").clicked() {
                                        self.goto_review(ReviewFilter::LinkStructure);
                                    }
                                }
                                // Unresolved/ambiguous links elsewhere that appear to name this note.
                                if let Some(graph) = &link_graph {
                                    let title_l = session_title.trim().to_lowercase();
                                    let stem_l = session_path
                                        .rsplit('/')
                                        .next()
                                        .unwrap_or("")
                                        .trim_end_matches(".md")
                                        .to_lowercase();
                                    let candidates: Vec<&note_core::links::ResolvedLink> = graph
                                        .links
                                        .iter()
                                        .filter(|l| {
                                            if l.resolved || l.source_path == session_path {
                                                return false;
                                            }
                                            let target = l
                                                .target_note
                                                .trim()
                                                .trim_end_matches(".md")
                                                .trim_start_matches("./")
                                                .to_lowercase();
                                            if target.is_empty() {
                                                return false;
                                            }
                                            target == title_l
                                                || target == stem_l
                                                || session_aliases.iter().any(|a| a == &target)
                                                || (!stem_l.is_empty()
                                                    && target.ends_with(&format!("/{stem_l}")))
                                        })
                                        .collect();
                                    if !candidates.is_empty() {
                                        ui.add_space(4.0);
                                        banner(
                                            ui,
                                            &format!(
                                                "可能指向本笔记的断链 / 歧义引用（{} 条，未计入上方入站链接）：",
                                                candidates.len()
                                            ),
                                            SOFT_WARN_BG,
                                            WARN_COLOR,
                                        );
                                        for (idx, link) in candidates.iter().enumerate() {
                                            ui.push_id(("inbound_broken", idx), |ui| {
                                                ui.horizontal_wrapped(|ui| {
                                                    badge(ui, link.status_label(), ERR_COLOR);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "{} → {}",
                                                                if link.source_title.trim().is_empty() {
                                                                    link.source_path.clone()
                                                                } else {
                                                                    link.source_title.clone()
                                                                },
                                                                link.raw
                                                            ))
                                                            .size(12.0),
                                                        )
                                                        .wrap(),
                                                    );
                                                    if ui.small_button("打开来源").clicked() {
                                                        open_source = Some(link.source_path.clone());
                                                    }
                                                });
                                            });
                                        }
                                    }
                                }
                                if let Some(path) = open_source {
                                    self.open_note_by_path(&path, None);
                                }
                            });

                        // Note actions.
                        let mut do_export = false;
                        let mut do_archive = false;
                        let mut do_move = false;
                        let mut ask_delete = false;
                        let mut confirm_delete = false;
                        let mut cancel_delete = false;
                        let mut discard_clicked = false;
                        let export_result = self.export_result.clone();
                        let move_report = self.move_ui.report.clone();
                        let move_error = self.move_ui.error.clone();
                        let delete_error = self.delete_error.clone();
                        let export_ok = matches!(export_result, Some(Ok(_)));
                        egui::CollapsingHeader::new("分享导出与笔记操作")
                            .default_open(true)
                            .show(ui, |ui| {
                                section_heading(ui, "HTML 导出（阅读预览）");
                                muted(
                                    ui,
                                    "导出到 vault/exports/<清理后的标题>.html（安全转义原始 HTML、不含脚本、不自动加载远程资源，并包含时效/信任/核实者与来源信息）。",
                                );
                                if ui.button("导出当前笔记为 HTML").clicked() {
                                    do_export = true;
                                }
                                match &export_result {
                                    Some(Ok(path)) => banner(
                                        ui,
                                        &format!("已生成：{}", path.display()),
                                        SOFT_OK_BG,
                                        OK_COLOR,
                                    ),
                                    Some(Err(err)) => banner(ui, err, SOFT_ERR_BG, ERR_COLOR),
                                    None => {}
                                }
                                let _ = export_ok;

                                section_heading(ui, "归档（保留在库中）");
                                muted(
                                    ui,
                                    "归档设置 status=archived：仍保留在库中，默认列表/搜索不返回，可在评审视图查看；不等于删除。",
                                );
                                let archived = session
                                    .metadata
                                    .as_ref()
                                    .is_some_and(|m| m.status == NoteStatus::Archived);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(!archived && session.metadata.is_some(), egui::Button::new("归档此笔记"))
                                        .clicked()
                                    {
                                        do_archive = true;
                                    }
                                    if archived {
                                        badge(ui, "当前已归档", MUTED);
                                    }
                                });

                                section_heading(ui, "重命名 / 移动");
                                muted(
                                    ui,
                                    "保留稳定 id 与 revision；只移动笔记文件，不移动附件或目录；入站链接更新跨多篇、非事务，部分失败会如实列出。",
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.move_ui.new_path)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("新的 vault 内相对路径（.md）"),
                                );
                                ui.checkbox(&mut self.move_ui.update_backlinks, "同时尽力更新入站链接（标准链接/wikilink/块引用/嵌入）");
                                if ui
                                    .add_enabled(
                                        session.metadata.is_some(),
                                        egui::Button::new("执行重命名 / 移动"),
                                    )
                                    .clicked()
                                {
                                    do_move = true;
                                }
                                if let Some(err) = &move_error {
                                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                                }
                                if let Some(report) = &move_report {
                                    egui::Frame::NONE
                                        .fill(SOFT_ACCENT_BG)
                                        .corner_radius(egui::CornerRadius::same(5))
                                        .inner_margin(egui::Margin::symmetric(8, 6))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(format!("移动报告：{} → {}", report.old_path, report.new_path)).strong().size(12.5));
                                            ui.add(egui::Label::new(RichText::new(format!("入站链接已更新 {} 篇：{}", report.updated.len(), if report.updated.is_empty() { "—".to_string() } else { report.updated.join("，") })).size(12.0)).wrap());
                                            if report.failed.is_empty() {
                                                ui.label(RichText::new("入站链接失败：无").size(12.0).color(OK_COLOR));
                                            } else {
                                                for (path, code, message) in &report.failed {
                                                    ui.add(egui::Label::new(RichText::new(format!("更新失败：{path} [{code}] {message}")).size(12.0).color(ERR_COLOR)).wrap());
                                                }
                                            }
                                            for warning in &report.warnings {
                                                ui.add(egui::Label::new(RichText::new(format!("警告：{warning}")).size(11.5).color(WARN_COLOR)).wrap());
                                            }
                                        });
                                }

                                section_heading(ui, "直接删除（没有回收站）");
                                if session.metadata.is_some() {
                                    if !self.delete_intent.is_armed() {
                                        if ui
                                            .button("删除笔记…")
                                            .on_hover_text("先显示不可恢复警告并要求二次确认；本次删除意图生成一个幂等键，失败/冲突后重新确认会沿用同一键，直到成功或明确取消")
                                            .clicked()
                                        {
                                            ask_delete = true;
                                        }
                                    } else {
                                        egui::Frame::NONE
                                            .fill(SOFT_ERR_BG)
                                            .stroke(egui::Stroke::new(1.0, ERR_COLOR))
                                            .corner_radius(egui::CornerRadius::same(6))
                                            .inner_margin(egui::Margin::symmetric(10, 8))
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new("确认直接删除这篇笔记？")
                                                            .strong()
                                                            .color(ERR_COLOR),
                                                    ),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(
                                                            "直接删除没有回收站、没有软删除、不可撤销/恢复（除外部备份，例如手动 Git 或备份副本）；会立即移除当前笔记文件并更新索引。若确认失败或冲突，再次确认会沿用同一幂等键（避免“已删除但报错”后的重复风险）；取消或关闭笔记会作废该键。",
                                                        )
                                                        .size(12.0),
                                                    )
                                                    .wrap(),
                                                );
                                                ui.horizontal_wrapped(|ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("确认直接删除（不可恢复）")
                                                                    .color(ERR_COLOR),
                                                            )
                                                            .fill(SOFT_ERR_BG),
                                                        )
                                                        .clicked()
                                                    {
                                                        confirm_delete = true;
                                                    }
                                                    if ui.button("取消").clicked() {
                                                        cancel_delete = true;
                                                    }
                                                });
                                            });
                                    }
                                }
                                if let Some(err) = &delete_error {
                                    banner(ui, err, SOFT_ERR_BG, ERR_COLOR);
                                }
                                if session.metadata.is_some() {
                                    ui.add_space(6.0);
                                    if ui
                                        .add_enabled(
                                            session.buffer.is_dirty(),
                                            egui::Button::new("放弃未保存的正文修改"),
                                        )
                                        .clicked()
                                    {
                                        discard_clicked = true;
                                    }
                                }
                            });
                        if do_export {
                            self.export_current();
                        }
                        if do_archive {
                            self.archive_current();
                        }
                        if do_move {
                            self.move_current();
                        }
                        if ask_delete {
                            self.begin_delete_confirmation();
                        }
                        if cancel_delete {
                            self.cancel_delete_confirmation();
                        }
                        if confirm_delete {
                            self.confirm_delete();
                        }
                        if discard_clicked {
                            self.discard_unsaved_changes();
                        }

                        // Warnings.
                        if !session.warnings.is_empty() {
                            egui::CollapsingHeader::new(format!(
                                "警告与提示（{}）",
                                session.warnings.len()
                            ))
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
                        ui.add_space(12.0);
                    });
            });
    }
}

pub(crate) fn short_revision(revision: &str) -> String {
    let digest = revision.strip_prefix("blake3:").unwrap_or(revision);
    digest.chars().take(12).collect()
}
