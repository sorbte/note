//! Monochrome dark theme and shared egui primitives for the desktop redesign.
//!
//! Values mirror `design/note-editor/tokens.css`: no chromatic accents, no
//! visible structural borders; hierarchy is built from tone, spacing and depth.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke,
    TextStyle,
};

use crate::ui_icons::Icon;

pub const CANVAS: Color32 = Color32::from_rgb(11, 11, 11);
pub const RAIL: Color32 = Color32::from_rgb(18, 18, 18);
pub const TAB_STRIP: Color32 = Color32::from_rgb(19, 19, 19);
pub const PAPER_TOP: Color32 = Color32::from_rgb(28, 28, 28);
pub const PAPER_MID: Color32 = Color32::from_rgb(27, 27, 27);
pub const PAPER_BOTTOM: Color32 = Color32::from_rgb(24, 24, 24);
pub const PAPER_FLAT: Color32 = Color32::from_rgb(27, 27, 27);
pub const CARD: Color32 = Color32::from_rgb(46, 46, 46);
pub const CARD_SOFT: Color32 = Color32::from_rgb(37, 37, 37);
pub const MODAL: Color32 = Color32::from_rgb(36, 36, 36);
pub const MODAL_CARD: Color32 = Color32::from_rgb(48, 48, 48);
pub const HOVER: Color32 = Color32::from_rgb(29, 29, 29);
pub const ACTIVE: Color32 = Color32::from_rgb(38, 38, 38);
pub const SELECTED: Color32 = Color32::from_rgb(56, 56, 56);
pub const TEXT: Color32 = Color32::from_rgb(243, 243, 243);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(202, 202, 202);
pub const MUTED: Color32 = Color32::from_rgb(158, 158, 158);
pub const FAINT: Color32 = Color32::from_rgb(140, 140, 140);
pub const ACCENT: Color32 = Color32::from_rgb(232, 232, 232);
pub const ACCENT_STRONG: Color32 = Color32::from_rgb(255, 255, 255);
pub const ACCENT_INK: Color32 = Color32::from_rgb(18, 18, 18);
pub const HAIRLINE: Color32 = Color32::from_rgba_premultiplied(17, 17, 17, 17);
pub const DIVIDER: Color32 = Color32::from_rgba_premultiplied(11, 11, 11, 11);
pub const HINT_BG: Color32 = Color32::from_rgb(42, 42, 42);
pub const CODE_BG: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);
pub const SOFT_ACCENT_BG: Color32 = Color32::from_rgba_premultiplied(16, 16, 16, 16);
pub const SOFT_ERR_BG: Color32 = Color32::from_rgb(55, 44, 44);
pub const SOFT_WARN_BG: Color32 = Color32::from_rgb(49, 47, 42);
pub const SOFT_OK_BG: Color32 = Color32::from_rgb(38, 47, 41);

/// Font family names registered by [`setup`] when suitable system fonts exist.
pub fn family_regular() -> FontFamily {
    FontFamily::Proportional
}

pub fn family_medium() -> FontFamily {
    FontFamily::Name(Arc::from("ui-medium"))
}

pub fn family_bold() -> FontFamily {
    FontFamily::Name(Arc::from("ui-bold"))
}

fn load_font(defs: &mut FontDefinitions, name: &str, path: &str) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => {
            defs.font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            true
        }
        Err(_) => false,
    }
}

