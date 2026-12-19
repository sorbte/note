//! Shared egui visual helpers: badges, banners, styled inline Markdown
//! rendering and read-only embed cards.
//!
//! Rendering never interprets raw HTML, never loads remote images and never
//! uses `egui::Link`/`OpenUrl` (which would auto-open a browser); link clicks
//! are returned to the caller for explicit validation.

use eframe::egui::{self, Color32, RichText};
use note_core::links::ResolvedLink;

use crate::embed::{EmbedNode, EmbedStatus};
use crate::markdown_blocks::{InlineKind, tokenize_inline};
use crate::security::{is_allowed_external_url, is_external_target};

// Legacy helper palette, retuned for the dark monochrome redesign. New UI
// modules use `ui_theme` directly; these keep the few remaining shared helpers
// (conflict/diff, embed cards, dream tests) on the same neutral scale.
pub const ACCENT: Color32 = Color32::from_rgb(232, 232, 232);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(202, 202, 202);
pub const OK_COLOR: Color32 = Color32::from_rgb(237, 237, 237);
pub const WARN_COLOR: Color32 = Color32::from_rgb(196, 196, 196);
pub const ERR_COLOR: Color32 = Color32::from_rgb(243, 243, 243);
pub const MUTED: Color32 = Color32::from_rgb(158, 158, 158);
pub const CARD_BG: Color32 = Color32::from_rgb(30, 30, 30);
pub const CARD_BORDER: Color32 = Color32::from_rgb(48, 48, 48);
pub const SOFT_ACCENT_BG: Color32 = Color32::from_rgb(46, 46, 46);
pub const SOFT_OK_BG: Color32 = Color32::from_rgb(42, 46, 42);
pub const SOFT_WARN_BG: Color32 = Color32::from_rgb(48, 46, 40);
pub const SOFT_ERR_BG: Color32 = Color32::from_rgb(52, 42, 42);
pub const SOFT_MUTED_BG: Color32 = Color32::from_rgb(42, 42, 42);

pub fn soft_bg(color: Color32) -> Color32 {
    if color == ACCENT || color == ACCENT_DARK {
        SOFT_ACCENT_BG
    } else if color == OK_COLOR {
        SOFT_OK_BG
    } else if color == WARN_COLOR {
        SOFT_WARN_BG
    } else if color == ERR_COLOR {
        SOFT_ERR_BG
    } else {
        SOFT_MUTED_BG
    }
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .fill(soft_bg(color))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).size(11.0).color(color))
                    .selectable(false)
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

pub fn banner(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    let width = ui.available_width();
    egui::Frame::NONE
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(60.0));
            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(fg)).wrap());
        });
}

pub fn section_heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(14.0).strong().color(ACCENT_DARK));
}

/// Truncate to `max` characters, appending an ellipsis when shortened.
pub fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn muted(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(MUTED)).wrap());
}

/// A link token that the user clicked inside rendered Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineClick {
    /// Exact source text of the link token (used to match the resolved link).
    pub raw: String,
    /// Target hint (URL or wiki target) for external-link / fallback handling.
    pub target: String,
    pub is_embed: bool,
    pub is_external: bool,
}

fn link_color(raw: &str, target: &str, is_external: bool, outbound: &[ResolvedLink]) -> Color32 {
    if is_external {
        if is_allowed_external_url(target) {
            ACCENT
        } else {
            ERR_COLOR
        }
    } else if let Some(link) = outbound.iter().find(|l| l.raw == raw) {
        if link.resolved { ACCENT } else { ERR_COLOR }
    } else {
        // Not present in the derived graph (e.g. edited but not saved yet).
        WARN_COLOR
    }
}

