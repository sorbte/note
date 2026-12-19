//! Typora-style live Markdown editor for the 编辑 mode.
//!
//! A single borderless `TextEdit` owns the real Markdown source. Its custom
//! layouter parses the text on every change and lays it out as styled
//! headings, paragraphs, lists, task items, quotes and inline emphasis. Markup
//! markers stay in the underlying text (so serialization stays lossless and
//! cursor editing remains native) but are painted invisibly; list bullets,
//! task checkboxes, quote bars and heading rules are overlaid at the measured
//! positions of the rendered text.

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2, text::CCursor, text::LayoutJob,
    text::TextFormat,
};

use crate::app::NoteApp;
use crate::markdown_blocks::{InlineKind, tokenize_inline};
use crate::ui_icons::Icon;
use crate::ui_theme::{HAIRLINE, family_bold, family_regular};

const BODY_PX: f32 = 14.0;
const BODY_COLOR: Color32 = Color32::from_rgb(212, 212, 212);
const HEADING_COLOR: Color32 = Color32::from_rgb(237, 237, 237);
const STRONG_COLOR: Color32 = Color32::from_rgb(246, 246, 246);
const MUTED_EDIT: Color32 = Color32::from_rgb(158, 158, 158);
const INLINE_CODE_BG: Color32 = Color32::from_rgba_premultiplied(22, 22, 22, 22);
const CHECK_FILL: Color32 = Color32::from_rgb(238, 238, 238);
const QUOTE_BAR: Color32 = Color32::from_rgb(74, 74, 74);

#[derive(Debug, Clone)]
enum LiveDecoration {
    Bullet {
        /// Char index of the first visible character after the list marker.
        text_char: usize,
    },
    Task {
        text_char: usize,
        /// Char index of the space / `x` / `X` inside `[ ]`.
        toggle_char: usize,
        checked: bool,
    },
    QuoteLine {
        text_char: usize,
    },
    HeadingRule {
        /// Char index just after the heading text (before its newline).
        end_char: usize,
    },
    ThematicBreak {
        char_index: usize,
    },
}

impl NoteApp {
    /// Draw and edit the body as one continuous rich Markdown surface.
    pub(crate) fn render_live_markdown_editor(&mut self, ui: &mut egui::Ui, col_w: f32) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let mut source = session.buffer.source_text().to_string();
        let editor_id = egui::Id::unique("live_markdown_editor");
        let mut decorations: Vec<LiveDecoration> = Vec::new();

        let output = {
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                let (job, decs) = build_live_job(buf.as_str(), wrap_width);
                decorations = decs;
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            egui::TextEdit::multiline(&mut source)
                .id(editor_id)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .desired_width(col_w)
                .desired_rows(22)
                .hint_text("开始写下第一行…")
                .layouter(&mut layouter)
                .show(ui)
        };

        let text_response = output.response.response;
        let changed = text_response.changed();
        let has_focus = text_response.has_focus();
        let cursor_range = output.cursor_range;
        let text_clip = ui.clip_rect().intersect(output.text_clip_rect);
        let painter = ui.painter().with_clip_rect(text_clip);
        let origin = output.galley_pos;
        let galley = output.galley.clone();
        let mut toggle_task: Option<usize> = None;