/// Install dark monochrome visuals, typography and spacing on an egui context.
pub fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = CANVAS;
    visuals.window_fill = MODAL;
    visuals.window_stroke = Stroke::NONE;
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.menu_corner_radius = CornerRadius::same(12);
    visuals.extreme_bg_color = Color32::from_rgb(29, 29, 29);
    visuals.faint_bg_color = Color32::from_rgb(46, 46, 46);
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = TEXT_SOFT;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 42);
    visuals.selection.stroke = Stroke::NONE;
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 18],
        blur: 56,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 165),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 12],
        blur: 36,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    };
    visuals.warn_fg_color = TEXT_SOFT;
    visuals.error_fg_color = Color32::from_rgb(236, 236, 236);
    // Stock egui Button/selectable widgets only show a hand when the style
    // opts into it. Custom widgets below set the same cursor explicitly.
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    let mut widgets = egui::style::Widgets::dark();
    widgets.noninteractive.bg_fill = CANVAS;
    widgets.noninteractive.weak_bg_fill = CANVAS;
    widgets.noninteractive.bg_stroke = Stroke::NONE;
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SOFT);
    widgets.noninteractive.corner_radius = CornerRadius::same(8);
    widgets.noninteractive.expansion = 0.0;
    widgets.inactive.bg_fill = Color32::from_rgb(42, 42, 42);
    widgets.inactive.weak_bg_fill = Color32::from_rgb(38, 38, 38);
    widgets.inactive.bg_stroke = Stroke::NONE;
    widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_SOFT);
    widgets.inactive.corner_radius = CornerRadius::same(8);
    widgets.inactive.expansion = 0.0;
    widgets.hovered.bg_fill = Color32::from_rgb(52, 52, 52);
    widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 48, 48);
    widgets.hovered.bg_stroke = Stroke::NONE;
    widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    widgets.hovered.corner_radius = CornerRadius::same(8);
    widgets.hovered.expansion = 0.0;
    widgets.active.bg_fill = Color32::from_rgb(64, 64, 64);
    widgets.active.weak_bg_fill = Color32::from_rgb(60, 60, 60);
    widgets.active.bg_stroke = Stroke::NONE;
    widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    widgets.active.corner_radius = CornerRadius::same(8);
    widgets.active.expansion = 0.0;
    widgets.open.bg_fill = Color32::from_rgb(46, 46, 46);
    widgets.open.weak_bg_fill = Color32::from_rgb(42, 42, 42);
    widgets.open.bg_stroke = Stroke::NONE;
    widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    widgets.open.corner_radius = CornerRadius::same(8);
    widgets.open.expansion = 0.0;
    visuals.widgets = widgets;
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = visuals;

    let mut defs = FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_owned());
    let fonts_dir = format!("{windir}\\Fonts");
    let regular_ok = load_font(&mut defs, "note-ui", &format!("{fonts_dir}\\segoeui.ttf"));
    let cjk_ok = load_font(&mut defs, "note-cjk", &format!("{fonts_dir}\\msyh.ttc"));
    let medium_ok = load_font(
        &mut defs,
        "note-ui-medium",
        &format!("{fonts_dir}\\seguisb.ttf"),
    );
    let bold_ok = load_font(
        &mut defs,
        "note-ui-bold",
        &format!("{fonts_dir}\\segoeuib.ttf"),
    );
    let cjk_bold_ok = load_font(
        &mut defs,
        "note-cjk-bold",
        &format!("{fonts_dir}\\msyhbd.ttc"),
    );
    let mono_ok = load_font(
        &mut defs,
        "note-mono",
        &format!("{fonts_dir}\\CascadiaMono.ttf"),
    );

    let proportional_fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let proportional = defs.families.entry(FontFamily::Proportional).or_default();
    let mut prepend = Vec::new();
    if regular_ok {
        prepend.push("note-ui".to_owned());
    }
    if cjk_ok {
        prepend.push("note-cjk".to_owned());
    }
    for (i, name) in prepend.into_iter().enumerate() {
        proportional.insert(i, name);
    }
    let proportional_fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or(proportional_fallback);
    if medium_ok {
        // Semibold is used for Latin UI labels, while CJK UI text deliberately
        // falls through to the regular YaHei face: the design's 450/500 weight
        // is only a slight emphasis, and faux-bold CJK would look too heavy.
        family_fallback(
            &mut defs,
            "ui-medium",
            vec!["note-ui-medium".to_owned()],
            &proportional_fallback,
        );
    } else {
        defs.families
            .entry(FontFamily::Name(Arc::from("ui-medium")))
            .or_insert_with(|| proportional_fallback.clone());
    }
    if bold_ok || cjk_bold_ok {
        let mut fam = Vec::new();
        if bold_ok {
            fam.push("note-ui-bold".to_owned());
        }
        if cjk_bold_ok {
            fam.push("note-cjk-bold".to_owned());
        }
        family_fallback(&mut defs, "ui-bold", fam, &proportional_fallback);
    } else {
        defs.families
            .entry(FontFamily::Name(Arc::from("ui-bold")))
            .or_insert_with(|| proportional_fallback.clone());
    }
    if mono_ok {
        defs.families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "note-mono".to_owned());
    }
    ctx.set_fonts(defs);

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(0);
    style.spacing.menu_margin = egui::Margin::symmetric(8, 8);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style
        .text_styles
        .insert(TextStyle::Body, egui::FontId::new(13.0, family_regular()));
    style
        .text_styles
        .insert(TextStyle::Button, egui::FontId::new(12.5, family_regular()));
    style
        .text_styles
        .insert(TextStyle::Small, egui::FontId::new(11.0, family_regular()));
    style
        .text_styles
        .insert(TextStyle::Heading, egui::FontId::new(17.0, family_medium()));
    style.text_styles.insert(
        TextStyle::Monospace,
        egui::FontId::new(12.0, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
    ctx.set_theme(egui::ThemePreference::Dark);
}

fn family_fallback(
    defs: &mut FontDefinitions,
    name: &str,
    primary: Vec<String>,
    proportional_fallback: &[String],
) {
    let mut fam = primary;
    for font in proportional_fallback {
        if !fam.contains(font) {
            fam.push(font.clone());
        }
    }
    defs.families.insert(FontFamily::Name(Arc::from(name)), fam);
}

/// Apply the paper gradient fill to a rect using three horizontal bands.
pub fn paint_paper_gradient(painter: &egui::Painter, rect: egui::Rect) {
    let bands = 24;
    for i in 0..bands {
        let t0 = i as f32 / bands as f32;
        let t1 = (i + 1) as f32 / bands as f32;
        let mid = (t0 + t1) * 0.5;
        let c = if mid < 0.42 {
            lerp_color(PAPER_TOP, PAPER_MID, mid / 0.42)
        } else {
            lerp_color(PAPER_MID, PAPER_BOTTOM, (mid - 0.42) / 0.58)
        };
        let band = egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.top() + rect.height() * t0),
            egui::pos2(rect.right(), rect.top() + rect.height() * t1 + 1.0),
        );
        painter.rect_filled(band, 0.0, c);
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn rich(size: f32, color: Color32) -> RichText {
    RichText::new("").size(size).color(color)
}

/// Set the hand cursor for an enabled, hovered response and return `hovered`.
/// Custom-drawn widgets call this because egui has no global cursor for
/// arbitrary `ui.interact` surfaces.
pub fn hand_cursor(ui: &egui::Ui, response: &egui::Response) -> bool {
    let hovered = response.enabled() && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    hovered
}

/// Shared translucent pressed overlay used by custom rows and buttons. It is
/// painted after the widget content so the entire target depresses visibly
/// while the primary mouse button is held, not only after release.
pub fn press_feedback(ui: &egui::Ui, rect: egui::Rect, radius: u8, response: &egui::Response) {
    if response.enabled() && response.is_pointer_button_down_on() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(radius),
            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
        );
    }
}

