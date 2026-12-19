# Design icon assets

- `icons.svg` is a byte-identical copy of `design/note-editor/icons.svg`
  (SHA-256 `e93704c304e92891b116bc36596231d040c5da2bac71414a9b1d7e7032e5a222`).
  It contains the Tabler outline symbols and the design's custom `ic-note-*`
  glyphs. Tabler Icons is MIT licensed (Copyright Paweł Kuna).
- `inline_icons.svg` collects the inline SVG snippets that the design places
  directly in `design/note-editor/editor.html` / `editor.js`: the custom spark
  and quote symbols, the context-panel glyph, and the plus, chevron-down,
  tree-chevron and check vectors. Geometry and stroke attributes are copied
  verbatim; only the `id`s of the non-symbol snippets were given local
  `note-*` names so they can be rasterized as standalone symbols.

`src/ui_icons.rs` rasterizes these symbols with `resvg` and caches the
resulting white textures per egui context; callers tint them like the web
design's `currentColor`. Do not replace these with hand-drawn vectors.
