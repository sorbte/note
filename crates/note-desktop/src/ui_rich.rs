//! Rich inline Markdown rendering for the redesigned document typography.
//!
//! Unlike the original token-per-widget renderer, this lays the whole inline
//! paragraph out as one `LayoutJob`, so wrapping, line height, bold spans,
//! inline-code chips and links stay on a single flowing baseline.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke};
use note_core::links::ResolvedLink;

use crate::markdown_blocks::{InlineKind, tokenize_inline};
use crate::security::{is_allowed_external_url, is_external_target};
use crate::ui_theme::{MUTED, TEXT, family_bold, family_regular};
use crate::ui_widgets::InlineClick;

#[derive(Debug, Clone, Copy)]
pub struct RichStyle {
    pub size: f32,
    pub color: Color32,
    pub bold: bool,
    pub line_height: f32,
}

impl RichStyle {
    pub fn body(size: f32) -> Self {
        Self {
            size,
            color: Color32::from_rgb(212, 212, 212),
            bold: false,
            line_height: 1.75,
        }
    }

    pub fn heading(size: f32) -> Self {
        Self {
            size,
            color: Color32::from_rgb(237, 237, 237),
            bold: true,
            line_height: 1.32,
        }
    }

    pub fn task(done: bool) -> Self {
        Self {
            size: 14.0,
            color: if done {
                Color32::from_rgb(184, 184, 184)
            } else {
                Color32::from_rgb(212, 212, 212)
            },
            bold: false,
            line_height: 24.0 / 14.0,
        }
    }

    pub fn quote(size: f32) -> Self {
        Self {
            size,
            color: Color32::from_rgb(176, 176, 176),
            bold: false,
            line_height: 1.7,
        }
    }
}

fn weighted_family(bold: bool) -> FontFamily {
    if bold {
        family_bold()
    } else {
        family_regular()
    }
}