        for decoration in &decorations {
            match *decoration {
                LiveDecoration::Bullet { text_char } => {
                    let r = galley
                        .pos_from_cursor(CCursor::new(text_char))
                        .translate(origin.to_vec2());
                    painter.circle_filled(Pos2::new(r.left() - 8.0, r.center().y), 2.0, MUTED_EDIT);
                }
                LiveDecoration::Task {
                    text_char,
                    toggle_char,
                    checked,
                } => {
                    let r = galley
                        .pos_from_cursor(CCursor::new(text_char))
                        .translate(origin.to_vec2());
                    let center = Pos2::new(r.left() - 16.0, r.center().y);
                    let visual = Rect::from_center_size(center, Vec2::splat(16.0));
                    let hit = Rect::from_center_size(center, Vec2::splat(24.0));
                    let resp = ui.interact(
                        hit,
                        egui::Id::unique(("live_task_toggle", toggle_char)),
                        egui::Sense::click(),
                    );
                    let hovered = resp.hovered();
                    let pressed = resp.is_pointer_button_down_on();
                    if checked {
                        painter.rect_filled(
                            visual,
                            CornerRadius::same(4),
                            if pressed {
                                Color32::from_rgb(204, 204, 204)
                            } else if hovered {
                                Color32::from_rgb(250, 250, 250)
                            } else {
                                CHECK_FILL
                            },
                        );
                        Icon::CheckBold.paint(
                            &painter,
                            Rect::from_center_size(visual.center(), Vec2::splat(12.0)),
                            Color32::from_rgb(22, 22, 22),
                            2.0,
                        );
                    } else {
                        painter.rect_stroke(
                            visual,
                            CornerRadius::same(4),
                            Stroke::new(
                                1.5,
                                if pressed {
                                    Color32::from_rgb(205, 205, 205)
                                } else if hovered {
                                    Color32::from_rgb(167, 167, 167)
                                } else {
                                    Color32::from_rgb(111, 111, 111)
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let clicked = resp.clicked();
                    let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if clicked {
                        toggle_task = Some(toggle_char);
                    }
                }
                LiveDecoration::QuoteLine { text_char } => {
                    let r = galley
                        .pos_from_cursor(CCursor::new(text_char))
                        .translate(origin.to_vec2());
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(r.left() - 12.0, r.top() + 1.0),
                            Pos2::new(r.left() - 9.0, r.bottom() - 1.0),
                        ),
                        CornerRadius::same(1),
                        QUOTE_BAR,
                    );
                }
                LiveDecoration::HeadingRule { end_char } => {
                    let r = galley
                        .pos_from_cursor(CCursor::new(end_char))
                        .translate(origin.to_vec2());
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(origin.x, r.bottom() + 2.0),
                            Pos2::new(origin.x + col_w, r.bottom() + 3.0),
                        ),
                        0.0,
                        HAIRLINE,
                    );
                }
                LiveDecoration::ThematicBreak { char_index } => {
                    let r = galley
                        .pos_from_cursor(CCursor::new(char_index))
                        .translate(origin.to_vec2());
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(origin.x, r.center().y - 0.5),
                            Pos2::new(origin.x + col_w, r.center().y + 0.5),
                        ),
                        0.0,
                        HAIRLINE,
                    );
                }
            }
        }

        // Keyboard rich-text shortcuts: wrap / unwrap the selected span.
        let (want_bold, want_italic) = if has_focus {
            ui.input(|input| {
                (
                    input.modifiers.command && input.key_pressed(egui::Key::B),
                    input.modifiers.command && input.key_pressed(egui::Key::I),
                )
            })
        } else {
            (false, false)
        };
        let mut new_cursor: Option<egui::text::CCursorRange> = None;
        let mut shortcut_changed = false;
        if (want_bold || want_italic)
            && let Some(range) = cursor_range
            && let Some((new_source, selection)) =
                toggle_inline_wrap(&source, range, if want_bold { "**" } else { "*" })
        {
            source = new_source;
            shortcut_changed = true;
            new_cursor = Some(selection);
        }

        // Toggle task marks only after the TextEdit has finished borrowing.
        let mut task_changed = false;
        if let Some(index) = toggle_task {
            let mut chars: Vec<char> = source.chars().collect();
            if index < chars.len() {
                chars[index] = match chars[index] {
                    ' ' => 'x',
                    'x' | 'X' => ' ',
                    other => other,
                };
                source = chars.into_iter().collect();
                task_changed = true;
            }
        }

        if changed || shortcut_changed || task_changed {
            if let Some(live) = self.session.as_mut() {
                live.buffer.set_live_markdown(source);
            }
            ui.ctx().request_repaint();
        }
        if let Some(range) = new_cursor {
            let mut state = output.state.clone();
            state.cursor.set_char_range(Some(range));
            state.store(ui.ctx(), editor_id);
            ui.ctx().request_repaint();
        }
    }
}

