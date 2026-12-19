//! Pure Rust native desktop application for note (eframe/egui 0.38).
//!
//! Modules:
//! * [`markdown_blocks`], [`editor`], [`embed`], [`diff`], [`metadata_form`] —
//!   block-level WYSIWYG / Markdown source model, embed expansion, diff and
//!   metadata/verify/trust form logic (pure, unit-tested without a window).
//! * [`browse`], [`graph`], [`session`], [`security`] — note list/filter/review,
//!   graph layout, open-note session + conflict/lease state machine and safety
//!   helpers.
//! * [`runtime_glue`], [`tray`], [`app`], [`ui_*`] — integration with
//!   `note-runtime` (settings, HTTP host, patrol/notifications, HTML export,
//!   tray) and the egui UI frames.

pub mod app;
pub mod args;
pub mod browse;
pub mod diff;
pub mod editor;
pub mod embed;
pub mod graph;
pub mod markdown_blocks;
pub mod metadata_form;
pub mod refresh;
pub mod runtime_glue;
pub mod security;
pub mod session;
pub mod tray;
pub mod ui_graph;
pub mod ui_icons;
pub mod ui_live_edit;
pub mod ui_notes;
pub mod ui_notifications;
pub mod ui_overlays;
pub mod ui_review;
pub mod ui_rich;
pub mod ui_right;
pub mod ui_search;
pub mod ui_settings;
pub mod ui_shell;
pub mod ui_theme;
pub mod ui_widgets;
pub mod ui_workspace;
