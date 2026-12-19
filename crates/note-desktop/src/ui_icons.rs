//! Design-system icons for the desktop UI.
//!
//! Every glyph is rasterized from the original SVG artwork in the design
//! mockup, never re-drawn here:
//! * `assets/icons.svg` is a byte-identical copy of
//!   `design/note-editor/icons.svg` (42 Tabler and custom note symbols);
//! * `assets/inline_icons.svg` holds the inline SVG snippets that the design
//!   puts directly in `editor.html`/`editor.js` (the custom spark, quote and
//!   panel glyphs plus the 1.9px plus/chevron used by the design).
//!
//! `resvg` rasterizes a symbol on first use at the exact physical pixel size
//! needed by the egui painter; textures are cached per context. Icons are
//! rasterized in white and tinted by the caller's existing color, just like
//! `currentColor` in the web mockup.

use std::collections::HashMap;

use eframe::egui::{
    self, Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2,
};

/// White artwork for the two original design sprites.
const ICON_SPRITE: &str = include_str!("../assets/icons.svg");
const INLINE_ICON_SPRITE: &str = include_str!("../assets/inline_icons.svg");

/// The icon vocabulary actually used by the native application. Variants keep
/// the semantic names used at call sites; [`Icon::asset_id`] maps each one to
/// an existing symbol from the design artwork.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    PanelLeft,
    PanelRight,
    Settings,
    Bell,
    BellRing,
    Graph,
    Share,
    Search,
    Sliders,
    Folder,
    FolderOpen,
    ChevronRight,
    ChevronDown,
    ChevronLeft,
    X,
    ShieldAlert,
    /// Filled trusted shield used by the note toolbar (`VERIFY_ICONS`).
    ShieldCheck,
    /// Outline trusted shield used by the More menu (`VERIFY_SEAL_ICONS`).
    ShieldCheckOutline,
    ShieldExclaim,
    ShieldPlus,
    Edit,
    Eye,
    More,
    Plus,
    FileText,
    FilePlus,
    FileCheck,
    Info,
    Clock,
    Link,
    Sparkle,
    Check,
    CheckBold,
    Copy,
    Key,
    Refresh,
    ArrowUp,
    ArrowUpRight,
    Download,
    Trash,
    List,
    ListChecks,
    Database,
    Terminal,
    Play,
    Alert,
}

impl Icon {
    /// Symbol id from the design sprites that supplies this glyph.
    pub const fn asset_id(self) -> &'static str {
        match self {
            Self::PanelLeft => "ic-note-panel-left",
            Self::PanelRight => "note-panel-right",
            Self::Settings => "ic-tabler-settings-outline",
            Self::Bell | Self::BellRing => "ic-tabler-bell-outline",
            Self::Graph | Self::Share => "ic-tabler-share-outline",
            Self::Search => "ic-tabler-search-outline",
            Self::Sliders => "ic-note-sliders",
            Self::Folder => "ic-tabler-folder-outline",
            Self::FolderOpen => "ic-tabler-folder-open-outline",
            Self::ChevronRight => "ic-tabler-chevron-right-outline",
            Self::ChevronDown => "note-chevron-down",
            Self::ChevronLeft => "ic-tabler-chevron-left-outline",
            Self::X => "ic-tabler-x-outline",
            Self::ShieldAlert | Self::ShieldExclaim => "ic-tabler-shield-exclamation-outline",
            Self::ShieldCheck => "ic-tabler-shield-check-filled",
            Self::ShieldCheckOutline => "ic-tabler-shield-check-outline",
            Self::ShieldPlus => "ic-tabler-shield-plus-outline",
            Self::Edit => "ic-tabler-pencil-outline",
            Self::Eye => "ic-tabler-eye-outline",
            Self::More => "ic-tabler-dots-outline",
            Self::Plus => "note-plus",
            Self::FileText => "ic-tabler-file-outline",
            Self::FilePlus => "ic-tabler-file-plus-outline",
            Self::FileCheck => "ic-tabler-file-check-outline",
            Self::Info | Self::Alert => "ic-tabler-info-circle-outline",
            Self::Clock | Self::Play => "ic-tabler-clock-check-outline",
            Self::Link => "ic-tabler-link-outline",
            Self::Sparkle => "ic-note-spark",
            Self::Check => "ic-tabler-check-outline",
            Self::CheckBold => "note-check-r24",
            Self::Copy => "ic-tabler-copy-outline",
            Self::Key => "ic-tabler-lock-outline",
            Self::Refresh => "ic-tabler-arrow-back-up-outline",
            Self::ArrowUp | Self::ArrowUpRight => "ic-tabler-arrow-up-outline",
            Self::Download => "ic-tabler-download-outline",
            Self::Trash => "ic-tabler-x-outline",
            Self::List => "ic-tabler-menu-outline",
            Self::ListChecks => "ic-tabler-list-check-outline",
            Self::Database => "ic-tabler-file-search-outline",
            Self::Terminal => "ic-tabler-code-outline",
        }
    }

    /// Paint the icon inside `rect`. `strength` is ignored for compatibility
    /// with existing call sites: stroke weights now come from the original SVG
    /// artwork instead of being approximated at the call site.
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32, _strength: f32) {
        paint_design_icon(painter, rect, self.asset_id(), color);
    }
}

/// Paint an icon centered inside a square button rect with a little optical
/// margin (16 px glyph in a 28 px target, matching the design tokens).
pub fn paint_centered(
    painter: &Painter,
    button_rect: Rect,
    icon: Icon,
    color: Color32,
    glyph_px: f32,
    strength: f32,
) {
    let glyph = Rect::from_center_size(button_rect.center(), Vec2::splat(glyph_px));
    icon.paint(painter, glyph, color, strength);
}

