//! Editing session buffer: block-level WYSIWYG model plus whole-body
//! Markdown source mode, with lossless mode switching.
//!
//! * `Preview` / `Wysiwyg` use the structured [`Document`] (block editing).
//! * `Source` edits the raw body text as a whole.
//! * Switching Preview/Wysiwyg -> Source serializes the current blocks into
//!   the source text; switching Source -> Preview/Wysiwyg re-parses the source.
//!   Doing nothing and switching back yields byte-identical text.

use note_core::markdown::NewlineStyle;

use crate::markdown_blocks::{BlockKind, Document};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    /// Read-only styled reading view (shows freshness/trust/verifier banner).
    Preview,
    /// Click-a-block to edit; styled rendering of all other blocks.
    Wysiwyg,
    /// Whole-body raw Markdown editing.
    Source,
}

impl EditorMode {
    /// Map the runtime `UiSettings.editor_mode_default` string.
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "source" => Self::Source,
            "preview" => Self::Preview,
            _ => Self::Wysiwyg,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Preview => "阅读预览",
            Self::Wysiwyg => "块编辑",
            Self::Source => "Markdown 源码",
        }
    }
}

/// Detect the line-ending style of a raw note file (falls back to LF).
pub fn newline_of_raw(raw: &str) -> NewlineStyle {
    NewlineStyle::detect(raw)
}

#[derive(Debug, Clone)]
pub struct DocumentBuffer {
    mode: EditorMode,
    newline: NewlineStyle,
    doc: Document,
    source_text: String,
    baseline_body: String,
}

impl DocumentBuffer {
    pub fn new(body: &str, newline: NewlineStyle, mode: EditorMode) -> Self {
        Self {
            mode,
            newline,
            doc: Document::parse(body, newline),
            source_text: body.to_string(),
            baseline_body: body.to_string(),
        }
    }

    pub fn mode(&self) -> EditorMode {
        self.mode
    }

    pub fn newline(&self) -> NewlineStyle {
        self.newline
    }

    pub fn baseline_body(&self) -> &str {
        &self.baseline_body
    }

    pub fn is_source(&self) -> bool {
        self.mode == EditorMode::Source
    }

    /// Current body text for the active mode.
    pub fn body(&self) -> String {
        if self.is_source() {
            self.source_text.clone()
        } else {
            self.doc.serialize()
        }
    }

    pub fn source_text(&self) -> &str {
        &self.source_text
    }

    pub fn source_text_mut(&mut self) -> &mut String {
        &mut self.source_text
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    /// Mutable access to the block document. Only meaningful outside Source
    /// mode (the UI only calls this in Preview/Wysiwyg when editing a block).
    pub fn doc_mut(&mut self) -> &mut Document {
        &mut self.doc
    }

    pub fn is_dirty(&self) -> bool {
        self.body() != self.baseline_body
    }

    /// Switch editing mode without losing content.
    pub fn set_mode(&mut self, mode: EditorMode) {
        if mode == self.mode {
            return;
        }
        if mode == EditorMode::Source {
            // Flush block edits into the raw source.
            self.source_text = self.doc.serialize();
            if let Some(detected) = detect_explicit_newline(&self.source_text) {
                self.newline = detected;
                self.doc.newline = detected;
            }
        } else if self.mode == EditorMode::Source {
            // Reparse the raw source into blocks.
            if let Some(detected) = detect_explicit_newline(&self.source_text) {
                self.newline = detected;
            }
            self.doc = Document::parse(&self.source_text, self.newline);
        } else if mode == EditorMode::Wysiwyg && self.mode == EditorMode::Preview {
            // Preview is rendered from the parsed blocks; entering the live
            // editor needs the current raw Markdown as its editable source.
            self.source_text = self.doc.serialize();
        }
        self.mode = mode;
    }

    /// Update the Markdown source from the live rich editor. The block model
    /// is reparsed immediately so `body()`, dirty checks, autosave, source
    /// mode, preview and conflict/lease baselines all stay in sync with the
    /// text the user is seeing.
    pub fn set_live_markdown(&mut self, source: String) {
        if self.mode != EditorMode::Wysiwyg {
            return;
        }
        self.source_text = source;
        self.doc = Document::parse(&self.source_text, self.newline);
    }

    /// Mark the current body as saved and reset block baselines from it.
    pub fn mark_saved(&mut self, saved_body: &str, newline: NewlineStyle) {
        self.baseline_body = saved_body.to_string();
        self.newline = newline;
        self.source_text = saved_body.to_string();
        self.doc = Document::parse(saved_body, newline);
    }

    /// Discard all local edits and restore the baseline body.
    pub fn revert_all(&mut self) {
        self.source_text = self.baseline_body.clone();
        self.doc = Document::parse(&self.baseline_body, self.newline);
    }

    /// Toggle a task checkbox in WYSIWYG mode (the block is then reserialized).
    pub fn toggle_task(&mut self, block_index: usize, item_index: usize) -> bool {
        self.doc.toggle_task(block_index, item_index)
    }

    /// Revert one block to its original source.
    pub fn revert_block(&mut self, block_index: usize) {
        self.doc.revert_block(block_index);
    }

    /// A short human description of the edited blocks (for status text).
    pub fn edited_blocks_summary(&self) -> String {
        if self.is_source() {
            return if self.is_dirty() {
                "源码模式：整篇正文有未保存修改".to_string()
            } else {
                "源码模式：无未保存修改".to_string()
            };
        }
        let edited: Vec<String> = self
            .doc
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.edited && !matches!(b.kind, BlockKind::Blank))
            .map(|(i, b)| format!("#{} {}", i + 1, b.kind.label()))
            .collect();
        if edited.is_empty() {
            "没有编辑过的块（保存时将原样保留全部未编辑块）".to_string()
        } else {
            format!("已编辑块：{}（仅这些块会重新序列化）", edited.join("、"))
        }
    }
}