/// A compact text button using the fill-only design language.
pub fn text_button(ui: &mut egui::Ui, label: &str, primary: bool, enabled: bool) -> egui::Response {
    let font = FontId::new(
        12.0,
        if primary {
            family_medium()
        } else {
            family_regular()
        },
    );
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT_SOFT);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 20.0, 30.0_f32.max(galley.size().y + 8.0)),
        sense,
    );
    let hovered = enabled && hand_cursor(ui, &response);
    let pressed = enabled && response.is_pointer_button_down_on();
    let fill = if !enabled {
        if primary {
            Color32::from_rgb(70, 70, 70)
        } else {
            Color32::from_rgb(42, 42, 42)
        }
    } else if primary {
        if pressed {
            Color32::from_rgb(204, 204, 204)
        } else if hovered {
            Color32::from_rgb(248, 248, 248)
        } else {
            ACCENT
        }
    } else if pressed {
        Color32::from_rgb(34, 34, 34)
    } else if hovered {
        Color32::from_rgb(60, 60, 60)
    } else {
        Color32::from_rgb(46, 46, 46)
    };
    let text_color = if !enabled {
        if primary { MUTED } else { FAINT }
    } else if primary {
        ACCENT_INK
    } else if hovered || pressed {
        TEXT
    } else {
        TEXT_SOFT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    if pressed {
        press_feedback(ui, rect, 8, &response);
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, text_color);
    ui.painter().galley(
        egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    response
}

/// Plain in-place action text (quiet link style) with hover and press states.
pub fn quiet_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font = FontId::new(12.0, family_regular());
    let measured = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT_SOFT);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(
            measured.size().x + 20.0,
            30.0_f32.max(measured.size().y + 12.0),
        ),
        egui::Sense::click(),
    );
    let hovered = hand_cursor(ui, &response);
    let pressed = response.is_pointer_button_down_on();
    if pressed {
        press_feedback(ui, rect, 6, &response);
    }
    let color = if pressed {
        MUTED
    } else if hovered {
        ACCENT
    } else {
        TEXT_SOFT
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
    response
}