/// Wrap the selected character range in a pair of Markdown markers, or remove
/// the surrounding pair when the selection is already wrapped. Returns the new
/// source and the new selection (covering the same visible text).
fn toggle_inline_wrap(
    source: &str,
    range: egui::text::CCursorRange,
    marker: &str,
) -> Option<(String, egui::text::CCursorRange)> {
    let [start, end] = range.sorted_cursors();
    let start_char = start.index.0;
    let end_char = end.index.0;
    if start_char >= end_char {
        return None;
    }
    let start_byte = byte_of_char(source, start_char)?;
    let end_byte = byte_of_char(source, end_char)?;
    if !source.is_char_boundary(start_byte) || !source.is_char_boundary(end_byte) {
        return None;
    }
    let before = &source[..start_byte];
    let after = &source[end_byte..];
    let marker_chars = marker.chars().count();
    if before.ends_with(marker) && after.starts_with(marker) {
        let new_start_byte = start_byte - marker.len();
        let new_end_byte = end_byte + marker.len();
        let new_source = format!(
            "{}{}{}",
            &source[..new_start_byte],
            &source[start_byte..end_byte],
            &source[new_end_byte..]
        );
        return Some((
            new_source,
            egui::text::CCursorRange::two(
                CCursor::new(start_char - marker_chars),
                CCursor::new(end_char - marker_chars),
            ),
        ));
    }
    let new_source = format!(
        "{before}{marker}{}{marker}{after}",
        &source[start_byte..end_byte]
    );
    Some((
        new_source,
        egui::text::CCursorRange::two(
            CCursor::new(start_char + marker_chars),
            CCursor::new(end_char + marker_chars),
        ),
    ))
}

fn byte_of_char(source: &str, char_index: usize) -> Option<usize> {
    if char_index == 0 {
        return Some(0);
    }
    source
        .char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .or_else(|| (source.chars().count() == char_index).then_some(source.len()))
}

fn byte_of_char_or_len(source: &str, char_index: usize) -> usize {
    source
        .char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(source.len())
}

fn body_format() -> TextFormat {
    let mut fmt = TextFormat::simple(FontId::new(BODY_PX, family_regular()), BODY_COLOR);
    fmt.line_height = Some(24.5);
    fmt.extra_letter_spacing = 0.08;
    fmt
}

fn task_format(checked: bool) -> TextFormat {
    let mut fmt = body_format();
    fmt.line_height = Some(27.0);
    fmt.color = if checked {
        Color32::from_rgb(184, 184, 184)
    } else {
        BODY_COLOR
    };
    fmt
}

fn quote_format() -> TextFormat {
    let mut fmt = body_format();
    fmt.color = Color32::from_rgb(176, 176, 176);
    fmt.line_height = Some(23.8);
    fmt
}

fn heading_format(level: u8) -> TextFormat {
    let size = match level {
        1 => 26.0,
        2 => 20.0,
        3 => 17.0,
        4 => 15.5,
        5 => 14.5,
        _ => 14.0,
    };
    let mut fmt = TextFormat::simple(FontId::new(size, family_bold()), HEADING_COLOR);
    fmt.line_height = Some(match level {
        1 => 34.0,
        2 => 27.0,
        _ => size * 1.42,
    });
    fmt.extra_letter_spacing = 0.02;
    fmt
}

fn code_format() -> TextFormat {
    let mut fmt = TextFormat::simple(
        FontId::new(12.5, egui::FontFamily::Monospace),
        Color32::from_rgb(212, 212, 212),
    );
    fmt.line_height = Some(20.0);
    fmt.extra_letter_spacing = 0.0;
    fmt
}

fn hidden_format() -> TextFormat {
    let mut fmt = TextFormat::simple(FontId::new(1.0, family_regular()), Color32::TRANSPARENT);
    fmt.line_height = Some(1.0);
    fmt.extra_letter_spacing = 0.0;
    fmt
}

fn hidden_with_height(height: f32) -> TextFormat {
    let mut fmt = hidden_format();
    fmt.line_height = Some(height);
    fmt
}