/// Render inline Markdown as styled egui widgets. Returns the clicked link (if
/// any) so the caller can validate and dispatch it.
pub fn inline_ui(
    ui: &mut egui::Ui,
    text: &str,
    size: f32,
    outbound: &[ResolvedLink],
) -> Option<InlineClick> {
    let tokens = tokenize_inline(text);
    let mut clicked: Option<InlineClick> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        ui.spacing_mut().item_spacing.y = 2.0;
        for token in tokens {
            match token.kind {
                InlineKind::Text => {
                    ui.add(egui::Label::new(RichText::new(token.text).size(size)).wrap());
                }
                InlineKind::SoftBreak => {
                    ui.add(egui::Label::new(RichText::new(" ").size(size)));
                }
                InlineKind::Bold => {
                    ui.add(egui::Label::new(RichText::new(token.text).strong().size(size)).wrap());
                }
                InlineKind::Italic => {
                    ui.add(egui::Label::new(RichText::new(token.text).italics().size(size)).wrap());
                }
                InlineKind::Strike => {
                    ui.add(
                        egui::Label::new(RichText::new(token.text).strikethrough().size(size))
                            .wrap(),
                    );
                }
                InlineKind::Code => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(token.text)
                                .monospace()
                                .size((size - 1.0).max(10.0))
                                .background_color(SOFT_MUTED_BG)
                                .color(Color32::from_rgb(150, 50, 90)),
                        )
                        .wrap(),
                    );
                }
                InlineKind::Html => {
                    // Raw inline HTML is displayed literally as text; it is never interpreted.
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(token.raw.clone())
                                .monospace()
                                .size((size - 1.0).max(10.0))
                                .color(WARN_COLOR)
                                .background_color(SOFT_WARN_BG),
                        )
                        .wrap(),
                    );
                    let _ = resp.on_hover_text("原始 HTML：仅按文本显示，不执行");
                }
                InlineKind::Link { target } => {
                    let external = is_external_target(&target);
                    let color = link_color(&token.raw, &target, external, outbound);
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(token.text.clone())
                                .size(size)
                                .color(color)
                                .underline(),
                        )
                        .sense(egui::Sense::click())
                        .wrap(),
                    );
                    let was_clicked = resp.clicked();
                    let resp = resp.on_hover_text(if external {
                        format!("外部链接：{target}（点击后在系统浏览器打开，仅允许 http/https）")
                    } else {
                        format!("内部链接：{target}")
                    });
                    let _ = resp;
                    if was_clicked {
                        clicked = Some(InlineClick {
                            raw: token.raw.clone(),
                            target,
                            is_embed: false,
                            is_external: external,
                        });
                    }
                }
                InlineKind::WikiLink { target, .. } => {
                    let color = link_color(&token.raw, &target, false, outbound);
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(token.text.clone())
                                .size(size)
                                .color(color)
                                .underline(),
                        )
                        .sense(egui::Sense::click())
                        .wrap(),
                    );
                    let was_clicked = resp.clicked();
                    let status = outbound
                        .iter()
                        .find(|l| l.raw == token.raw)
                        .map(|l| l.status_label())
                        .unwrap_or("未解析");
                    let resp = resp.on_hover_text(format!("wiki 链接：{target}（{status}）"));
                    let _ = resp;
                    // For wiki links the raw token is what we look up in the graph.
                    if was_clicked {
                        clicked = Some(InlineClick {
                            raw: token.raw.clone(),
                            target: token.raw.clone(),
                            is_embed: false,
                            is_external: false,
                        });
                    }
                }
                InlineKind::Image { target } => {
                    // Never auto-load images (local or remote). Render a placeholder only.
                    let label = if token.text.trim().is_empty() {
                        format!("[图片未自动加载：{target}]")
                    } else {
                        format!("[图片未自动加载：{} · {target}]", token.text)
                    };
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(label)
                                .size((size - 1.0).max(10.0))
                                .color(MUTED),
                        )
                        .wrap(),
                    );
                    let _ =
                        resp.on_hover_text("图片不会自动加载（远程与本地附件均只显示占位文本）");
                }
                InlineKind::Embed { target } => {
                    let color = link_color(&token.raw, &target, false, outbound);
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(format!("[嵌入：{}]", token.text))
                                .size(size)
                                .color(color)
                                .underline(),
                        )
                        .sense(egui::Sense::click())
                        .wrap(),
                    );
                    let was_clicked = resp.clicked();
                    let resp =
                        resp.on_hover_text(format!("嵌入：{target}（只读；点击打开来源笔记）"));
                    let _ = resp;
                    if was_clicked {
                        clicked = Some(InlineClick {
                            raw: token.raw.clone(),
                            target,
                            is_embed: true,
                            is_external: false,
                        });
                    }
                }
            }
        }
    });
    clicked
}