/// A 28×28 icon button with a hover/active fill, matching the titlebar and
/// workspace tool buttons.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    active: bool,
    tooltip: &str,
    color: Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let fill = if pressed {
        Color32::from_rgba_unmultiplied(255, 255, 255, 32)
    } else if active {
        Color32::from_rgba_unmultiplied(255, 255, 255, 24)
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    let c = if active || pressed {
        TEXT
    } else if hovered {
        TEXT_SOFT
    } else {
        color
    };
    crate::ui_icons::paint_centered(ui.painter(), rect, icon, c, 16.0, 1.6);
    if pressed {
        press_feedback(ui, rect, 6, &response);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// An allocation-free icon button with a caller-chosen size (used for modal X).
pub fn icon_button_sized(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    glyph_px: f32,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    if hovered {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(255, 255, 255, 22),
        );
    }
    crate::ui_icons::paint_centered(
        ui.painter(),
        rect,
        icon,
        if hovered || pressed { TEXT } else { TEXT_SOFT },
        glyph_px,
        1.6,
    );
    if pressed {
        press_feedback(ui, rect, 8, &response);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Design-token switch: 38×22 pill with a 16 px knob.
pub fn switch(ui: &mut egui::Ui, checked: &mut bool, enabled: bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(38.0, 22.0), egui::Sense::click());
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if !enabled {
        response = response.on_hover_text("当前不可用");
    }
    if enabled && response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let visuals = ui.style();
    let bg = if *checked {
        if enabled {
            if pressed {
                Color32::from_rgb(204, 204, 204)
            } else if hovered {
                Color32::from_rgb(248, 248, 248)
            } else {
                Color32::from_rgb(230, 230, 230)
            }
        } else {
            Color32::from_rgb(92, 92, 92)
        }
    } else if enabled {
        if pressed {
            Color32::from_rgb(44, 44, 44)
        } else if hovered {
            Color32::from_rgb(76, 76, 76)
        } else {
            Color32::from_rgb(58, 58, 58)
        }
    } else {
        Color32::from_rgb(42, 42, 42)
    };
    let knob = if *checked {
        if enabled {
            Color32::from_rgb(22, 22, 22)
        } else {
            Color32::from_rgb(64, 64, 64)
        }
    } else if enabled {
        Color32::from_rgb(181, 181, 181)
    } else {
        Color32::from_rgb(92, 92, 92)
    };
    let _ = visuals;
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    let mut cx = if *checked {
        rect.right() - 11.0
    } else {
        rect.left() + 11.0
    };
    if pressed {
        cx += if *checked { -1.0 } else { 1.0 };
    }
    ui.painter()
        .circle_filled(egui::pos2(cx, rect.center().y), 8.0, knob);
    if pressed {
        press_feedback(ui, rect, 11, &response);
    }
    response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    response
}

/// A group card used by settings, notifications and info dialogs.
pub fn card_frame(fill: Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(fill)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(16, 12))
}

/// Paint a subtle zero-border hairline separator inside a UI.
pub fn hairline(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, DIVIDER);
}

pub fn subtle_bg_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 7))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 11))
        .show(ui, add);
}

/// The result of painting a centered, backdrop-free modal.
pub struct ModalResponse<R> {
    pub inner: R,
    /// Esc pressed or a click outside the dialog card occurred.
    pub close_requested: bool,
    pub card_response: egui::Response,
}

/// Show a centered modal card over the current view. No dimming layer is
/// painted; an invisible full-screen area only observes outside clicks and
/// Escape. Card size is the exact outer size in points.
pub fn modal<R>(
    ctx: &egui::Context,
    id: egui::Id,
    size: egui::Vec2,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> ModalResponse<R> {
    let screen = ctx.content_rect();
    let margin = 24.0;
    let w = size.x.min((screen.width() - margin * 2.0).max(200.0));
    let h = size.y.min((screen.height() - margin * 2.0).max(200.0));
    let available = screen.size() - egui::vec2(margin * 2.0, margin * 2.0);
    let top_left = screen.center() - egui::vec2(w, h) * 0.5;
    let _ = available;

    let mut outside_clicked = false;
    egui::Area::new(id.with("outside"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            let (rect, response) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            let _ = rect;
            if response.clicked() {
                outside_clicked = true;
            }
        });

    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let card_rect = egui::Rect::from_min_size(top_left, egui::vec2(w, h));
    let response = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(top_left)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_min_size(egui::vec2(w, h));
            ui.set_max_size(egui::vec2(w, h));
            // Paint the card surface explicitly in the Area's own layer. This
            // is intentionally independent of egui's Frame background slot so
            // the dialog stays opaque even when another panel is being laid
            // out in the same pass.
            let shadow = egui::epaint::Shadow {
                offset: [0, 24],
                blur: 64,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, 180),
            };
            ui.painter()
                .add(shadow.as_shape(card_rect, CornerRadius::same(16)));
            ui.painter()
                .rect_filled(card_rect, CornerRadius::same(16), MODAL);
            let frame = egui::Frame::NONE.inner_margin(egui::Margin::ZERO);
            frame
                .show(ui, |ui| {
                    ui.set_min_size(egui::vec2(w, h));
                    ui.set_max_size(egui::vec2(w, h));
                    add_contents(ui)
                })
                .inner
        });
    let card_response = response.response;
    ModalResponse {
        inner: response.inner,
        close_requested: escape || outside_clicked,
        card_response,
    }
}

