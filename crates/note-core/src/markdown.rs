use serde_yaml_ng::{Mapping, Value};

use crate::error::{CoreError, Result};
use crate::model::{NOTE_SCHEMA, NoteMetadata, normalize_list, normalize_tags};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewlineStyle {
    Lf,
    CrLf,
}

impl NewlineStyle {
    pub fn detect(raw: &str) -> Self {
        match raw.find('\n') {
            Some(index) if index > 0 && raw.as_bytes()[index - 1] == b'\r' => Self::CrLf,
            _ => Self::Lf,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// A managed note: validated frontmatter plus raw Markdown body and preserved
/// unknown frontmatter fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub metadata: NoteMetadata,
    pub body: String,
    pub extra: Mapping,
}

#[derive(Debug, Clone)]
pub struct ParsedDocument {
    pub note: Option<Note>,
    /// Body for a managed note; whole text for an unmanaged file.
    pub body: String,
    pub body_start: usize,
    pub newline: NewlineStyle,
    pub title_fallback: String,
    pub issues: Vec<String>,
    pub raw: String,
}

/// Extract YAML frontmatter and the body without interpreting either as a
/// serialization round-trip. Returns `(yaml, body, body_start)`.
pub fn split_frontmatter(raw: &str) -> Option<(&str, &str, usize)> {
    let content = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let first_newline = content.find('\n')?;
    let first_line = content[..first_newline].trim_end_matches('\r');
    if first_line.trim_end() != "---" {
        return None;
    }
    let mut cursor = first_newline + 1;
    while cursor <= content.len() {
        let line_end = content[cursor..]
            .find('\n')
            .map(|relative| cursor + relative)
            .unwrap_or(content.len());
        let line = content[cursor..line_end].trim_end_matches('\r');
        if line.trim_end() == "---" {
            let yaml = &content[first_newline + 1..cursor];
            let body_start_rel = if line_end < content.len() {
                line_end + 1
            } else {
                content.len()
            };
            let body = &content[body_start_rel..];
            // Adjust for a stripped BOM so callers can slice the original raw
            // string with the returned offset.
            let bom_offset = raw.len().saturating_sub(content.len());
            return Some((yaml, body, body_start_rel + bom_offset));
        }
        if line_end >= content.len() {
            break;
        }
        cursor = line_end + 1;
    }
    None
}

const KNOWN_FIELDS: &[&str] = &[
    "schema",
    "id",
    "title",
    "summary",
    "kind",
    "status",
    "tags",
    "aliases",
    "applies_to",
    "created_at",
    "updated_at",
    "verified_at",
    "verified_by",
    "verification_basis",
    "review_after",
    "expires_at",
    "superseded_by",
    "sources",
    "trust",
    "trust_reviewed_by",
    "trust_reviewed_at",
    "trust_review_basis",
    "trust_body_digest",
    "request_id",
];

fn parse_managed_from_mapping(
    mapping: Mapping,
    _body: String,
) -> std::result::Result<(NoteMetadata, Mapping), String> {
    let mut known = Mapping::new();
    let mut extra = Mapping::new();
    for (key, value) in mapping {
        let Some(name) = key.as_str() else {
            return Err("frontmatter keys must be strings".into());
        };
        if KNOWN_FIELDS.contains(&name) {
            known.insert(key, value);
        } else {
            extra.insert(key, value);
        }
    }
    let mut metadata: NoteMetadata = serde_yaml_ng::from_value(Value::Mapping(known))
        .map_err(|err| format!("invalid frontmatter fields: {err}"))?;
    if metadata.schema != NOTE_SCHEMA {
        return Err(format!(
            "unsupported note schema {}; expected {NOTE_SCHEMA}",
            metadata.schema
        ));
    }
    if metadata.id.parse::<ulid::Ulid>().is_err() {
        return Err("id must be a valid ULID".into());
    }
    if metadata.title.trim().is_empty() {
        return Err("title must not be empty".into());
    }
    metadata.tags = normalize_tags(metadata.tags);
    metadata.aliases = normalize_list(metadata.aliases);
    metadata.applies_to = normalize_list(metadata.applies_to);
    metadata.sources = normalize_list(metadata.sources);
    if metadata
        .trust_review_basis
        .as_deref()
        .is_some_and(|basis| basis.trim().is_empty())
    {
        metadata.trust_review_basis = None;
    }
    Ok((metadata, extra))
}

pub fn parse_document(raw: &str, fallback_stem: &str, raw_bytes: &[u8]) -> ParsedDocument {
    let newline = NewlineStyle::detect(raw);
    let title_fallback = extract_first_h1(raw).unwrap_or_else(|| {
        let stem = fallback_stem.trim();
        if stem.is_empty() {
            "Untitled".to_string()
        } else {
            stem.to_string()
        }
    });
    if let Some((yaml, _body, body_start)) = split_frontmatter(raw) {
        match serde_yaml_ng::from_str::<Value>(yaml) {
            Ok(Value::Mapping(mapping)) => {
                let body = raw[body_start..].to_string();
                match parse_managed_from_mapping(mapping, body.clone()) {
                    Ok((metadata, extra)) => {
                        return ParsedDocument {
                            note: Some(Note {
                                metadata,
                                body,
                                extra,
                            }),
                            body: raw[body_start..].to_string(),
                            body_start,
                            newline,
                            title_fallback,
                            issues: Vec::new(),
                            raw: raw.to_string(),
                        };
                    }
                    Err(issue) => {
                        return ParsedDocument {
                            note: None,
                            body: raw.to_string(),
                            body_start: 0,
                            newline,
                            title_fallback,
                            issues: vec![issue],
                            raw: raw.to_string(),
                        };
                    }
                }
            }
            Ok(_) => {
                return ParsedDocument {
                    note: None,
                    body: raw.to_string(),
                    body_start: 0,
                    newline,
                    title_fallback,
                    issues: vec!["frontmatter must be a YAML mapping".into()],
                    raw: raw.to_string(),
                };
            }
            Err(err) => {
                return ParsedDocument {
                    note: None,
                    body: raw.to_string(),
                    body_start: 0,
                    newline,
                    title_fallback,
                    issues: vec![format!("invalid YAML frontmatter: {err}")],
                    raw: raw.to_string(),
                };
            }
        }
    }
    let issue = if raw.starts_with("---") {
        "frontmatter is missing a closing `---` delimiter".to_string()
    } else {
        "missing YAML frontmatter".to_string()
    };
    let _ = raw_bytes;
    ParsedDocument {
        note: None,
        body: raw.to_string(),
        body_start: 0,
        newline,
        title_fallback,
        issues: vec![issue],
        raw: raw.to_string(),
    }
}

pub fn parse_document_str(raw: &str, fallback_stem: &str) -> ParsedDocument {
    parse_document(raw, fallback_stem, raw.as_bytes())
}

fn extract_first_h1(raw: &str) -> Option<String> {
    let mut in_fence = false;
    for line in raw.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            let title = rest.trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
        }
    }
    None
}