fn append_hidden(job: &mut LayoutJob, text: &str, leading_space: f32) {
    if !text.is_empty() {
        job.append(text, leading_space, hidden_format());
    }
}

fn append_inline(job: &mut LayoutJob, text: &str, base: &TextFormat, allow_links: bool) {
    if text.is_empty() {
        return;
    }
    for token in tokenize_inline(text) {
        let raw_chars = token.raw.chars().count();
        let text_chars = token.text.chars().count();
        match &token.kind {
            InlineKind::Text | InlineKind::SoftBreak => {
                job.append(&token.raw, 0.0, base.clone());
            }
            InlineKind::Bold | InlineKind::Italic | InlineKind::Strike => {
                let marker_chars = raw_chars.saturating_sub(text_chars) / 2;
                let prefix = char_slice(&token.raw, 0, marker_chars);
                let inner = char_slice(&token.raw, marker_chars, marker_chars + text_chars);
                let suffix = char_slice(&token.raw, marker_chars + text_chars, raw_chars);
                append_hidden(job, prefix, 0.0);
                let mut fmt = base.clone();
                match token.kind {
                    InlineKind::Bold => {
                        fmt.font_id = FontId::new(fmt.font_id.size, family_bold());
                        fmt.color = STRONG_COLOR;
                    }
                    InlineKind::Italic => {
                        fmt.italics = true;
                        fmt.color = Color32::from_rgb(229, 229, 229);
                    }
                    InlineKind::Strike => {
                        fmt.strikethrough = Stroke::new(1.0, base.color.gamma_multiply(0.8));
                    }
                    _ => {}
                }
                job.append(inner, 0.0, fmt);
                append_hidden(job, suffix, 0.0);
            }
            InlineKind::Code => {
                let leading = token.raw.bytes().take_while(|b| *b == b'`').count();
                let trailing = token.raw.bytes().rev().take_while(|b| *b == b'`').count();
                let prefix = &token.raw[..leading];
                let suffix = &token.raw[token.raw.len().saturating_sub(trailing)..];
                let inner = &token.raw[leading..token.raw.len().saturating_sub(trailing)];
                append_hidden(job, prefix, 0.0);
                let mut fmt = base.clone();
                fmt.font_id = FontId::new(
                    (base.font_id.size * 0.88).max(10.0),
                    egui::FontFamily::Monospace,
                );
                fmt.color = Color32::from_rgb(236, 236, 236);
                fmt.background = INLINE_CODE_BG;
                fmt.background_corner_radius = CornerRadius::same(4);
                fmt.background_margin = egui::Margin::symmetric(2, 1);
                fmt.extra_letter_spacing = 0.0;
                job.append(inner, 0.0, fmt);
                append_hidden(job, suffix, 0.0);
            }
            InlineKind::Link { .. } => {
                let prefix = char_slice(&token.raw, 0, 1);
                let display = char_slice(&token.raw, 1, 1 + text_chars);
                let suffix = char_slice(&token.raw, 1 + text_chars, raw_chars);
                append_hidden(job, prefix, 0.0);
                let mut fmt = base.clone();
                if allow_links {
                    fmt.color = Color32::from_rgb(230, 230, 230);
                    fmt.underline =
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 105));
                }
                job.append(display, 0.0, fmt);
                append_hidden(job, suffix, 0.0);
            }
            InlineKind::WikiLink { .. } => {
                let prefix = char_slice(&token.raw, 0, raw_chars.saturating_sub(text_chars + 2));
                let display = char_slice(
                    &token.raw,
                    raw_chars.saturating_sub(text_chars + 2),
                    raw_chars.saturating_sub(2),
                );
                let suffix = char_slice(&token.raw, raw_chars.saturating_sub(2), raw_chars);
                append_hidden(job, prefix, 0.0);
                let mut fmt = base.clone();
                if allow_links {
                    fmt.color = Color32::from_rgb(230, 230, 230);
                    fmt.underline =
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 105));
                }
                job.append(display, 0.0, fmt);
                append_hidden(job, suffix, 0.0);
            }
            InlineKind::Embed { .. } => {
                let prefix = char_slice(&token.raw, 0, 3);
                let display = char_slice(&token.raw, 3, raw_chars.saturating_sub(2));
                let suffix = char_slice(&token.raw, raw_chars.saturating_sub(2), raw_chars);
                append_hidden(job, prefix, 0.0);
                let mut fmt = base.clone();
                fmt.color = Color32::from_rgb(190, 190, 190);
                fmt.background = Color32::from_rgba_premultiplied(14, 14, 14, 14);
                fmt.background_corner_radius = CornerRadius::same(4);
                fmt.background_margin = egui::Margin::symmetric(3, 1);
                job.append(display, 0.0, fmt);
                append_hidden(job, suffix, 0.0);
            }
            InlineKind::Image { .. } => {
                if text_chars == 0 {
                    job.append(&token.raw, 0.0, base.clone());
                } else {
                    let prefix = char_slice(&token.raw, 0, 2);
                    let display = char_slice(&token.raw, 2, 2 + text_chars);
                    let suffix = char_slice(&token.raw, 2 + text_chars, raw_chars);
                    append_hidden(job, prefix, 0.0);
                    let mut fmt = base.clone();
                    fmt.color = MUTED_EDIT;
                    job.append(display, 0.0, fmt);
                    append_hidden(job, suffix, 0.0);
                }
            }
            InlineKind::Html => {
                let mut fmt = base.clone();
                fmt.font_id = FontId::new(
                    (base.font_id.size - 0.5).max(10.0),
                    egui::FontFamily::Monospace,
                );
                fmt.color = Color32::from_rgb(168, 168, 168);
                job.append(&token.raw, 0.0, fmt);
            }
        }
    }
}