fn detect_explicit_newline(text: &str) -> Option<NewlineStyle> {
    if text.contains("\r\n") {
        Some(NewlineStyle::CrLf)
    } else if text.contains('\n') {
        Some(NewlineStyle::Lf)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_switching_preserves_content_and_roundtrips() {
        let body = "# Title\n\nParagraph with **bold**.\n\n- [ ] task one\n- [x] task two\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n";
        let mut buf = DocumentBuffer::new(body, NewlineStyle::Lf, EditorMode::Wysiwyg);
        assert_eq!(buf.body(), body);
        assert!(!buf.is_dirty());

        buf.set_mode(EditorMode::Source);
        assert_eq!(buf.source_text(), body);
        assert!(!buf.is_dirty());
        buf.set_mode(EditorMode::Wysiwyg);
        assert_eq!(buf.body(), body);
        assert!(!buf.is_dirty());
        buf.set_mode(EditorMode::Preview);
        buf.set_mode(EditorMode::Source);
        assert_eq!(buf.source_text(), body);
        assert!(!buf.is_dirty());
    }

    #[test]
    fn block_edits_survive_switch_to_source_and_back() {
        let body = "Intro stays   raw\n\n- [ ] one\n- [ ] two\n\nOutro\n";
        let mut buf = DocumentBuffer::new(body, NewlineStyle::Lf, EditorMode::Wysiwyg);
        assert!(buf.toggle_task(1, 0));
        assert!(buf.is_dirty());
        buf.set_mode(EditorMode::Source);
        assert_eq!(
            buf.source_text(),
            "Intro stays   raw\n\n- [x] one\n- [ ] two\n\nOutro\n"
        );
        // Edit the raw source further.
        buf.source_text_mut().push_str("\nExtra source line\n");
        buf.set_mode(EditorMode::Wysiwyg);
        let expected = "Intro stays   raw\n\n- [x] one\n- [ ] two\n\nOutro\n\nExtra source line\n";
        assert_eq!(buf.body(), expected);
        assert!(buf.is_dirty());
        // Switch again with no edits: identical.
        buf.set_mode(EditorMode::Source);
        assert_eq!(buf.source_text(), expected);
    }

    #[test]
    fn dirty_tracking_and_revert() {
        let body = "hello\n";
        let mut buf = DocumentBuffer::new(body, NewlineStyle::Lf, EditorMode::Wysiwyg);
        if let BlockKind::Paragraph { text } = &mut buf.doc_mut().blocks[0].kind {
            *text = "changed".into();
        }
        buf.doc_mut().blocks[0].edited = true;
        assert!(buf.is_dirty());
        assert!(buf.body().starts_with("changed"));
        buf.revert_all();
        assert!(!buf.is_dirty());
        assert_eq!(buf.body(), body);

        buf.set_mode(EditorMode::Source);
        buf.source_text_mut().push_str("more\n");
        assert!(buf.is_dirty());
        buf.mark_saved("hello\nmore\n", NewlineStyle::Lf);
        assert!(!buf.is_dirty());
        assert_eq!(buf.body(), "hello\nmore\n");
    }

    #[test]
    fn mark_saved_resets_block_edit_flags() {
        let mut buf = DocumentBuffer::new("a\n", NewlineStyle::Lf, EditorMode::Wysiwyg);
        if let BlockKind::Paragraph { text } = &mut buf.doc_mut().blocks[0].kind {
            *text = "b".into();
        }
        buf.doc_mut().blocks[0].edited = true;
        buf.mark_saved("b\n", NewlineStyle::Lf);
        assert!(!buf.is_dirty());
        assert!(!buf.doc().any_edited());
        assert_eq!(
            buf.edited_blocks_summary(),
            "没有编辑过的块（保存时将原样保留全部未编辑块）"
        );
    }

    #[test]
    fn mode_from_setting_defaults_to_wysiwyg() {
        assert_eq!(EditorMode::from_setting("source"), EditorMode::Source);
        assert_eq!(EditorMode::from_setting("wysiwyg"), EditorMode::Wysiwyg);
        assert_eq!(EditorMode::from_setting("preview"), EditorMode::Preview);
        assert_eq!(EditorMode::from_setting("unknown"), EditorMode::Wysiwyg);
    }
}