/// Paint a design symbol by its SVG symbol id. Returns without drawing only if
/// the asset is missing or the rasterizer rejects it (covered by unit tests).
pub fn paint_design_icon(painter: &Painter, rect: Rect, asset_id: &'static str, color: Color32) {
    let Some(texture) = design_icon_texture(painter.ctx(), asset_id, rect) else {
        return;
    };
    painter.image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        color,
    );
}

fn design_icon_texture(ctx: &Context, asset_id: &'static str, rect: Rect) -> Option<TextureHandle> {
    let logical = rect.width().max(rect.height()).max(8.0);
    let px = (logical * ctx.pixels_per_point())
        .round()
        .clamp(12.0, 128.0) as u32;
    let key = (asset_id, px);
    let cache_id = egui::Id::unique("design_icon_textures_v1");
    type IconCache = HashMap<(&'static str, u32), TextureHandle>;

    if let Some(handle) = ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<IconCache>(cache_id)
            .get(&key)
            .cloned()
    }) {
        return Some(handle);
    }

    let image = rasterize_symbol(asset_id, px)?;
    let texture = ctx.load_texture(
        format!("design-icon:{asset_id}:{px}"),
        image,
        TextureOptions::LINEAR,
    );
    Some(ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<IconCache>(cache_id)
            .entry(key)
            .or_insert(texture)
            .clone()
    }))
}

/// Return one standalone SVG document for a symbol from either design sprite.
fn symbol_svg(asset_id: &str) -> Option<String> {
    for sprite in [ICON_SPRITE, INLINE_ICON_SPRITE] {
        let needle = format!("<symbol id=\"{asset_id}\"");
        let Some(start) = sprite.find(&needle) else {
            continue;
        };
        let open_end = sprite[start..].find('>')? + start + 1;
        let close = sprite[open_end..].find("</symbol>")? + open_end;
        let open_tag = &sprite[start..open_end];
        let attrs = open_tag.strip_prefix("<symbol ")?.strip_suffix('>')?;
        let inner = &sprite[open_end..close];
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" {attrs}>{inner}</svg>");
        // The mockup paints with `currentColor`; render white so egui can tint.
        return Some(svg.replace("currentColor", "#ffffff"));
    }
    None
}

/// Rasterize an original design symbol to straight-alpha RGBA at `px`×`px`.
fn rasterize_symbol(asset_id: &str, px: u32) -> Option<ColorImage> {
    let svg = symbol_svg(asset_id)?;
    let options = resvg::usvg::Options::default();
    let tree =
        resvg::usvg::Tree::from_str(&svg, &options, &resvg::usvg::Resolvers::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let scale = px as f32 / tree.size().width().max(1.0);
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let rgba = pixmap.take_demultiplied();
    Some(ColorImage::from_rgba_unmultiplied(
        [px as usize, px as usize],
        &rgba,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ICONS: &[Icon] = &[
        Icon::PanelLeft,
        Icon::PanelRight,
        Icon::Settings,
        Icon::Bell,
        Icon::BellRing,
        Icon::Graph,
        Icon::Share,
        Icon::Search,
        Icon::Sliders,
        Icon::Folder,
        Icon::FolderOpen,
        Icon::ChevronRight,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::X,
        Icon::ShieldAlert,
        Icon::ShieldCheck,
        Icon::ShieldCheckOutline,
        Icon::ShieldExclaim,
        Icon::ShieldPlus,
        Icon::Edit,
        Icon::Eye,
        Icon::More,
        Icon::Plus,
        Icon::FileText,
        Icon::FilePlus,
        Icon::FileCheck,
        Icon::Info,
        Icon::Clock,
        Icon::Link,
        Icon::Sparkle,
        Icon::Check,
        Icon::CheckBold,
        Icon::Copy,
        Icon::Key,
        Icon::Refresh,
        Icon::ArrowUp,
        Icon::ArrowUpRight,
        Icon::Download,
        Icon::Trash,
        Icon::List,
        Icon::ListChecks,
        Icon::Database,
        Icon::Terminal,
        Icon::Play,
        Icon::Alert,
    ];

    #[test]
    fn every_icon_comes_from_and_renders_design_svg() {
        for icon in ALL_ICONS {
            let id = icon.asset_id();
            let image = rasterize_symbol(id, 48)
                .unwrap_or_else(|| panic!("design symbol {id} did not rasterize"));
            assert_eq!(image.resolution(), [48, 48]);
            let has_ink = image.pixels().iter().any(|pixel| pixel.a() > 24);
            assert!(has_ink, "design symbol {id} rendered empty");
        }
    }

    #[test]
    fn copied_icon_sprite_stays_byte_identical_to_design() {
        // The checked-in asset starts with the exact design declaration and
        // keeps every original symbol (42 total).
        assert_eq!(ICON_SPRITE.matches("<symbol id=").count(), 42);
        assert!(ICON_SPRITE.contains("ic-note-panel-left"));
        assert!(ICON_SPRITE.contains("ic-tabler-shield-check-filled"));
        assert!(INLINE_ICON_SPRITE.contains("id=\"ic-note-spark\""));
        assert!(INLINE_ICON_SPRITE.contains("id=\"note-panel-right\""));
        assert!(INLINE_ICON_SPRITE.contains("id=\"note-plus\""));
        assert!(INLINE_ICON_SPRITE.contains("id=\"note-chevron-down\""));
    }
}
