use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::config::{ReviewPolicy, VaultConfig};

pub const NOTE_SCHEMA: u32 = 1;
pub const REVISION_PREFIX: &str = "blake3:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteKind {
    #[default]
    Knowledge,
    Project,
    Log,
}

impl NoteKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Knowledge => "knowledge",
            Self::Project => "project",
            Self::Log => "log",
        }
    }
}

impl fmt::Display for NoteKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NoteKind {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "knowledge" => Ok(Self::Knowledge),
            "project" => Ok(Self::Project),
            "log" => Ok(Self::Log),
            other => Err(format!(
                "invalid kind `{other}`; expected knowledge, project or log"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteStatus {
    #[default]
    Active,
    Deprecated,
    Archived,
}

impl NoteStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Deprecated => "deprecated",
            Self::Archived => "archived",
        }
    }
}

impl fmt::Display for NoteStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NoteStatus {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "active" => Ok(Self::Active),
            "deprecated" => Ok(Self::Deprecated),
            "archived" => Ok(Self::Archived),
            other => Err(format!(
                "invalid status `{other}`; expected active, deprecated or archived"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Actor {
    Human,
    Ai,
}

impl Actor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Ai => "ai",
        }
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Actor {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "human" => Ok(Self::Human),
            "ai" => Ok(Self::Ai),
            other => Err(format!("invalid actor `{other}`; expected human or ai")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TrustState {
    Trusted,
    #[default]
    Untrusted,
}

impl TrustState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trusted => "trusted",
            Self::Untrusted => "untrusted",
        }
    }
}

impl fmt::Display for TrustState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Three-state field patch: omitted, explicit null, or a concrete value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Patch<T> {
    #[default]
    Missing,
    Null,
    Value(T),
}

impl<T> Patch<T> {
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    pub fn value(self) -> Option<T> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }
}

impl<T> Serialize for Patch<T>
where
    T: Serialize,
{
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Missing | Self::Null => serializer.serialize_none(),
            Self::Value(value) => value.serialize(serializer),
        }
    }
}

impl<'de, T> Deserialize<'de> for Patch<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Option::<T>::deserialize(deserializer)?;
        Ok(match value {
            Some(value) => Self::Value(value),
            None => Self::Null,
        })
    }
}

/// Frontmatter metadata understood by note. Unknown fields are kept separately
/// on `crate::markdown::Note` and never dropped during a note write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteMetadata {
    pub schema: u32,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default)]
    pub kind: NoteKind,
    #[serde(default)]
    pub status: NoteStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applies_to: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_basis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_after: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    #[serde(default)]
    pub trust: TrustState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_reviewed_by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_reviewed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_review_basis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_body_digest: Option<String>,
    /// Internal idempotency marker. Serialized only into frontmatter by the
    /// markdown layer, never into API responses.
    #[serde(default, skip_serializing)]
    pub request_id: Option<String>,
}

impl NoteMetadata {
    pub fn new(id: String, title: String, now: DateTime<Utc>) -> Self {
        Self {
            schema: NOTE_SCHEMA,
            id,
            title,
            summary: None,
            kind: NoteKind::Knowledge,
            status: NoteStatus::Active,
            tags: Vec::new(),
            aliases: Vec::new(),
            applies_to: Vec::new(),
            created_at: now,
            updated_at: now,
            verified_at: None,
            verified_by: None,
            verification_basis: None,
            review_after: None,
            expires_at: None,
            superseded_by: None,
            sources: Vec::new(),
            trust: TrustState::Untrusted,
            trust_reviewed_by: None,
            trust_reviewed_at: None,
            trust_review_basis: None,
            trust_body_digest: None,
            request_id: None,
        }
    }