fn char_slice(text: &str, start_char: usize, end_char: usize) -> &str {
    let start = byte_of_char_or_len(text, start_char);
    let end = byte_of_char_or_len(text, end_char);
    if start > end || end > text.len() {
        return "";
    }
    &text[start..end]
}

fn chars_in(text: &str) -> usize {
    text.chars().count()
}

fn line_end_chars(line: &str) -> usize {
    chars_in(line)
}

fn fence_opening(line: &str) -> Option<(u8, usize)> {
    let trimmed = line.trim_start();
    let first = *trimmed.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let run = trimmed.bytes().take_while(|b| *b == first).count();
    if run < 3 {
        return None;
    }
    // Backtick info strings cannot contain backticks in Markdown; treat such a
    // line as a normal paragraph instead of swallowing later text.
    if first == b'`' && trimmed[run..].contains('`') {
        return None;
    }
    Some((first, run))
}

fn thematic_break(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && compact.chars().all(|c| matches!(c, '-' | '*' | '_'))
        && compact
            .chars()
            .next()
            .is_some_and(|first| compact.chars().all(|c| c == first))
}

fn heading(line: &str) -> Option<(u8, usize, usize)> {
    let trimmed = line.trim_start();
    let indent_bytes = line.len() - trimmed.len();
    let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let after = &trimmed[hashes..];
    if after.is_empty() {
        return Some((hashes as u8, indent_bytes + hashes, indent_bytes + hashes));
    }
    let first = after.as_bytes()[0];
    if first != b' ' && first != b'\t' {
        return None;
    }
    let mut rest = hashes + 1;
    if after.len() > 1
        && (after.as_bytes()[1] == b' ' || after.as_bytes()[1] == b'\t')
        && after.len() > 2
    {
        // Markdown only consumes one space after the hashes, but accepting
        // additional alignment spaces keeps pasted headings tidy.
        rest += 1;
    }
    Some((hashes as u8, indent_bytes + rest, indent_bytes + rest))
}