/// Render one paragraph-like inline span. Returns the clicked link, if any.
pub fn rich_inline(
    ui: &mut egui::Ui,
    text: &str,
    style: RichStyle,
    outbound: &[ResolvedLink],
) -> Option<InlineClick> {
    if text.is_empty() {
        return None;
    }
    let wrap_width = ui.available_width().max(40.0);
    let base_font = FontId::new(style.size, weighted_family(style.bold));
    let base_line_height = Some(style.size * style.line_height);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    job.wrap.max_rows = usize::MAX;
    job.wrap.break_anywhere = false;

    let mut links: Vec<(usize, usize, InlineClick, String)> = Vec::new();
    let mut char_cursor = 0usize;
    let tokens = tokenize_inline(text);
    for token in tokens {
        let kind = &token.kind;
        let mut format = TextFormat {
            font_id: base_font.clone(),
            color: style.color,
            line_height: base_line_height,
            extra_letter_spacing: 0.08,
            ..Default::default()
        };
        let appended: String;
        let mut click: Option<InlineClick> = None;
        let mut tooltip = String::new();
        match kind {
            InlineKind::Text => appended = token.raw.clone(),
            InlineKind::SoftBreak => appended = "\n".to_string(),
            InlineKind::Bold => {
                appended = token.text.clone();
                format.font_id = FontId::new(style.size, family_bold());
                format.color = Color32::from_rgb(246, 246, 246);
            }
            InlineKind::Italic => {
                appended = token.text.clone();
                format.italics = true;
                format.color = Color32::from_rgb(229, 229, 229);
            }
            InlineKind::Strike => {
                appended = token.text.clone();
                format.strikethrough = Stroke::new(1.0, style.color.gamma_multiply(0.8));
            }
            InlineKind::Code => {
                appended = token.text.clone();
                format.font_id = FontId::new((style.size * 0.88).max(10.0), FontFamily::Monospace);
                format.color = Color32::from_rgb(236, 236, 236);
                format.background = Color32::from_rgba_unmultiplied(255, 255, 255, 24);
                format.background_corner_radius = egui::CornerRadius::same(4);
                format.background_margin = egui::Margin::symmetric(2, 1);
                format.extra_letter_spacing = 0.0;
            }
            InlineKind::Html => {
                appended = token.raw.clone();
                // Raw HTML is visible literal text: a muted monospace tone,
                // never interpreted as markup.
                format.font_id = FontId::new((style.size - 0.5).max(10.0), FontFamily::Monospace);
                format.color = Color32::from_rgb(170, 170, 170);
                format.background = Color32::from_rgba_unmultiplied(255, 255, 255, 12);
                format.background_corner_radius = egui::CornerRadius::same(3);
                format.background_margin = egui::Margin::symmetric(2, 1);
            }
            InlineKind::Link { target } => {
                appended = token.text.clone();
                let external = is_external_target(target);
                let allowed = !external || is_allowed_external_url(target);
                let resolved = external
                    || outbound
                        .iter()
                        .any(|link| link.raw == token.raw && link.resolved);
                format.color = if allowed && resolved { TEXT } else { MUTED };
                format.underline =
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
                click = Some(InlineClick {
                    raw: token.raw.clone(),
                    target: target.clone(),
                    is_embed: false,
                    is_external: external,
                });
                tooltip = if external {
                    format!("外部链接：{target}（点击后在系统浏览器打开，仅允许 http/https）")
                } else {
                    format!("内部链接：{target}")
                };
            }
            InlineKind::WikiLink { target, .. } => {
                appended = token.text.clone();
                let resolved = outbound
                    .iter()
                    .find(|link| link.raw == token.raw)
                    .is_some_and(|link| link.resolved);
                format.color = if resolved { TEXT } else { MUTED };
                format.underline =
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
                click = Some(InlineClick {
                    raw: token.raw.clone(),
                    target: token.raw.clone(),
                    is_embed: false,
                    is_external: false,
                });
                tooltip = format!("wiki 链接：{target}");
            }
            InlineKind::Image { target } => {
                let label = if token.text.trim().is_empty() {
                    format!("[图片未自动加载：{target}]")
                } else {
                    format!("[图片未自动加载：{} · {target}]", token.text)
                };
                appended = label;
                format.color = MUTED;
                format.font_id = FontId::new((style.size - 0.5).max(10.0), FontFamily::Monospace);
            }
            InlineKind::Embed { target } => {
                appended = format!("[嵌入：{}]", token.text);
                let resolved = outbound
                    .iter()
                    .find(|link| link.raw == token.raw)
                    .is_some_and(|link| link.resolved);
                format.color = if resolved { TEXT } else { MUTED };
                format.underline =
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
                click = Some(InlineClick {
                    raw: token.raw.clone(),
                    target: target.clone(),
                    is_embed: true,
                    is_external: false,
                });
                tooltip = format!("嵌入：{target}（只读；点击打开来源笔记）");
            }
        }
        if appended.is_empty() {
            continue;
        }
        let count = appended.chars().count();
        if let Some(click) = click {
            links.push((char_cursor, char_cursor + count, click, tooltip));
        }
        job.append(&appended, 0.0, format);
        char_cursor += count;
    }
    if job.text.is_empty() {
        return None;
    }

    let (galley_pos, galley, mut response) = egui::Label::new(job)
        .sense(egui::Sense::click())
        .layout_in_ui(ui);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), galley.text())
    });
    if ui.is_rect_visible(response.rect) {
        let fallback = ui.visuals().override_text_color.unwrap_or(style.color);
        ui.painter().add(egui::epaint::TextShape::new(
            galley_pos,
            galley.clone(),
            fallback,
        ));
    }

    let pointer = response
        .hover_pos()
        .or_else(|| response.interact_pointer_pos());
    let hit = pointer.and_then(|pos| {
        if !response.rect.contains(pos) {
            return None;
        }
        let cursor = galley.cursor_from_pos(pos - galley_pos);
        let index = cursor.index.0;
        links
            .iter()
            .find(|(start, end, _, _)| index >= *start && index < *end)
            .cloned()
    });
    if let Some((_, _, click, tooltip)) = hit.clone() {
        if response.hovered() {
            response = response.on_hover_text(tooltip);
            response.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            return Some(click);
        }
    }
    None
}

/// A plain, single-format inline label with the design's paragraph metrics.
pub fn plain_inline(ui: &mut egui::Ui, text: &str, style: RichStyle) -> Option<InlineClick> {
    rich_inline(ui, text, style, &[])
}