/// Serialize a managed note back to Markdown, keeping the body and unknown
/// frontmatter fields while using the requested line-ending style.
pub fn serialize_note(note: &Note, newline: NewlineStyle) -> Result<String> {
    let value = serde_yaml_ng::to_value(&note.metadata)
        .map_err(|err| CoreError::internal(format!("failed to encode metadata: {err}")))?;
    let mut mapping = match value {
        Value::Mapping(mapping) => mapping,
        _ => return Err(CoreError::internal("metadata did not encode as a mapping")),
    };
    if let Some(request_id) = &note.metadata.request_id {
        mapping.insert(
            Value::String("request_id".into()),
            Value::String(request_id.clone()),
        );
    }
    for (key, value) in &note.extra {
        if let Some(name) = key.as_str()
            && KNOWN_FIELDS.contains(&name)
        {
            continue;
        }
        mapping.insert(key.clone(), value.clone());
    }
    let yaml_value = Value::Mapping(mapping);
    let mut yaml = serde_yaml_ng::to_string(&yaml_value)
        .map_err(|err| CoreError::internal(format!("failed to encode frontmatter: {err}")))?;
    if !yaml.ends_with('\n') {
        yaml.push('\n');
    }
    if newline == NewlineStyle::CrLf {
        yaml = yaml.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    let nl = newline.as_str();
    Ok(format!("---{nl}{yaml}---{nl}{}", note.body))
}

pub fn render_note(
    metadata: &NoteMetadata,
    extra: &Mapping,
    body: &str,
    newline: NewlineStyle,
) -> Result<String> {
    serialize_note(
        &Note {
            metadata: metadata.clone(),
            body: body.to_string(),
            extra: extra.clone(),
        },
        newline,
    )
}