fn leading_spaces(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn push_eol(job: &mut LayoutJob, eol: &str, format: &TextFormat) {
    if !eol.is_empty() {
        job.append(eol, 0.0, format.clone());
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Paragraph,
    Heading,
    BlockStart,
}

fn line_body(chunk: &str) -> &str {
    if let Some(stripped) = chunk.strip_suffix("\r\n") {
        stripped
    } else if let Some(stripped) = chunk.strip_suffix('\n') {
        stripped
    } else {
        chunk
    }
}

fn line_kind(line: &str) -> LineKind {
    let trimmed = line.trim_start();
    if heading(line).is_some() {
        LineKind::Heading
    } else if thematic_break(trimmed)
        || trimmed.starts_with('>')
        || fence_opening(line).is_some()
        || unordered_marker(trimmed, leading_spaces(line)).is_some()
        || ordered_marker(trimmed, leading_spaces(line)).is_some()
    {
        LineKind::BlockStart
    } else {
        LineKind::Paragraph
    }
}

/// Blank lines are the only vertical rhythm available inside one TextEdit.
/// Give them context-sensitive heights so the live editor mirrors the
/// reading view's paragraph/heading/list spacing instead of looking cramped.
fn blank_line_height(chunks: &[&str], index: usize) -> f32 {
    let previous = (0..index).rev().find_map(|i| {
        let line = line_body(chunks[i]);
        (!line.trim().is_empty()).then(|| line_kind(line))
    });
    let next = (index + 1..chunks.len()).find_map(|i| {
        let line = line_body(chunks[i]);
        (!line.trim().is_empty()).then(|| line_kind(line))
    });
    match (previous, next) {
        (Some(_), Some(LineKind::Heading)) => 28.0,
        (Some(LineKind::Heading), Some(_)) => 17.0,
        (Some(LineKind::Paragraph), Some(LineKind::BlockStart)) => 10.0,
        (Some(_), Some(LineKind::BlockStart)) => 19.0,
        (Some(_), Some(LineKind::Paragraph)) => 15.0,
        _ => 12.0,
    }
}

/// Build a complete LayoutJob for the live editor. All characters of `source`
/// are appended exactly once; only their visual formatting changes.
fn build_live_job(source: &str, wrap_width: f32) -> (LayoutJob, Vec<LiveDecoration>) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width.max(40.0);
    job.wrap.break_anywhere = true;
    let mut decs = Vec::new();
    let mut char_cursor = 0usize;
    let mut fence: Option<(u8, usize)> = None;

    let chunks: Vec<&str> = source.split_inclusive('\n').collect();
    for (chunk_index, chunk) in chunks.iter().enumerate() {
        let chunk = *chunk;
        let (line, eol) = if let Some(stripped) = chunk.strip_suffix("\r\n") {
            (stripped, "\r\n")
        } else if let Some(stripped) = chunk.strip_suffix('\n') {
            (stripped, "\n")
        } else {
            (chunk, "")
        };
        let line_start = char_cursor;
        let line_chars = line_end_chars(line);
        char_cursor += line_chars + chars_in(eol);

        if let Some((fc, flen)) = fence {
            let opened_len = match fc {
                b'`' => line.trim_start().bytes().take_while(|b| *b == b'`').count(),
                _ => line.trim_start().bytes().take_while(|b| *b == b'~').count(),
            };
            if opened_len >= flen && line.trim_start()[opened_len..].trim().is_empty() {
                append_hidden(&mut job, line, 0.0);
                let mut hf = hidden_format();
                hf.line_height = Some(2.0);
                push_eol(&mut job, eol, &hf);
                fence = None;
            } else {
                let fmt = code_format();
                job.append(line, 0.0, fmt.clone());
                push_eol(&mut job, eol, &fmt);
            }
            continue;
        }

        if let Some((fc, flen)) = fence_opening(line) {
            fence = Some((fc, flen));
            append_hidden(&mut job, line, 0.0);
            let mut hf = hidden_format();
            hf.line_height = Some(2.0);
            push_eol(&mut job, eol, &hf);
            continue;
        }

        if line.trim().is_empty() {
            let blank_height = blank_line_height(&chunks, chunk_index);
            let mut hf = hidden_with_height(blank_height);
            hf.line_height = Some(blank_height);
            job.append(line, 0.0, hf.clone());
            push_eol(&mut job, eol, &hf);
            continue;
        }

        if let Some((level, prefix_bytes, content_bytes)) = heading(line) {
            append_hidden(&mut job, &line[..prefix_bytes], 0.0);
            let base = heading_format(level);
            let rest = &line[content_bytes..];
            append_inline(&mut job, rest, &base, false);
            push_eol(&mut job, eol, &base);
            if level == 2 {
                decs.push(LiveDecoration::HeadingRule {
                    end_char: line_start + line_chars,
                });
            }
            continue;
        }

        let trimmed = line.trim_start();
        let indent_bytes = leading_spaces(line);
        let indent_chars = chars_in(&line[..indent_bytes]);

        if thematic_break(trimmed) {
            let mut hf = hidden_with_height(22.0);
            hf.line_height = Some(22.0);
            job.append(line, 0.0, hf.clone());
            push_eol(&mut job, eol, &hf);
            decs.push(LiveDecoration::ThematicBreak {
                char_index: line_start,
            });
            continue;
        }

        if trimmed.starts_with('>') {
            let mut rest_bytes = indent_bytes + 1;
            if line[rest_bytes..].starts_with(' ') || line[rest_bytes..].starts_with('\t') {
                rest_bytes += 1;
            }
            // Preserve leading indentation width; hide the `> ` marker but
            // reserve 14px for the quote bar.
            job.append(&line[..indent_bytes], 0.0, body_format());
            append_hidden(&mut job, &line[indent_bytes..rest_bytes], 14.0);
            let base = quote_format();
            append_inline(&mut job, &line[rest_bytes..], &base, true);
            push_eol(&mut job, eol, &base);
            decs.push(LiveDecoration::QuoteLine {
                text_char: line_start + indent_chars + chars_in(&line[indent_bytes..rest_bytes]),
            });
            continue;
        }

        if let Some(rest_bytes) = unordered_marker(trimmed, indent_bytes) {
            let after = &line[rest_bytes..];
            if let Some((content_in_after, checked)) = task_marker(after) {
                let content_bytes = rest_bytes + content_in_after;
                job.append(&line[..indent_bytes], 0.0, body_format());
                append_hidden(&mut job, &line[indent_bytes..content_bytes], 28.0);
                let base = task_format(checked);
                append_inline(&mut job, &line[content_bytes..], &base, true);
                push_eol(&mut job, eol, &base);
                decs.push(LiveDecoration::Task {
                    text_char: line_start
                        + indent_chars
                        + chars_in(&line[indent_bytes..content_bytes]),
                    // `after` starts with `[`: the state char is one char in.
                    toggle_char: line_start + chars_in(&line[..rest_bytes]) + 1,
                    checked,
                });
            } else {
                job.append(&line[..indent_bytes], 0.0, body_format());
                append_hidden(&mut job, &line[indent_bytes..rest_bytes], 14.0);
                let base = body_format();
                append_inline(&mut job, &line[rest_bytes..], &base, true);
                push_eol(&mut job, eol, &base);
                decs.push(LiveDecoration::Bullet {
                    text_char: line_start
                        + indent_chars
                        + chars_in(&line[indent_bytes..rest_bytes]),
                });
            }
            continue;
        }

        if let Some(marker_bytes) = ordered_marker(trimmed, indent_bytes) {
            job.append(&line[..indent_bytes], 0.0, body_format());
            let mut marker_fmt = body_format();
            marker_fmt.color = MUTED_EDIT;
            marker_fmt.line_height = Some(24.0);
            job.append(&line[indent_bytes..marker_bytes], 0.0, marker_fmt);
            let base = body_format();
            let rest = &line[marker_bytes..];
            append_inline(&mut job, rest, &base, true);
            push_eol(&mut job, eol, &base);
            continue;
        }

        // Paragraph (including unknown/table syntax: raw Markdown markers stay
        // visible there until they are supported by the block editor).
        let base = body_format();
        append_inline(&mut job, line, &base, true);
        push_eol(&mut job, eol, &base);
    }
    let _ = char_cursor;
    (job, decs)
}

/// Byte offset of the first content character after an unordered marker.
fn unordered_marker(trimmed: &str, indent_bytes: usize) -> Option<usize> {
    let mut chars = trimmed.chars();
    let marker = chars.next()?;
    if !matches!(marker, '-' | '*' | '+') {
        return None;
    }
    let next = chars.next()?;
    if next != ' ' && next != '\t' {
        return None;
    }
    Some(indent_bytes + marker.len_utf8() + next.len_utf8())
}

/// Parse `[ ] ` / `[x] ` following an unordered list marker. Returns the
/// byte offset of the visible text (relative to `after`) and the checked state.
fn task_marker(after: &str) -> Option<(usize, bool)> {
    let bytes = after.as_bytes();
    if bytes.len() < 4 || bytes[0] != b'[' || bytes[2] != b']' {
        return None;
    }
    let checked = match bytes[1] {
        b' ' => false,
        b'x' | b'X' => true,
        _ => return None,
    };
    let content = match bytes.get(3) {
        Some(b' ') | Some(b'\t') => 4,
        None => 3,
        _ => return None,
    };
    Some((content, checked))
}

/// Byte offset of the first content character after `1. ` / `1) `.
fn ordered_marker(trimmed: &str, indent_bytes: usize) -> Option<usize> {
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let delimiter = *trimmed.as_bytes().get(digits)?;
    if delimiter != b'.' && delimiter != b')' {
        return None;
    }
    let space = *trimmed.as_bytes().get(digits + 1)?;
    if space != b' ' && space != b'\t' {
        return None;
    }
    Some(indent_bytes + digits + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_layout_preserves_markdown_source_and_finds_tasks() {
        let source = "# 标题\n\n一段 **粗体**、`代码` 与 [[链接]]。\n\n## 小节\n\n- 普通项\n- [x] 完成项\n- [ ] 待办\n\n> 引用\n\n1. 有序\n\n```\nfn main() {}\n```\n";
        let (job, decs) = build_live_job(source, 720.0);
        assert_eq!(job.text, source);
        assert_eq!(
            decs.iter()
                .filter(|decoration| matches!(decoration, LiveDecoration::Task { .. }))
                .count(),
            2
        );
        assert!(
            decs.iter()
                .any(|decoration| matches!(decoration, LiveDecoration::HeadingRule { .. }))
        );
    }

    #[test]
    fn wrapping_shortcut_adds_and_removes_markers() {
        let range = egui::text::CCursorRange::two(CCursor::new(2), CCursor::new(4));
        let (wrapped, selection) =
            toggle_inline_wrap("前缀粗体后缀", range, "**").expect("wrapped");
        assert_eq!(wrapped, "前缀**粗体**后缀");
        let [start, end] = selection.sorted_cursors();
        assert_eq!((start.index.0, end.index.0), (4, 6));
        let (unwrapped, selection) =
            toggle_inline_wrap(&wrapped, selection, "**").expect("unwrapped");
        assert_eq!(unwrapped, "前缀粗体后缀");
        let [start, end] = selection.sorted_cursors();
        assert_eq!((start.index.0, end.index.0), (2, 4));
    }

    #[test]
    fn task_toggle_positions_cover_indented_items() {
        let source = "- [x] 完成\n  - [ ] 嵌套\n";
        let (_, decs) = build_live_job(source, 720.0);
        let positions: Vec<(usize, bool)> = decs
            .iter()
            .filter_map(|decoration| match decoration {
                LiveDecoration::Task {
                    toggle_char,
                    checked,
                    ..
                } => Some((*toggle_char, *checked)),
                _ => None,
            })
            .collect();
        assert_eq!(positions.len(), 2);
        let chars: Vec<char> = source.chars().collect();
        assert_eq!(chars[positions[0].0], 'x');
        assert!(positions[0].1);
        assert_eq!(chars[positions[1].0], ' ');
        assert!(!positions[1].1);
        let mut toggled = chars.clone();
        toggled[positions[1].0] = 'x';
        let toggled: String = toggled.into_iter().collect();
        assert_eq!(toggled, "- [x] 完成\n  - [x] 嵌套\n");
    }
}