/// Action returned from a rendered embed card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbedCardAction {
    OpenSource {
        path: String,
        block_id: Option<String>,
    },
}

fn embed_border(status: EmbedStatus) -> Color32 {
    if status == EmbedStatus::Ok {
        ACCENT
    } else {
        ERR_COLOR
    }
}

/// Render an embed node (and recursively its nested embeds) as read-only cards.
pub fn render_embed_card(
    ui: &mut egui::Ui,
    node: &EmbedNode,
    depth: usize,
) -> Option<EmbedCardAction> {
    let mut action: Option<EmbedCardAction> = None;
    let border = embed_border(node.status);
    ui.push_id(
        ("embed", depth, &node.raw, node.target_path.as_deref()),
        |ui| {
            egui::Frame::NONE
                .fill(if node.status.is_error() {
                    SOFT_ERR_BG
                } else {
                    CARD_BG
                })
                .stroke(egui::Stroke::new(1.0, border.gamma_multiply(0.5)))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, "嵌入（只读）", ACCENT);
                        ui.label(RichText::new(node.target_label()).size(13.0).strong());
                        if node.status != EmbedStatus::Ok {
                            badge(ui, node.status.label(), ERR_COLOR);
                        }
                        if let Some(path) = &node.target_path
                            && ui.small_button("打开来源").clicked()
                        {
                            action = Some(EmbedCardAction::OpenSource {
                                path: path.clone(),
                                block_id: node.block_id.clone(),
                            });
                        }
                    });
                    if node.status == EmbedStatus::Ok {
                        render_readonly_text(ui, &node.text, 14.0);
                    } else if !node.text.is_empty() {
                        muted(ui, &node.text);
                    }
                    for child in &node.children {
                        ui.add_space(4.0);
                        if let Some(child_action) = render_embed_card(ui, child, depth + 1) {
                            action = Some(child_action);
                        }
                    }
                });
        },
    );
    action
}

/// Simple read-only rendering of Markdown text (used for embedded content):
/// headings are shown without leading `#` and bold; code fences are rendered
/// in monospace; everything else is literal text. Raw HTML is shown as text.
pub fn render_readonly_text(ui: &mut egui::Ui, text: &str, size: f32) {
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            ui.add(
                egui::Label::new(
                    RichText::new(line)
                        .monospace()
                        .size((size - 1.0).max(10.0))
                        .background_color(SOFT_MUTED_BG),
                )
                .wrap(),
            );
            continue;
        }
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) {
            let rest = &trimmed[hashes..];
            if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
                let heading = rest.trim().trim_end_matches('#').trim();
                let heading_size = match hashes {
                    1 => size + 6.0,
                    2 => size + 3.0,
                    _ => size + 1.0,
                };
                ui.add(egui::Label::new(RichText::new(heading).strong().size(heading_size)).wrap());
                continue;
            }
        }
        if line.trim().is_empty() {
            ui.add_space(4.0);
            continue;
        }
        ui.add(egui::Label::new(RichText::new(line).size(size)).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_for_links_distinguish_external_allowed_blocked_and_resolved() {
        // No graph entries: an allowed external URL is accent colored, a blocked
        // scheme is error colored, an unknown internal link is warning colored.
        assert_eq!(
            link_color(
                "[x](https://example.test)",
                "https://example.test",
                true,
                &[]
            ),
            ACCENT
        );
        assert_eq!(
            link_color("[x](javascript:alert(1))", "javascript:alert(1)", true, &[]),
            ERR_COLOR
        );
        assert_eq!(link_color("[[Unknown]]", "Unknown", false, &[]), WARN_COLOR);
    }
}