/// Vertically scroll with a hidden native bar; optional salt.
pub fn vscroll(id_salt: impl std::hash::Hash + std::fmt::Debug + Copy) -> egui::ScrollArea {
    egui::ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
}

/// Center a fixed-width content column inside a UI.
pub fn centered_column(ui: &mut egui::Ui, max_width: f32) -> egui::Rect {
    let available = ui.available_width();
    let width = available.min(max_width);
    let offset = ((available - width) * 0.5).max(0.0);
    egui::Rect::from_min_size(
        ui.cursor().min + egui::vec2(offset, 0.0),
        egui::vec2(width, 0.0),
    )
}

/// Format helpers for the new surfaces.
pub fn format_short_timestamp(created_at: &chrono::DateTime<chrono::Utc>) -> String {
    created_at.format("%m-%d %H:%M UTC").to_string()
}

/// Use when iterating fonts in tests or diagnostics.
pub fn installed_font_names(ctx: &egui::Context) -> Vec<String> {
    ctx.fonts(|f| f.families().into_iter().map(|n| n.to_string()).collect())
}

/// Helper for building label layouts with the medium family.
pub fn medium_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .size(size)
        .family(family_medium())
        .color(color)
}

pub fn bold_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .size(size)
        .family(family_bold())
        .color(color)
}

/// Truncate text with a single ellipsis using real-font measurements.
pub fn fit_text(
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
                egui::FontId::new(size, family.clone()),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer_input(pos: egui::Pos2) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 120.0),
            )),
            events: vec![egui::Event::PointerMoved(pos)],
            ..Default::default()
        }
    }

    #[test]
    fn hand_cursor_applies_only_while_hovered() {
        let ctx = egui::Context::default();
        setup(&ctx);
        // Warm up layout so the response rect is known before pointer moves.
        let mut warmup = ctx.run_ui(pointer_input(egui::pos2(180.0, 110.0)), |ui| {
            let (_, response) =
                ui.allocate_exact_size(egui::vec2(80.0, 30.0), egui::Sense::click());
            hand_cursor(ui, &response);
        });
        warmup.textures_delta.clear();
        let mut output = ctx.run_ui(pointer_input(egui::pos2(40.0, 15.0)), |ui| {
            let (_, response) =
                ui.allocate_exact_size(egui::vec2(80.0, 30.0), egui::Sense::click());
            assert!(hand_cursor(ui, &response));
        });
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand
        );
        output.textures_delta.clear();
        let mut output = ctx.run_ui(pointer_input(egui::pos2(180.0, 110.0)), |ui| {
            let (_, response) =
                ui.allocate_exact_size(egui::vec2(80.0, 30.0), egui::Sense::click());
            assert!(!hand_cursor(ui, &response));
        });
        assert_ne!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand
        );
        output.textures_delta.clear();
        // A disabled action is painted with `Sense::hover` so it can still
        // show disabled tooltips, but it must not look clickable.
        let mut disabled = ctx.run_ui(pointer_input(egui::pos2(10.0, 15.0)), |ui| {
            let response = text_button(ui, "保存", true, false);
            assert!(!response.clicked());
        });
        assert_ne!(
            disabled.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand
        );
        disabled.textures_delta.clear();
    }

    #[test]
    fn stock_button_style_opts_into_hand_cursor() {
        let ctx = egui::Context::default();
        setup(&ctx);
        assert_eq!(
            ctx.style_of(egui::Theme::Dark).visuals.interact_cursor,
            Some(egui::CursorIcon::PointingHand)
        );
    }
}
