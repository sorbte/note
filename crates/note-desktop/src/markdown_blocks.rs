//! Top-level Markdown block model used by the block editor.
//!
//! The model deliberately keeps the *exact* original source text for every
//! block. Blocks that the user never edited are written back byte-for-byte
//! (`original_raw`), unknown syntax and raw HTML are kept as source text and
//! never interpreted, and only edited blocks are re-serialized from their
//! structured representation. Concatenating all block sources always
//! reproduces the original body exactly.

use note_core::markdown::NewlineStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnAlign {
    #[default]
    Default,
    Left,
    Center,
    Right,
}

impl ColumnAlign {
    pub fn delimiter_cell(self) -> &'static str {
        match self {
            Self::Default => "---",
            Self::Left => ":---",
            Self::Center => ":---:",
            Self::Right => "---:",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "默认",
            Self::Left => "左对齐",
            Self::Center => "居中",
            Self::Right => "右对齐",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableBlock {
    pub header: Vec<String>,
    pub alignments: Vec<ColumnAlign>,
    pub rows: Vec<Vec<String>>,
}

impl TableBlock {
    pub fn columns(&self) -> usize {
        self.header.len()
    }

    /// Keep header, alignment list and every row the same width.
    pub fn normalize_shape(&mut self) {
        if self.header.is_empty() {
            self.header.push(String::new());
        }
        let cols = self.header.len();
        self.alignments.resize(cols, ColumnAlign::Default);
        self.alignments.truncate(cols);
        for row in &mut self.rows {
            row.resize(cols, String::new());
        }
    }

    pub fn add_row(&mut self) {
        self.normalize_shape();
        self.rows.push(vec![String::new(); self.header.len()]);
    }

    pub fn remove_row(&mut self, index: usize) {
        if index < self.rows.len() {
            self.rows.remove(index);
        }
    }

    pub fn add_column(&mut self) {
        self.normalize_shape();
        self.header.push(String::new());
        self.alignments.push(ColumnAlign::Default);
        for row in &mut self.rows {
            row.push(String::new());
        }
    }

    pub fn remove_column(&mut self, index: usize) {
        self.normalize_shape();
        if self.header.len() <= 1 || index >= self.header.len() {
            return;
        }
        self.header.remove(index);
        self.alignments.remove(index);
        for row in &mut self.rows {
            if index < row.len() {
                row.remove(index);
            }
        }
    }

    pub fn serialize(&self) -> String {
        let mut copy = self.clone();
        copy.normalize_shape();
        let mut lines = Vec::with_capacity(copy.rows.len() + 2);
        lines.push(format_table_row(&copy.header));
        let delim: Vec<String> = copy
            .alignments
            .iter()
            .map(|a| a.delimiter_cell().to_string())
            .collect();
        lines.push(format_table_row(&delim));
        for row in &copy.rows {
            lines.push(format_table_row(row));
        }
        lines.join("\n")
    }
}

fn format_table_row(cells: &[String]) -> String {
    let mut out = String::from("|");
    for cell in cells {
        out.push(' ');
        out.push_str(&cell.replace('|', "\\|").replace(['\n', '\r'], " "));
        out.push_str(" |");
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListItem {
    pub indent: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OrderedItem {
    pub indent: String,
    pub number: u64,
    pub delimiter: char,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskItem {
    pub indent: String,
    pub checked: bool,
    pub text: String,
}

impl TaskItem {
    pub fn marker(&self) -> &'static str {
        if self.checked { "[x]" } else { "[ ]" }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    Blank,
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
    },
    UnorderedList {
        items: Vec<ListItem>,
    },
    OrderedList {
        items: Vec<OrderedItem>,
    },
    TaskList {
        items: Vec<TaskItem>,
    },
    CodeFence {
        fence: char,
        fence_len: usize,
        info: String,
        code: String,
    },
    Quote {
        lines: Vec<String>,
    },
    Table(TableBlock),
    /// Raw HTML block. Kept as source text and rendered literally (never as markup).
    Html {
        text: String,
    },
    ThematicBreak,
    /// Standalone `![[...]]` line, rendered as a read-only embed.
    Embed {
        raw: String,
    },
    /// Indented code / syntax we do not model: kept as opaque source text.
    IndentedCode {
        text: String,
    },
}

impl BlockKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Blank => "空行",
            Self::Heading { .. } => "标题",
            Self::Paragraph { .. } => "段落",
            Self::UnorderedList { .. } => "无序列表",
            Self::OrderedList { .. } => "有序列表",
            Self::TaskList { .. } => "任务列表",
            Self::CodeFence { .. } => "代码块",
            Self::Quote { .. } => "引用",
            Self::Table(_) => "表格",
            Self::Html { .. } => "原始 HTML（按文本保留，不执行）",
            Self::ThematicBreak => "分隔线",
            Self::Embed { .. } => "嵌入（只读）",
            Self::IndentedCode { .. } => "未识别块（按源文本保留）",
        }
    }

    /// True for syntax that is preserved as literal source text and never executed.
    pub fn is_raw_source(&self) -> bool {
        matches!(self, Self::Html { .. } | Self::IndentedCode { .. })
    }

    /// Serialize structured content to Markdown. Uses the document newline
    /// style for generated line breaks; opaque source kinds are returned as-is.
    pub fn serialize(&self, newline: NewlineStyle) -> String {
        let nl = newline.as_str();
        let generated: Option<String> = match self {
            Self::Blank => Some(String::new()),
            Self::Heading { level, text } => {
                let hashes = "#".repeat((*level).clamp(1, 6) as usize);
                let text = text.trim();
                Some(if text.is_empty() {
                    hashes
                } else {
                    format!("{hashes} {text}")
                })
            }
            Self::Paragraph { text } => Some(text.replace("\r\n", "\n")),
            Self::UnorderedList { items } => Some(
                items
                    .iter()
                    .map(|item| format!("{}- {}", item.indent, item.text.replace('\n', " ")))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Self::OrderedList { items } => Some(
                items
                    .iter()
                    .map(|item| {
                        format!(
                            "{}{}{} {}",
                            item.indent,
                            item.number,
                            item.delimiter,
                            item.text.replace('\n', " ")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Self::TaskList { items } => Some(
                items
                    .iter()
                    .map(|item| {
                        format!(
                            "{}- {} {}",
                            item.indent,
                            item.marker(),
                            item.text.replace('\n', " ")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Self::CodeFence {
                fence,
                fence_len,
                info,
                code,
            } => {
                let normalized = code.replace("\r\n", "\n");
                let body = normalized.strip_suffix('\n').unwrap_or(&normalized);
                Some(serialize_code_fence(*fence, *fence_len, info, body))
            }
            Self::Quote { lines } => Some(
                lines
                    .iter()
                    .map(|line| {
                        if line.is_empty() {
                            ">".to_string()
                        } else {
                            format!("> {line}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Self::Table(table) => Some(table.serialize()),
            Self::Html { text } => return text.clone(),
            Self::ThematicBreak => Some("---".to_string()),
            Self::Embed { raw } => return raw.clone(),
            Self::IndentedCode { text } => return text.clone(),
        };
        let out = generated.unwrap_or_default();
        if nl == "\n" {
            out
        } else {
            out.replace('\n', nl)
        }
    }
}

/// Longest run of consecutive `ch` characters in `text`.
fn max_consecutive_char(text: &str, ch: char) -> usize {
    let mut best = 0usize;
    let mut current = 0usize;
    for c in text.chars() {
        if c == ch {
            current += 1;
            best = best.max(current);
        } else {
            current = 0;
        }
    }
    best
}

/// Pick a fence character that cannot be confused with the info string.
/// Backtick fences must never have a backtick in the info string (the parser
/// would not recognize the opening fence at all). Tilde fences switch to
/// backticks when the info contains `~` unless backticks are themselves
/// forbidden; in that case the opening gets a separating space so leading
/// tildes stay part of the info string.
fn choose_fence_char(preferred: char, info: &str) -> char {
    let backtick_ok = !info.contains('`');
    if preferred == '`' {
        if backtick_ok { '`' } else { '~' }
    } else if !info.contains('~') {
        '~'
    } else if backtick_ok {
        '`'
    } else {
        '~'
    }
}

fn code_fence_roundtrips(out: &str, fence: char, fence_len: usize, info: &str, body: &str) -> bool {
    let blocks = parse_blocks(out);
    if blocks.len() != 1 {
        return false;
    }
    matches!(
        &blocks[0].kind,
        BlockKind::CodeFence {
            fence: parsed_fence,
            fence_len: parsed_len,
            info: parsed_info,
            code: parsed_code,
        } if *parsed_fence == fence
            && *parsed_len == fence_len
            && parsed_info == info
            && parsed_code == body
    )
}

/// Serialize a fenced code block so that embedded fence-like lines (or an
/// info string containing the fence character) can never close/split it.
/// The chosen fence run is longer than any run of that character in the code
/// and the result is re-parsed before being returned.
fn serialize_code_fence(preferred: char, preferred_len: usize, info: &str, body: &str) -> String {
    let sanitized: String = info
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let info = sanitized.trim();
    let fence = choose_fence_char(preferred, info);
    let mut len = max_consecutive_char(body, fence).saturating_add(1).max(3);
    if fence == preferred {
        len = len.max(preferred_len.max(3));
    }
    for _ in 0..16 {
        let marker: String = std::iter::repeat_n(fence, len).collect();
        let opening = if info.is_empty() {
            marker.clone()
        } else if fence == '~' && info.starts_with('~') {
            format!("{marker} {info}")
        } else {
            format!("{marker}{info}")
        };
        let out = if body.is_empty() {
            format!("{opening}\n{marker}")
        } else {
            format!("{opening}\n{body}\n{marker}")
        };
        if code_fence_roundtrips(&out, fence, len, info, body) {
            return out;
        }
        len += 1;
    }
    // Unreachable for well-formed input (a fence longer than every run in the
    // body always closes cleanly); keep a safe, correctly sized fallback.
    let marker: String = std::iter::repeat_n(fence, len).collect();
    let opening = if info.is_empty() || (fence == '~' && info.starts_with('~')) {
        format!("{marker} {info}")
    } else {
        format!("{marker}{info}")
    };
    if body.is_empty() {
        format!("{opening}\n{marker}")
    } else {
        format!("{opening}\n{body}\n{marker}")
    }
}

/// One top-level block with its exact original source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    /// Exact source text of this block including its trailing separator.
    pub original_raw: String,
    /// Original block body (without trailing separator); kept for "revert block".
    pub source_body: String,
    /// Trailing newline / blank-line separator kept verbatim when re-serializing.
    pub suffix: String,
    /// Whether the structured content was edited by the user.
    pub edited: bool,
}

impl Block {
    pub fn serialize(&self, newline: NewlineStyle) -> String {
        if !self.edited || matches!(self.kind, BlockKind::Blank) {
            return self.original_raw.clone();
        }
        self.kind.serialize(newline) + &self.suffix
    }

    pub fn from_source(source: String) -> Self {
        parse_blocks(&source)
            .into_iter()
            .next()
            .unwrap_or_else(|| Self {
                kind: BlockKind::Blank,
                original_raw: source,
                source_body: String::new(),
                suffix: String::new(),
                edited: false,
            })
    }

    pub fn revert(&mut self) {
        *self = Self::from_source(self.original_raw.clone());
    }
}

/// A full body split into top-level blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub newline: NewlineStyle,
}

impl Document {
    pub fn parse(body: &str, newline: NewlineStyle) -> Self {
        Self {
            blocks: parse_blocks(body),
            newline,
        }
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            out.push_str(&block.serialize(self.newline));
        }
        out
    }

    /// Concatenate the untouched source of every block; equals the original body
    /// when no block was edited.
    pub fn original_source(&self) -> String {
        self.blocks
            .iter()
            .map(|block| block.original_raw.as_str())
            .collect()
    }

    pub fn any_edited(&self) -> bool {
        self.blocks.iter().any(|block| block.edited)
    }

    pub fn revert_all(&mut self) {
        for block in &mut self.blocks {
            block.revert();
        }
    }

    pub fn revert_block(&mut self, index: usize) {
        if let Some(block) = self.blocks.get_mut(index) {
            block.revert();
        }
    }

    /// Toggle a task-list checkbox. The block is then re-serialized with
    /// canonical `- [ ]` / `- [x]` markers.
    pub fn toggle_task(&mut self, block_index: usize, item_index: usize) -> bool {
        let Some(block) = self.blocks.get_mut(block_index) else {
            return false;
        };
        let BlockKind::TaskList { items } = &mut block.kind else {
            return false;
        };
        let Some(item) = items.get_mut(item_index) else {
            return false;
        };
        item.checked = !item.checked;
        block.edited = true;
        true
    }
}

#[derive(Debug, Clone, Copy)]
struct RawLine<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    end_without_eol: usize,
}

fn raw_lines(source: &str) -> Vec<RawLine<'_>> {
    let mut out = Vec::new();
    let bytes = source.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let mut end_without_eol = i;
            if i > start && bytes[i - 1] == b'\r' {
                end_without_eol = i - 1;
            }
            out.push(RawLine {
                text: &source[start..end_without_eol],
                start,
                end: i + 1,
                end_without_eol,
            });
            start = i + 1;
        }
        i += 1;
    }
    if start < bytes.len() {
        out.push(RawLine {
            text: &source[start..],
            start,
            end: bytes.len(),
            end_without_eol: bytes.len(),
        });
    }
    out
}

fn build_block(
    source: &str,
    lines: &[RawLine<'_>],
    start_line: usize,
    last_content_line: usize,
    end_line_excl: usize,
    kind: BlockKind,
) -> Block {
    let body_end = lines[last_content_line].end_without_eol;
    let raw_end = lines[end_line_excl - 1].end;
    let source_start = lines[start_line].start;
    let body = source[source_start..body_end].to_string();
    let suffix = source[body_end..raw_end].to_string();
    let original_raw = source[source_start..raw_end].to_string();
    Block {
        kind,
        original_raw,
        source_body: body,
        suffix,
        edited: false,
    }
}

/// Parse a body into blocks. Concatenating `original_raw` of the result always
/// equals `body` exactly.
pub fn parse_blocks(body: &str) -> Vec<Block> {
    let lines = raw_lines(body);
    let mut blocks = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        if lines[i].text.trim().is_empty() {
            // Leading or isolated blank lines (blank lines after a block are
            // absorbed into that block's suffix).
            let start = i;
            let mut j = i;
            while j < lines.len() && lines[j].text.trim().is_empty() {
                j += 1;
            }
            let raw = body[lines[start].start..lines[j - 1].end].to_string();
            blocks.push(Block {
                kind: BlockKind::Blank,
                original_raw: raw.clone(),
                source_body: String::new(),
                suffix: raw,
                edited: false,
            });
            i = j;
            continue;
        }
        let start = i;
        let (kind, last_content, next) = classify_block(&lines, i);
        let mut j = next;
        while j < lines.len() && lines[j].text.trim().is_empty() {
            j += 1;
        }
        blocks.push(build_block(body, &lines, start, last_content, j, kind));
        i = j;
    }
    blocks
}

fn is_fence_line(text: &str) -> Option<(char, usize, &str)> {
    let trimmed = text.trim_start();
    if text.len() - trimmed.len() > 3 {
        return None;
    }
    let ch = trimmed.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let run = trimmed.chars().take_while(|c| *c == ch).count();
    if run < 3 {
        return None;
    }
    let info = &trimmed[run..];
    if ch == '`' && info.contains('`') {
        return None;
    }
    Some((ch, run, info.trim()))
}

fn heading_prefix(text: &str) -> Option<(u8, &str)> {
    let trimmed = text.trim_start();
    if text.len() - trimmed.len() > 3 {
        return None;
    }
    let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    Some((hashes as u8, rest))
}

fn is_thematic_break(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() < 3 {
        return false;
    }
    let mut marker = None;
    let mut count = 0;
    for ch in trimmed.chars() {
        if ch == ' ' || ch == '\t' {
            continue;
        }
        if !matches!(ch, '-' | '*' | '_') {
            return false;
        }
        if let Some(existing) = marker {
            if existing != ch {
                return false;
            }
        } else {
            marker = Some(ch);
        }
        count += 1;
    }
    count >= 3
}

struct TaskParts<'a> {
    indent: &'a str,
    checked: bool,
    text: &'a str,
}

fn parse_task_item(text: &str) -> Option<TaskParts<'_>> {
    let indent_len = text.len() - text.trim_start().len();
    let indent = &text[..indent_len];
    let rest = &text[indent_len..];
    let mut chars = rest.chars();
    let marker = chars.next()?;
    if !matches!(marker, '-' | '*' | '+') {
        return None;
    }
    let after_marker = &rest[1..];
    if !after_marker.starts_with(' ') && !after_marker.starts_with('\t') {
        return None;
    }
    let after_ws = after_marker.trim_start();
    let mut c = after_ws.chars();
    if c.next()? != '[' {
        return None;
    }
    let state = c.next()?;
    if c.next()? != ']' {
        return None;
    }
    let checked = match state {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let after_box = &after_ws[3..];
    if !after_box.is_empty() && !after_box.starts_with(' ') && !after_box.starts_with('\t') {
        return None;
    }
    Some(TaskParts {
        indent,
        checked,
        text: after_box.trim_start(),
    })
}

fn parse_unordered_item(text: &str) -> Option<ListItem> {
    let indent_len = text.len() - text.trim_start().len();
    let indent = &text[..indent_len];
    let rest = &text[indent_len..];
    let marker = rest.chars().next()?;
    if !matches!(marker, '-' | '*' | '+') {
        return None;
    }
    let after = &rest[1..];
    if !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    Some(ListItem {
        indent: indent.to_string(),
        text: after.trim_start().to_string(),
    })
}

fn parse_ordered_item(text: &str) -> Option<OrderedItem> {
    let indent_len = text.len() - text.trim_start().len();
    let indent = &text[..indent_len];
    let rest = &text[indent_len..];
    let digit_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len == 0 || digit_len > 9 {
        return None;
    }
    let number: u64 = rest[..digit_len].parse().ok()?;
    let after_digits = &rest[digit_len..];
    let delimiter = after_digits.chars().next()?;
    if delimiter != '.' && delimiter != ')' {
        return None;
    }
    let after = &after_digits[1..];
    if !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    Some(OrderedItem {
        indent: indent.to_string(),
        number,
        delimiter,
        text: after.trim_start().to_string(),
    })
}

fn is_html_block_start(text: &str) -> bool {
    let trimmed = text.trim_start();
    if text.len() - trimmed.len() > 3 {
        return false;
    }
    let mut chars = trimmed.chars();
    if chars.next() != Some('<') {
        return false;
    }
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?')
}

fn is_standalone_embed(text: &str) -> bool {
    let trimmed = text.trim();
    if !trimmed.starts_with("![[") || !trimmed.ends_with("]]") {
        return false;
    }
    match trimmed[3..].find("]]") {
        Some(rel) => 3 + rel + 2 == trimmed.len(),
        None => false,
    }
}

fn parse_quote_line(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    if text.len() - trimmed.len() > 3 {
        return None;
    }
    let rest = trimmed.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest).to_string())
}

fn is_indented_code(text: &str) -> bool {
    text.starts_with("    ") || text.starts_with('\t')
}

fn split_table_cells(line: &str) -> Vec<String> {
    let mut trimmed = line.trim();
    if let Some(stripped) = trimmed.strip_prefix('|') {
        trimmed = stripped;
    }
    let bytes = trimmed.as_bytes();
    let mut ends_with_pipe = false;
    if bytes.last() == Some(&b'|') {
        let mut backslashes = 0usize;
        let mut k = bytes.len() - 1;
        while k > 0 && bytes[k - 1] == b'\\' {
            backslashes += 1;
            k -= 1;
        }
        if backslashes.is_multiple_of(2) {
            ends_with_pipe = true;
        }
    }
    if ends_with_pipe {
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            current.push('|');
        } else if ch == '|' {
            cells.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    cells.push(current.trim().to_string());
    cells
}

fn parse_delimiter_row(line: &str) -> Option<Vec<ColumnAlign>> {
    if !line.contains('-') || !line.contains('|') {
        return None;
    }
    let cells = split_table_cells(line);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in &cells {
        let cell = cell.trim();
        if cell.is_empty() {
            return None;
        }
        let left = cell.starts_with(':');
        let right = cell.ends_with(':');
        let core = cell.trim_start_matches(':').trim_end_matches(':');
        if core.is_empty() || !core.chars().all(|c| c == '-') {
            return None;
        }
        aligns.push(match (left, right) {
            (true, true) => ColumnAlign::Center,
            (true, false) => ColumnAlign::Left,
            (false, true) => ColumnAlign::Right,
            (false, false) => ColumnAlign::Default,
        });
    }
    Some(aligns)
}

fn try_parse_table(lines: &[RawLine<'_>], i: usize) -> Option<(TableBlock, usize)> {
    if i + 1 >= lines.len() {
        return None;
    }
    let header_line = lines[i].text;
    if !header_line.contains('|') {
        return None;
    }
    let alignments = parse_delimiter_row(lines[i + 1].text)?;
    let header = split_table_cells(header_line);
    if header.is_empty() || header.len() != alignments.len() {
        return None;
    }
    let mut rows = Vec::new();
    let mut j = i + 2;
    while j < lines.len() {
        let text = lines[j].text;
        if text.trim().is_empty() || !text.contains('|') {
            break;
        }
        if is_fence_line(text).is_some()
            || heading_prefix(text).is_some()
            || parse_quote_line(text).is_some()
        {
            break;
        }
        let mut cells = split_table_cells(text);
        cells.resize(header.len(), String::new());
        rows.push(cells);
        j += 1;
    }
    Some((
        TableBlock {
            header,
            alignments,
            rows,
        },
        j,
    ))
}

/// Returns true when a line at index `idx` starts a non-paragraph block.
fn starts_new_block(lines: &[RawLine<'_>], idx: usize) -> bool {
    let text = lines[idx].text;
    if text.trim().is_empty() {
        return true;
    }
    is_fence_line(text).is_some()
        || heading_prefix(text).is_some()
        || is_thematic_break(text)
        || parse_task_item(text).is_some()
        || parse_unordered_item(text).is_some()
        || parse_ordered_item(text).is_some()
        || parse_quote_line(text).is_some()
        || is_html_block_start(text)
        || is_standalone_embed(text)
        || is_indented_code(text)
        || try_parse_table(lines, idx).is_some()
}

/// Classify the block starting at line `i`.
/// Returns `(kind, last_content_line_index, next_line_index_exclusive)`.
fn classify_block(lines: &[RawLine<'_>], i: usize) -> (BlockKind, usize, usize) {
    let text = lines[i].text;

    // 1. Fenced code block.
    if let Some((fence, fence_len, info)) = is_fence_line(text) {
        let mut j = i + 1;
        let mut closed = false;
        while j < lines.len() {
            let candidate = lines[j].text.trim_start();
            let run = candidate.chars().take_while(|c| *c == fence).count();
            if run >= fence_len && candidate[run..].trim().is_empty() {
                closed = true;
                break;
            }
            j += 1;
        }
        let (code_end_excl, last_content, next) = if closed {
            (j, j, j + 1)
        } else {
            (lines.len(), lines.len() - 1, lines.len())
        };
        let code = lines[i + 1..code_end_excl]
            .iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
            .join("\n");
        return (
            BlockKind::CodeFence {
                fence,
                fence_len,
                info: info.to_string(),
                code,
            },
            last_content,
            next,
        );
    }

    // 2. ATX heading.
    if let Some((level, rest)) = heading_prefix(text) {
        let mut heading_text = rest.trim().to_string();
        if let Some(hash_pos) = heading_text.rfind('#') {
            let after = &heading_text[hash_pos..];
            if after.chars().all(|c| c == '#')
                && heading_text[..hash_pos]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c == ' ' || c == '\t')
            {
                heading_text = heading_text[..hash_pos].trim_end().to_string();
            }
        }
        return (
            BlockKind::Heading {
                level,
                text: heading_text,
            },
            i,
            i + 1,
        );
    }

    // 3. Thematic break.
    if is_thematic_break(text) {
        return (BlockKind::ThematicBreak, i, i + 1);
    }

    // 4. Table.
    if let Some((table, next)) = try_parse_table(lines, i) {
        return (BlockKind::Table(table), next - 1, next);
    }

    // 5. Task list.
    if parse_task_item(text).is_some() {
        let mut items = Vec::new();
        let mut j = i;
        while j < lines.len() {
            if let Some(parts) = parse_task_item(lines[j].text) {
                items.push(TaskItem {
                    indent: parts.indent.to_string(),
                    checked: parts.checked,
                    text: parts.text.to_string(),
                });
                j += 1;
            } else {
                break;
            }
        }
        return (BlockKind::TaskList { items }, j - 1, j);
    }

    // 6. Unordered list.
    if parse_unordered_item(text).is_some() {
        let mut items = Vec::new();
        let mut j = i;
        while j < lines.len() {
            if let Some(item) = parse_unordered_item(lines[j].text) {
                items.push(item);
                j += 1;
            } else {
                break;
            }
        }
        return (BlockKind::UnorderedList { items }, j - 1, j);
    }

    // 7. Ordered list.
    if parse_ordered_item(text).is_some() {
        let mut items = Vec::new();
        let mut j = i;
        while j < lines.len() {
            if let Some(item) = parse_ordered_item(lines[j].text) {
                items.push(item);
                j += 1;
            } else {
                break;
            }
        }
        return (BlockKind::OrderedList { items }, j - 1, j);
    }

    // 8. Block quote.
    if parse_quote_line(text).is_some() {
        let mut quote_lines = Vec::new();
        let mut j = i;
        while j < lines.len() {
            if let Some(line) = parse_quote_line(lines[j].text) {
                quote_lines.push(line);
                j += 1;
            } else {
                break;
            }
        }
        return (BlockKind::Quote { lines: quote_lines }, j - 1, j);
    }

    // 9. HTML block (raw, never interpreted).
    if is_html_block_start(text) {
        let mut j = i;
        while j < lines.len() && !lines[j].text.trim().is_empty() {
            j += 1;
        }
        let raw_text = lines[i..j]
            .iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
            .join("\n");
        return (BlockKind::Html { text: raw_text }, j - 1, j);
    }

    // 10. Standalone embed.
    if is_standalone_embed(text) {
        return (
            BlockKind::Embed {
                raw: text.trim().to_string(),
            },
            i,
            i + 1,
        );
    }

    // 11. Indented code / unrecognized indented block.
    if is_indented_code(text) {
        let mut j = i;
        let mut last_content = i;
        while j < lines.len() {
            let candidate = lines[j].text;
            if candidate.trim().is_empty() {
                j += 1;
                continue;
            }
            if is_indented_code(candidate) {
                last_content = j;
                j += 1;
            } else {
                break;
            }
        }
        let code_text = lines[i..=last_content]
            .iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
            .join("\n");
        return (
            BlockKind::IndentedCode { text: code_text },
            last_content,
            last_content + 1,
        );
    }

    // 12. Paragraph.
    let mut j = i + 1;
    while j < lines.len() && !starts_new_block(lines, j) {
        j += 1;
    }
    let para_text = lines[i..j]
        .iter()
        .map(|l| l.text)
        .collect::<Vec<_>>()
        .join("\n");
    (BlockKind::Paragraph { text: para_text }, j - 1, j)
}

// ---------------------------------------------------------------------------
// Inline tokens (used for styled rendering; never executes HTML or loads assets)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineKind {
    Text,
    Bold,
    Italic,
    Strike,
    Code,
    /// Standard Markdown link `[text](target)`.
    Link {
        target: String,
    },
    /// Standard Markdown image `![alt](target)`: rendered as a placeholder; never auto-loaded.
    Image {
        target: String,
    },
    /// `[[target|alias]]`, `[[note#heading]]`, `[[note#^block]]`
    WikiLink {
        target: String,
        alias: Option<String>,
    },
    /// Inline `![[...]]` embed placeholder.
    Embed {
        target: String,
    },
    /// Raw inline HTML tag: rendered as literal text.
    Html,
    SoftBreak,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineToken {
    pub kind: InlineKind,
    /// Exact source text of the token.
    pub raw: String,
    /// Display text (without markup) for simple tokens.
    pub text: String,
}

fn find_unescaped(haystack: &str, needle: &str) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let mut start = 0usize;
    while let Some(rel) = haystack[start..].find(needle) {
        let pos = start + rel;
        let mut backslashes = 0usize;
        let mut k = pos;
        while k > 0 && bytes[k - 1] == b'\\' {
            backslashes += 1;
            k -= 1;
        }
        if backslashes.is_multiple_of(2) {
            return Some(pos);
        }
        start = pos + needle.len();
    }
    None
}

fn find_matching_paren(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut prev_backslash = false;
    for (idx, ch) in s.char_indices() {
        if prev_backslash {
            prev_backslash = false;
            continue;
        }
        match ch {
            '\\' => prev_backslash = true,
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    return Some(idx);
                }
                depth -= 1;
            }
            '\n' => return None,
            _ => {}
        }
    }
    None
}

fn clean_link_target(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('<')
        && let Some(end) = rest.find('>')
    {
        return rest[..end].to_string();
    }
    let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace());
    parts.next().unwrap_or("").to_string()
}

/// Tokenize inline Markdown. The tokenizer is intentionally conservative:
/// anything it does not understand is returned as literal text, so raw HTML
/// and unknown syntax are displayed verbatim and never interpreted.
pub fn tokenize_inline(text: &str) -> Vec<InlineToken> {
    let mut tokens: Vec<InlineToken> = Vec::new();
    let mut plain = String::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;

    fn flush_plain(plain: &mut String, tokens: &mut Vec<InlineToken>) {
        if !plain.is_empty() {
            tokens.push(InlineToken {
                kind: InlineKind::Text,
                raw: plain.clone(),
                text: std::mem::take(plain),
            });
        }
    }

    while i < bytes.len() {
        if !text.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let rest = &text[i..];

        // Escaped punctuation: display the literal character.
        if rest.starts_with('\\') {
            let mut chars = rest.chars();
            chars.next();
            if let Some(next) = chars.next()
                && next.is_ascii_punctuation()
            {
                plain.push(next);
                i += 1 + next.len_utf8();
                continue;
            }
        }

        if rest.starts_with('\n') {
            flush_plain(&mut plain, &mut tokens);
            tokens.push(InlineToken {
                kind: InlineKind::SoftBreak,
                raw: "\n".to_string(),
                text: "\n".to_string(),
            });
            i += 1;
            continue;
        }

        // Embeds and wikilinks.
        let wiki_prefix = if rest.starts_with("![[") {
            Some(("![[", true))
        } else if rest.starts_with("[[") {
            Some(("[[", false))
        } else {
            None
        };
        if let Some((open, is_embed)) = wiki_prefix
            && let Some(close_rel) = rest[open.len()..].find("]]")
        {
            let inner = &rest[open.len()..open.len() + close_rel];
            if !inner.contains('\n') && !inner.trim().is_empty() {
                let end = open.len() + close_rel + 2;
                let raw = rest[..end].to_string();
                flush_plain(&mut plain, &mut tokens);
                if is_embed {
                    let target = inner.split('|').next().unwrap_or(inner).trim().to_string();
                    tokens.push(InlineToken {
                        kind: InlineKind::Embed { target },
                        raw,
                        text: inner.to_string(),
                    });
                } else {
                    let (target_part, alias) = match inner.find('|') {
                        Some(pos) => (&inner[..pos], Some(inner[pos + 1..].to_string())),
                        None => (inner, None),
                    };
                    let target = target_part.trim().to_string();
                    let display = alias.clone().unwrap_or_else(|| target.clone());
                    tokens.push(InlineToken {
                        kind: InlineKind::WikiLink { target, alias },
                        raw,
                        text: display,
                    });
                }
                i += end;
                continue;
            }
        }

        // Images: `![alt](target)`.
        if rest.starts_with("![")
            && let Some(close_bracket) = find_unescaped(&rest[2..], "](")
        {
            let alt_end = 2 + close_bracket;
            let after = &rest[alt_end + 2..];
            if let Some(close_paren) = find_matching_paren(after) {
                let target = clean_link_target(&after[..close_paren]);
                let end = alt_end + 2 + close_paren + 1;
                if !target.is_empty() {
                    flush_plain(&mut plain, &mut tokens);
                    tokens.push(InlineToken {
                        kind: InlineKind::Image {
                            target: target.clone(),
                        },
                        raw: rest[..end].to_string(),
                        text: rest[2..alt_end].to_string(),
                    });
                    i += end;
                    continue;
                }
            }
        }

        // Standard links: `[text](target)`.
        if rest.starts_with('[')
            && let Some(close_bracket) = find_unescaped(&rest[1..], "](")
        {
            let text_end = 1 + close_bracket;
            let after = &rest[text_end + 2..];
            if let Some(close_paren) = find_matching_paren(after) {
                let target = clean_link_target(&after[..close_paren]);
                let end = text_end + 2 + close_paren + 1;
                if !target.is_empty() {
                    flush_plain(&mut plain, &mut tokens);
                    tokens.push(InlineToken {
                        kind: InlineKind::Link {
                            target: target.clone(),
                        },
                        raw: rest[..end].to_string(),
                        text: rest[1..text_end].to_string(),
                    });
                    i += end;
                    continue;
                }
            }
        }

        // Inline code spans.
        if rest.starts_with('`') {
            let run = rest.bytes().take_while(|b| *b == b'`').count();
            let mut j = run;
            let mut found = None;
            while j < bytes.len() - i {
                if bytes[i + j] == b'`' {
                    let close_run = bytes[i + j..].iter().take_while(|b| **b == b'`').count();
                    if close_run == run {
                        found = Some(j);
                        break;
                    }
                    j += close_run;
                } else {
                    j += 1;
                }
            }
            if let Some(close) = found {
                let inner = &rest[run..close];
                if !inner.contains('\n') {
                    let mut display = inner.to_string();
                    if display.len() >= 2
                        && display.starts_with(' ')
                        && display.ends_with(' ')
                        && !display.trim().is_empty()
                    {
                        display = display[1..display.len() - 1].to_string();
                    }
                    let end = close + run;
                    flush_plain(&mut plain, &mut tokens);
                    tokens.push(InlineToken {
                        kind: InlineKind::Code,
                        raw: rest[..end].to_string(),
                        text: display,
                    });
                    i += end;
                    continue;
                }
            }
        }

        // Bold / italic / strikethrough.
        let mut handled_emphasis = false;
        for (marker, kind) in [
            ("**", InlineKind::Bold),
            ("__", InlineKind::Bold),
            ("~~", InlineKind::Strike),
            ("*", InlineKind::Italic),
            ("_", InlineKind::Italic),
        ] {
            if !rest.starts_with(marker) {
                continue;
            }
            let inner_start = marker.len();
            let after_open = &rest[inner_start..];
            if after_open.is_empty() || after_open.starts_with(char::is_whitespace) {
                continue;
            }
            if marker.starts_with('_') {
                let prev = text[..i].chars().next_back();
                if prev.is_some_and(|c| c.is_alphanumeric()) {
                    continue;
                }
            }
            if let Some(close_rel) = find_unescaped(after_open, marker) {
                let inner = &after_open[..close_rel];
                if inner.is_empty() || inner.contains('\n') {
                    continue;
                }
                if inner.ends_with(char::is_whitespace) {
                    continue;
                }
                if marker.len() == 1 && (inner.starts_with('*') || inner.ends_with('*')) {
                    continue;
                }
                let end = inner_start + close_rel + marker.len();
                flush_plain(&mut plain, &mut tokens);
                tokens.push(InlineToken {
                    kind,
                    raw: rest[..end].to_string(),
                    text: inner.to_string(),
                });
                i += end;
                handled_emphasis = true;
                break;
            }
        }
        if handled_emphasis {
            continue;
        }

        // Raw inline HTML tag: keep as literal, never interpret.
        if rest.starts_with('<') {
            let mut chars = rest.chars();
            chars.next();
            if chars
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?')
                && let Some(close_rel) = rest.find('>')
            {
                let raw = rest[..=close_rel].to_string();
                flush_plain(&mut plain, &mut tokens);
                tokens.push(InlineToken {
                    kind: InlineKind::Html,
                    raw: raw.clone(),
                    text: raw,
                });
                i += close_rel + 1;
                continue;
            }
        }

        // Plain character.
        let ch = rest.chars().next().expect("non-empty rest");
        plain.push(ch);
        i += ch.len_utf8();
    }
    flush_plain(&mut plain, &mut tokens);
    tokens
}

/// Plain-text rendering of inline Markdown (used for summaries, diff text and
/// labels). It never emits HTML and never loads remote resources; raw HTML is
/// kept visible as literal text and images are placeholders only.
pub fn inline_to_plain(text: &str) -> String {
    let mut out = String::new();
    for token in tokenize_inline(text) {
        match token.kind {
            InlineKind::Text
            | InlineKind::Code
            | InlineKind::Html
            | InlineKind::Bold
            | InlineKind::Italic
            | InlineKind::Strike
            | InlineKind::WikiLink { .. }
            | InlineKind::Link { .. } => out.push_str(&token.text),
            InlineKind::Image { target } => out.push_str(&format!("[图片未自动加载: {target}]")),
            InlineKind::Embed { target } => out.push_str(&format!("[嵌入: {target}]")),
            InlineKind::SoftBreak => out.push(' '),
        }
    }
    out
}

/// Extract the full text of a block identified by a trailing `^block-id`.
///
/// Mirrors the core block-ID rules (id `[A-Za-z0-9-]{1,64}`, trailing on a line
/// or standalone after a block), but returns the whole block content so embeds
/// can display it read-only.
pub fn extract_block_text(body: &str, block_id: &str) -> Option<String> {
    let lines: Vec<&str> = body
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    let mut in_fence = false;
    let mut found: Option<(usize, Option<&str>)> = None;
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some((before, id)) = split_block_id_line(line)
            && id == block_id
        {
            if before.trim().is_empty() {
                found = Some((idx, None));
            } else {
                found = Some((idx, Some(before)));
            }
            break;
        }
    }
    let (id_line, before) = found?;
    let mut lines_out: Vec<String> = Vec::new();
    if let Some(before) = before {
        let mut start = id_line;
        while start > 0 && !lines[start - 1].trim().is_empty() {
            start -= 1;
        }
        for (idx, line) in lines.iter().enumerate().take(id_line + 1).skip(start) {
            if idx == id_line {
                lines_out.push(before.trim_end().to_string());
            } else {
                lines_out.push((*line).to_string());
            }
        }
    } else {
        // Standalone `^id`: attach to the preceding non-empty block.
        let mut line_idx = id_line;
        while line_idx > 0 && lines[line_idx - 1].trim().is_empty() {
            line_idx -= 1;
        }
        if line_idx == 0 {
            return None;
        }
        let end = line_idx - 1;
        let mut s = end;
        while s > 0 && !lines[s - 1].trim().is_empty() {
            s -= 1;
        }
        for line in &lines[s..=end] {
            lines_out.push((*line).to_string());
        }
    }
    let text = lines_out.join("\n");
    let text = text.trim_matches('\n').to_string();
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn split_block_id_line(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_end();
    let marker_start = trimmed.rfind('^')?;
    let candidate = &trimmed[marker_start + 1..];
    if candidate.is_empty()
        || candidate.len() > 64
        || !candidate
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return None;
    }
    if marker_start > 0 {
        let previous = trimmed[..marker_start].chars().next_back()?;
        if !previous.is_whitespace() {
            return None;
        }
    }
    Some((&trimmed[..marker_start], candidate))
}

/// Trailing block ID of a single line, if any (for badges in the editor).
pub fn trailing_block_id(line: &str) -> Option<&str> {
    split_block_id_line(line).map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(body: &str) {
        let doc = Document::parse(body, NewlineStyle::Lf);
        assert_eq!(
            doc.serialize(),
            body,
            "untouched roundtrip failed for {body:?}"
        );
        assert_eq!(doc.original_source(), body);
        assert!(!doc.any_edited());
    }

    #[test]
    fn raw_roundtrip_preserves_every_byte_for_mixed_markdown() {
        let samples = [
            "",
            "\n\n",
            "plain paragraph",
            "plain paragraph\n",
            "# Title\n\nIntro text with **bold** and `code`.\n\n- one\n- two\n\n1. first\n2. second\n\n- [ ] todo\n- [x] done\n",
            "```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n",
            "> quote line\n> second line\n>\n> after blank\n",
            "| a | b |\n| :--- | ---: |\n| 1 | 2 |\n| 3 | 4 |\n",
            "<script>alert('x')</script>\n\nnormal paragraph after raw html\n",
            "<div>\n  <b>raw</b>\n</div>\n",
            "~~~python\nprint('hi')\n~~~\n",
            "before\n\n    indented code line\n    second line\n\nafter\n",
            "![[Some Note]]\n\nText with ![[inline embed]] inside.\n",
            "unclosed fence\n```\nstill code\n",
            "line one  \r\nline two\r\n\r\n- [x] crlf task\r\n",
            "text with trailing spaces   \n   \nnext\n",
            "---\n\n***\n\n___\n",
            "1) paren ordered\n2) second\n",
            "* star list\n+ plus list\n- dash list\n",
            "# Heading with ^block-id\n\nParagraph block. ^para-1\n\n^orphan-block\n",
        ];
        for sample in samples {
            roundtrip(sample);
        }
    }

    #[test]
    fn classifies_block_kinds() {
        let doc = Document::parse(
            "# H1\n\npara\n\n- a\n- b\n\n1. one\n2. two\n\n- [ ] t1\n- [x] t2\n\n```rs\nfn x() {}\n```\n\n> q\n\n| a | b |\n| --- | ---: |\n| 1 | 2 |\n\n<script>x</script>\n\n![[Note]]\n\n---\n",
            NewlineStyle::Lf,
        );
        let kinds: Vec<&'static str> = doc.blocks.iter().map(|b| b.kind.label()).collect();
        assert!(
            matches!(&doc.blocks[0].kind, BlockKind::Heading { level: 1, text } if text == "H1")
        );
        assert!(kinds.contains(&"段落"));
        assert!(kinds.iter().any(|k| k.starts_with("无序列表")));
        assert!(kinds.iter().any(|k| k.starts_with("有序列表")));
        assert!(kinds.iter().any(|k| k.starts_with("任务列表")));
        assert!(kinds.iter().any(|k| k.starts_with("代码块")));
        assert!(kinds.iter().any(|k| k.starts_with("引用")));
        assert!(kinds.iter().any(|k| k.starts_with("表格")));
        assert!(kinds.iter().any(|k| k.starts_with("原始 HTML")));
        assert!(kinds.iter().any(|k| k.starts_with("嵌入")));
        assert!(kinds.contains(&"分隔线"));
    }

    #[test]
    fn untouched_blocks_keep_raw_and_edited_block_is_reserialized() {
        let body = "Intro   with odd   spacing\n\n## Old heading ##\n\n- [ ] keep me\n- [x] done\n\n<script>evil()</script>\n\nTail paragraph.\n";
        let mut doc = Document::parse(body, NewlineStyle::Lf);
        let task_idx = doc
            .blocks
            .iter()
            .position(|b| matches!(b.kind, BlockKind::TaskList { .. }))
            .unwrap();
        if let BlockKind::TaskList { items } = &mut doc.blocks[task_idx].kind {
            items[0].checked = true;
            items.push(TaskItem {
                indent: String::new(),
                checked: false,
                text: "new task".into(),
            });
        }
        doc.blocks[task_idx].edited = true;
        let out = doc.serialize();
        assert!(out.starts_with("Intro   with odd   spacing\n\n## Old heading ##\n\n"));
        assert!(out.contains("- [x] keep me\n- [x] done\n- [ ] new task\n\n"));
        assert!(out.contains("<script>evil()</script>\n\nTail paragraph.\n"));
        assert_eq!(
            doc.blocks[0].serialize(NewlineStyle::Lf),
            "Intro   with odd   spacing\n\n"
        );
        assert_eq!(
            doc.blocks[1].serialize(NewlineStyle::Lf),
            "## Old heading ##\n\n"
        );
    }

    #[test]
    fn task_toggle_serializes_canonical_markers() {
        let body = "- [ ] first\n* [X] second\n+ [ ] third\n";
        let mut doc = Document::parse(body, NewlineStyle::Lf);
        if let BlockKind::TaskList { items } = &mut doc.blocks[0].kind {
            assert!(!items[0].checked);
            assert!(items[1].checked);
        }
        assert!(doc.toggle_task(0, 0));
        assert!(doc.toggle_task(0, 1));
        assert_eq!(doc.serialize(), "- [x] first\n- [ ] second\n- [ ] third\n");
        assert!(!doc.toggle_task(0, 99));
    }

    #[test]
    fn table_parse_and_serialize_preserves_alignment() {
        let body =
            "| Name | Count | Note |\n| :--- | ---: | :---: |\n| a | 1 | x |\n| b | 2 | y |\n";
        let doc = Document::parse(body, NewlineStyle::Lf);
        let table = match &doc.blocks[0].kind {
            BlockKind::Table(t) => t.clone(),
            other => panic!("expected table, got {other:?}"),
        };
        assert_eq!(table.header, vec!["Name", "Count", "Note"]);
        assert_eq!(
            table.alignments,
            vec![ColumnAlign::Left, ColumnAlign::Right, ColumnAlign::Center]
        );
        assert_eq!(table.rows.len(), 2);
        assert_eq!(doc.blocks[0].serialize(NewlineStyle::Lf), body);

        let mut doc2 = Document::parse(body, NewlineStyle::Lf);
        if let BlockKind::Table(t) = &mut doc2.blocks[0].kind {
            t.rows[0][1] = "10".to_string();
            t.add_row();
            t.rows[2][0] = "c".to_string();
            t.add_column();
            t.header[3] = "Extra".to_string();
            t.rows[0][3] = "ok".to_string();
        }
        doc2.blocks[0].edited = true;
        let out = doc2.serialize();
        assert_eq!(
            out,
            "| Name | Count | Note | Extra |\n| :--- | ---: | :---: | --- |\n| a | 10 | x | ok |\n| b | 2 | y |  |\n| c |  |  |  |\n"
        );
        let reparsed = Document::parse(&out, NewlineStyle::Lf);
        match &reparsed.blocks[0].kind {
            BlockKind::Table(t) => {
                assert_eq!(
                    t.alignments,
                    vec![
                        ColumnAlign::Left,
                        ColumnAlign::Right,
                        ColumnAlign::Center,
                        ColumnAlign::Default
                    ]
                );
                assert_eq!(t.rows[0], vec!["a", "10", "x", "ok"]);
            }
            other => panic!("expected table, got {other:?}"),
        }
    }

    #[test]
    fn code_fence_and_quote_edits_serialize() {
        let mut doc = Document::parse(
            "```rust\nlet a = 1;\n```\n\n> old quote\n",
            NewlineStyle::Lf,
        );
        if let BlockKind::CodeFence { code, info, .. } = &mut doc.blocks[0].kind {
            *code = "let a = 2;\nlet b = 3;".to_string();
            *info = "rust".to_string();
        }
        doc.blocks[0].edited = true;
        if let BlockKind::Quote { lines } = &mut doc.blocks[1].kind {
            lines.push("second".to_string());
        }
        doc.blocks[1].edited = true;
        assert_eq!(
            doc.serialize(),
            "```rust\nlet a = 2;\nlet b = 3;\n```\n\n> old quote\n> second\n"
        );
    }

    #[test]
    fn raw_html_is_never_executed_and_plain_text_keeps_it_literal() {
        let tokens = tokenize_inline(
            "hello <script>alert(1)</script> **bold** `x<y>` [ok](https://example.test/a)",
        );
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == InlineKind::Html && t.raw == "<script>")
        );
        let plain = inline_to_plain("hi <img src=x onerror=alert(1)> [link](javascript:alert(1))");
        assert!(
            plain.contains("<img src=x onerror=alert(1)>"),
            "raw html kept literally: {plain}"
        );
        assert!(plain.contains("link"), "link text visible: {plain}");
    }

    #[test]
    fn inline_links_and_embeds_tokenize() {
        let tokens = tokenize_inline(
            "See [docs](notes/a.md#head), [[Other|别名]], ![[Target#^blk]] and ![pic](https://example.test/p.png).",
        );
        assert!(tokens.iter().any(
            |t| matches!(&t.kind, InlineKind::Link { target } if target == "notes/a.md#head")
        ));
        assert!(tokens.iter().any(
            |t| matches!(&t.kind, InlineKind::WikiLink { target, alias: Some(alias) } if target == "Other" && alias == "别名")
        ));
        assert!(
            tokens.iter().any(
                |t| matches!(&t.kind, InlineKind::Embed { target } if target == "Target#^blk")
            )
        );
        assert!(tokens.iter().any(
            |t| matches!(&t.kind, InlineKind::Image { target } if target == "https://example.test/p.png")
        ));
        let plain = inline_to_plain("![pic](https://example.test/p.png)");
        assert!(plain.contains("图片未自动加载"));
    }

    #[test]
    fn block_id_extraction_handles_trailing_and_standalone_ids() {
        let body = "First paragraph line.\nsecond line. ^para-1\n\n## Section ^sec-1\n\n- [ ] task item\n\n^list-9\n\nplain\n";
        assert_eq!(
            extract_block_text(body, "para-1").as_deref(),
            Some("First paragraph line.\nsecond line.")
        );
        assert_eq!(
            extract_block_text(body, "sec-1").as_deref(),
            Some("## Section")
        );
        assert_eq!(
            extract_block_text(body, "list-9").as_deref(),
            Some("- [ ] task item")
        );
        assert_eq!(extract_block_text(body, "missing"), None);
        assert_eq!(trailing_block_id("## Section ^sec-1"), Some("sec-1"));
        assert_eq!(trailing_block_id("no id here"), None);
    }

    #[test]
    fn revert_block_restores_original_text() {
        let mut doc = Document::parse("one   two\n\nthree\n", NewlineStyle::Lf);
        if let BlockKind::Paragraph { text } = &mut doc.blocks[0].kind {
            *text = "changed".to_string();
        }
        doc.blocks[0].edited = true;
        assert_eq!(doc.serialize(), "changed\n\nthree\n");
        doc.revert_block(0);
        assert_eq!(doc.serialize(), "one   two\n\nthree\n");
        assert!(!doc.any_edited());
    }

    #[test]
    fn crlf_edited_block_uses_crlf_newlines() {
        let mut doc = Document::parse("# H\r\n\r\npara one\r\npara two\r\n", NewlineStyle::CrLf);
        if let BlockKind::Paragraph { text } = &mut doc.blocks[1].kind {
            *text = "para one\npara two\npara three".to_string();
        }
        doc.blocks[1].edited = true;
        assert_eq!(
            doc.serialize(),
            "# H\r\n\r\npara one\r\npara two\r\npara three\r\n"
        );
    }

    #[test]
    fn edit_single_heading_then_reparse_stays_stable() {
        let mut doc = Document::parse("# Old\n\nbody\n", NewlineStyle::Lf);
        if let BlockKind::Heading { text, .. } = &mut doc.blocks[0].kind {
            *text = "New".into();
        }
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        assert_eq!(out, "# New\n\nbody\n");
        let reparsed = Document::parse(&out, NewlineStyle::Lf);
        assert_eq!(reparsed.serialize(), out);
    }

    #[test]
    fn edited_code_fence_with_embedded_triple_and_quad_fences_is_not_split() {
        let src = "```rust\nlet old = 1;\n```\n\nAfter paragraph\n";
        let mut doc = Document::parse(src, NewlineStyle::Lf);
        let BlockKind::CodeFence {
            fence,
            fence_len,
            code,
            ..
        } = &mut doc.blocks[0].kind
        else {
            panic!("expected code fence");
        };
        assert_eq!((*fence, *fence_len), ('`', 3));
        *code = "before\n```\n````\n```rust\nstill code\n`````\nafter".into();
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        assert!(
            out.starts_with("``````rust\n"),
            "fence must be longer than the longest embedded run (5): {out:?}"
        );
        assert!(out.contains("\n``````\n\nAfter paragraph\n"), "{out:?}");
        let reparsed = Document::parse(&out, NewlineStyle::Lf);
        assert_eq!(reparsed.blocks.len(), 2, "{out:?}");
        assert_eq!(
            reparsed.blocks[1].kind,
            BlockKind::Paragraph {
                text: "After paragraph".into()
            }
        );
        match &reparsed.blocks[0].kind {
            BlockKind::CodeFence {
                fence,
                fence_len,
                info,
                code,
            } => {
                assert_eq!(*fence, '`');
                assert_eq!(*fence_len, 6);
                assert_eq!(info, "rust");
                assert_eq!(code, "before\n```\n````\n```rust\nstill code\n`````\nafter");
            }
            other => panic!("expected code fence after reparse, got {other:?}"),
        }
        assert_eq!(reparsed.original_source(), out);
        // Untouched source still round-trips byte-identically.
        roundtrip(src);
    }

    #[test]
    fn four_backtick_fence_keeps_length_when_triple_runs_are_inside() {
        let src = "````md\nold\n````\n\ntail\n";
        let mut doc = Document::parse(src, NewlineStyle::Lf);
        let BlockKind::CodeFence {
            fence_len, code, ..
        } = &mut doc.blocks[0].kind
        else {
            panic!("expected code fence");
        };
        assert_eq!(*fence_len, 4);
        *code = "line one\n```rust\nlet x = \"```\";\n```\nline end".into();
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        assert!(out.starts_with("````md\n"), "{out:?}");
        let reparsed = Document::parse(&out, NewlineStyle::Lf);
        assert_eq!(reparsed.blocks.len(), 2);
        match &reparsed.blocks[0].kind {
            BlockKind::CodeFence {
                fence,
                fence_len,
                info,
                code,
            } => {
                assert_eq!(*fence, '`');
                assert_eq!(*fence_len, 4);
                assert_eq!(info, "md");
                assert_eq!(code, "line one\n```rust\nlet x = \"```\";\n```\nline end");
            }
            other => panic!("expected code fence, got {other:?}"),
        }
    }

    #[test]
    fn code_fence_info_conflicts_switch_fence_character_and_stay_parseable() {
        // Backtick fence whose edited info contains a backtick must move to `~`.
        let mut doc = Document::parse("```rust\nx\n```\n", NewlineStyle::Lf);
        if let BlockKind::CodeFence { info, code, .. } = &mut doc.blocks[0].kind {
            *info = "lang`bad".into();
            *code = "nested ``` and ```` runs".into();
        }
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        assert!(out.starts_with("~~~lang`bad\n"), "{out:?}");
        assert!(out.contains("\nnested ``` and ```` runs\n~~~"), "{out:?}");
        let reparsed = Document::parse(&out, NewlineStyle::Lf);
        assert_eq!(reparsed.blocks.len(), 1);
        match &reparsed.blocks[0].kind {
            BlockKind::CodeFence {
                fence,
                fence_len,
                info,
                code,
            } => {
                assert_eq!(*fence, '~');
                assert_eq!(*fence_len, 3);
                assert_eq!(info, "lang`bad");
                assert_eq!(code, "nested ``` and ```` runs");
            }
            other => panic!("expected code fence, got {other:?}"),
        }

        // Tilde fence whose info contains `~` switches to backticks.
        let mut doc = Document::parse("~~~sh\necho hi\n~~~\n", NewlineStyle::Lf);
        if let BlockKind::CodeFence { info, code, .. } = &mut doc.blocks[0].kind {
            *info = "lang~x".into();
            *code = "echo ok".into();
        }
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        assert!(out.starts_with("```lang~x\n"), "{out:?}");
        match &Document::parse(&out, NewlineStyle::Lf).blocks[0].kind {
            BlockKind::CodeFence {
                fence, info, code, ..
            } => {
                assert_eq!(*fence, '`');
                assert_eq!(info, "lang~x");
                assert_eq!(code, "echo ok");
            }
            other => panic!("expected code fence, got {other:?}"),
        }

        // Info containing both characters: backticks are not allowed, so a
        // tilde fence is used; a leading tilde gets a separating space so it
        // is not swallowed into the marker run.
        let mut doc = Document::parse("```txt\nbody\n```\n", NewlineStyle::Lf);
        if let BlockKind::CodeFence { info, .. } = &mut doc.blocks[0].kind {
            *info = "~a`b".into();
        }
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        assert!(out.starts_with("~~~ ~a`b\n"), "{out:?}");
        match &Document::parse(&out, NewlineStyle::Lf).blocks[0].kind {
            BlockKind::CodeFence {
                fence,
                fence_len,
                info,
                code,
                ..
            } => {
                assert_eq!(*fence, '~');
                assert_eq!(*fence_len, 3);
                assert_eq!(info, "~a`b");
                assert_eq!(code, "body");
            }
            other => panic!("expected code fence, got {other:?}"),
        }

        // Empty code with conflicting info still round-trips.
        let mut doc = Document::parse("```\n```\n", NewlineStyle::Lf);
        if let BlockKind::CodeFence { info, .. } = &mut doc.blocks[0].kind {
            *info = "a`b~c".into();
        }
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        let reparsed = Document::parse(&out, NewlineStyle::Lf);
        assert_eq!(reparsed.blocks.len(), 1, "{out:?}");
        match &reparsed.blocks[0].kind {
            BlockKind::CodeFence {
                fence, info, code, ..
            } => {
                assert_eq!(*fence, '~');
                assert_eq!(info, "a`b~c");
                assert_eq!(code, "");
            }
            other => panic!("expected code fence, got {other:?}"),
        }
    }

    #[test]
    fn edited_code_fence_with_conflicting_info_and_embedded_fences_roundtrips_crlf() {
        let src = "```toml\r\nk = 1\r\n```\r\n\r\nAfter\r\n";
        let mut doc = Document::parse(src, NewlineStyle::CrLf);
        if let BlockKind::CodeFence { info, code, .. } = &mut doc.blocks[0].kind {
            *info = "lang`x".into();
            *code = "a = 1\n```\nb = 2\n````\nc = 3".into();
        }
        doc.blocks[0].edited = true;
        let out = doc.serialize();
        assert!(
            !out.replace("\r\n", "").contains('\n'),
            "CRLF document must not emit bare LF: {out:?}"
        );
        assert!(out.contains("~~~lang`x\r\n"), "{out:?}");
        assert!(out.contains("\r\n~~~\r\n\r\nAfter\r\n"), "{out:?}");
        let reparsed = Document::parse(&out, NewlineStyle::CrLf);
        assert_eq!(reparsed.blocks.len(), 2, "{out:?}");
        match &reparsed.blocks[0].kind {
            BlockKind::CodeFence {
                fence,
                fence_len,
                info,
                code,
            } => {
                assert_eq!(*fence, '~');
                assert_eq!(*fence_len, 3);
                assert_eq!(info, "lang`x");
                assert_eq!(code, "a = 1\n```\nb = 2\n````\nc = 3");
            }
            other => panic!("expected code fence, got {other:?}"),
        }
        assert_eq!(
            reparsed.blocks[1].kind,
            BlockKind::Paragraph {
                text: "After".into()
            }
        );
        assert_eq!(reparsed.serialize(), out);
    }
}