    pub fn clear_trust_review(&mut self) {
        self.trust = TrustState::Untrusted;
        self.trust_reviewed_by = None;
        self.trust_reviewed_at = None;
        self.trust_review_basis = None;
        self.trust_body_digest = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct CreateInput {
    pub title: String,
    pub body: String,
    pub summary: Option<String>,
    pub kind: Option<NoteKind>,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub applies_to: Vec<String>,
    pub sources: Vec<String>,
    pub verified: bool,
    pub verification_basis: Option<String>,
    pub review_policy: Option<ReviewPolicy>,
    pub review_after: Option<NaiveDate>,
    pub expires_at: Option<NaiveDate>,
    pub idempotency_key: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UpdateInput {
    pub title: Option<String>,
    pub body: Option<String>,
    pub append: Option<String>,
    pub summary: Option<String>,
    pub kind: Option<NoteKind>,
    pub tags: Option<Vec<String>>,
    pub aliases: Option<Vec<String>>,
    pub applies_to: Option<Vec<String>>,
    pub sources: Option<Vec<String>>,
    pub review_after: Patch<NaiveDate>,
    pub expires_at: Patch<NaiveDate>,
    pub status: Option<NoteStatus>,
    pub superseded_by: Patch<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VerifyInput {
    pub verification_basis: Option<String>,
    pub review_policy: Option<ReviewPolicy>,
    pub review_after: Patch<NaiveDate>,
    pub expires_at: Patch<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct TrustInput {
    pub trusted: bool,
    pub basis: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MoveInput {
    pub id: String,
    pub expected_revision: String,
    pub new_path: String,
    pub update_backlinks: bool,
}

impl Default for MoveInput {
    fn default() -> Self {
        Self {
            id: String::new(),
            expected_revision: String::new(),
            new_path: String::new(),
            update_backlinks: true,
        }
    }
}

/// How a write enters the system. MCP writes are AI writes subject to leases;
/// CLI/GUI writes are human writes and invalidate a lease on success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteContext {
    pub actor: Actor,
    pub lease_token: Option<String>,
    pub enforce_lease: bool,
}

impl WriteContext {
    pub fn human() -> Self {
        Self {
            actor: Actor::Human,
            lease_token: None,
            enforce_lease: false,
        }
    }

    pub fn ai(lease_token: Option<String>) -> Self {
        Self {
            actor: Actor::Ai,
            lease_token,
            enforce_lease: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreshnessStatus {
    Fresh,
    ReviewDue,
    Unverified,
    Expired,
    Inactive,
}

impl FreshnessStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::ReviewDue => "review_due",
            Self::Unverified => "unverified",
            Self::Expired => "expired",
            Self::Inactive => "inactive",
        }
    }
}

impl fmt::Display for FreshnessStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InactiveReason {
    Archived,
    Deprecated,
    Superseded,
}

impl InactiveReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Archived => "archived",
            Self::Deprecated => "deprecated",
            Self::Superseded => "superseded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreshnessInfo {
    pub status: FreshnessStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inactive_reason: Option<InactiveReason>,
    pub today: NaiveDate,
}

/// Pure freshness calculation. Nothing here is persisted.
pub fn evaluate_freshness(meta: &NoteMetadata, today: NaiveDate) -> FreshnessInfo {
    let inactive_reason = match meta.status {
        NoteStatus::Archived => Some(InactiveReason::Archived),
        NoteStatus::Deprecated => Some(InactiveReason::Deprecated),
        NoteStatus::Active if meta.superseded_by.is_some() => Some(InactiveReason::Superseded),
        NoteStatus::Active => None,
    };
    if let Some(reason) = inactive_reason {
        return FreshnessInfo {
            status: FreshnessStatus::Inactive,
            inactive_reason: Some(reason),
            today,
        };
    }
    if let Some(expires_at) = meta.expires_at
        && today > expires_at
    {
        return FreshnessInfo {
            status: FreshnessStatus::Expired,
            inactive_reason: None,
            today,
        };
    }
    if meta.verified_at.is_none() {
        return FreshnessInfo {
            status: FreshnessStatus::Unverified,
            inactive_reason: None,
            today,
        };
    }
    if let Some(review_after) = meta.review_after
        && today >= review_after
    {
        return FreshnessInfo {
            status: FreshnessStatus::ReviewDue,
            inactive_reason: None,
            today,
        };
    }
    FreshnessInfo {
        status: FreshnessStatus::Fresh,
        inactive_reason: None,
        today,
    }
}

pub fn body_digest(body: &str) -> String {
    format!(
        "{REVISION_PREFIX}{}",
        blake3::hash(body.as_bytes()).to_hex()
    )
}

pub fn revision_of(bytes: &[u8]) -> String {
    format!("{REVISION_PREFIX}{}", blake3::hash(bytes).to_hex())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustAssessment {
    /// Effective trust after checking the body digest.
    pub effective: TrustState,
    /// Trust value declared in frontmatter.
    pub declared: TrustState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_basis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalid_reason: Option<TrustInvalidReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustInvalidReason {
    ReviewFieldsMissing,
    BodyChanged,
}

pub fn assess_trust(meta: &NoteMetadata, body: &str) -> TrustAssessment {
    let current_digest = body_digest(body);
    let mut assessment = TrustAssessment {
        effective: TrustState::Untrusted,
        declared: meta.trust,
        reviewed_by: meta.trust_reviewed_by,
        reviewed_at: meta.trust_reviewed_at,
        review_basis: meta.trust_review_basis.clone(),
        body_digest: meta.trust_body_digest.clone(),
        invalid_reason: None,
    };
    if meta.trust != TrustState::Trusted {
        return assessment;
    }
    let fields_complete = meta.trust_reviewed_by.is_some()
        && meta.trust_reviewed_at.is_some()
        && meta
            .trust_review_basis
            .as_ref()
            .is_some_and(|basis| !basis.trim().is_empty())
        && meta.trust_body_digest.is_some();
    if !fields_complete {
        assessment.invalid_reason = Some(TrustInvalidReason::ReviewFieldsMissing);
        return assessment;
    }
    if meta.trust_body_digest.as_deref() != Some(current_digest.as_str()) {
        assessment.invalid_reason = Some(TrustInvalidReason::BodyChanged);
        return assessment;
    }
    assessment.effective = TrustState::Trusted;
    assessment
}

pub fn normalize_tags(tags: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut result = Vec::new();
    for tag in tags {
        let normalized = tag.trim().to_lowercase();
        if !normalized.is_empty() && !result.contains(&normalized) {
            result.push(normalized);
        }
    }
    result
}

pub fn normalize_list(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut result = Vec::new();
    for value in values {
        let trimmed = value.trim().to_string();
        if !trimmed.is_empty() && !result.contains(&trimmed) {
            result.push(trimmed);
        }
    }
    result
}

/// Compute a `review_after` date from explicit inputs or the vault default.
pub fn compute_review_after(
    config: &VaultConfig,
    today: NaiveDate,
    review_policy: Option<ReviewPolicy>,
    review_after: &Patch<NaiveDate>,
) -> crate::Result<Option<NaiveDate>> {
    if review_policy.is_some() && !review_after.is_missing() {
        return Err(crate::CoreError::invalid_input(
            "review_policy and review_after are mutually exclusive",
        ));
    }
    match review_after {
        Patch::Value(date) => Ok(Some(*date)),
        Patch::Null => Ok(None),
        Patch::Missing => {
            let policy = review_policy.unwrap_or(config.default_review_policy);
            Ok(config
                .review_days_for(policy)
                .map(|days| today + chrono::Duration::days(days)))
        }
    }
}

pub fn validate_title(title: &str) -> crate::Result<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(crate::CoreError::invalid_input("title must not be empty"));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(crate::CoreError::invalid_input(
            "title must not contain control characters",
        ));
    }
    Ok(trimmed.to_string())
}
