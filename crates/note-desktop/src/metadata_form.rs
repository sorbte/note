//! Metadata / verification / trust form models.
//!
//! Forms never rewrite untouched fields: `build_update` compares the draft
//! against the note's current metadata and only sets the changed fields
//! (with `Patch::Null` for cleared optional dates/ids).

use chrono::{DateTime, NaiveDate, Utc};
use note_core::lease::LeaseSummary;
use note_core::model::{
    Actor, FreshnessStatus, InactiveReason, NoteKind, NoteMetadata, NoteStatus, Patch,
    TrustAssessment, TrustInput, TrustInvalidReason, TrustState, UpdateInput, VerifyInput,
    normalize_list, normalize_tags,
};

pub const DATE_FORMAT: &str = "%Y-%m-%d";
pub const DATE_HINT: &str = "日期格式须为 YYYY-MM-DD，例如 2026-12-31";

/// Strict `YYYY-MM-DD` parser. Empty input means "not set".
pub fn parse_date_input(input: &str, field: &str) -> Result<Option<NaiveDate>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parsed = NaiveDate::parse_from_str(trimmed, DATE_FORMAT)
        .map_err(|_| format!("{field} 日期无效：`{trimmed}`；{DATE_HINT}"))?;
    if parsed.format(DATE_FORMAT).to_string() != trimmed {
        return Err(format!("{field} 日期无效：`{trimmed}`；{DATE_HINT}"));
    }
    Ok(Some(parsed))
}

pub fn format_date(date: Option<NaiveDate>) -> String {
    date.map(|d| d.format(DATE_FORMAT).to_string())
        .unwrap_or_default()
}

/// Split a comma/newline separated tag input, normalizing via core rules.
pub fn split_tags_input(input: &str) -> Vec<String> {
    let raw: Vec<String> = input
        .split([',', '，', '\n', ';', '；'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    normalize_tags(raw)
}

/// Split a one-per-line list input, normalizing via core rules.
pub fn split_lines_input(input: &str) -> Vec<String> {
    let raw: Vec<String> = input
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    normalize_list(raw)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataForm {
    pub title: String,
    pub summary: String,
    pub kind: NoteKind,
    pub status: NoteStatus,
    pub tags: String,
    pub applies_to: String,
    pub sources: String,
    pub review_after: String,
    pub expires_at: String,
    pub superseded_by: String,
}

impl MetadataForm {
    pub fn from_metadata(meta: &NoteMetadata) -> Self {
        Self {
            title: meta.title.clone(),
            summary: meta.summary.clone().unwrap_or_default(),
            kind: meta.kind,
            status: meta.status,
            tags: meta.tags.join(", "),
            applies_to: meta.applies_to.join("\n"),
            sources: meta.sources.join("\n"),
            review_after: format_date(meta.review_after),
            expires_at: format_date(meta.expires_at),
            superseded_by: meta.superseded_by.clone().unwrap_or_default(),
        }
    }

    /// Build an [`UpdateInput`] containing only fields that differ from
    /// `meta` (plus the body if the caller passes a changed body).
    pub fn build_update(
        &self,
        meta: &NoteMetadata,
        body: Option<&str>,
    ) -> Result<UpdateInput, String> {
        let mut input = UpdateInput {
            body: body.map(|b| b.to_string()),
            ..UpdateInput::default()
        };
        let title = self.title.trim();
        if title != meta.title {
            if title.is_empty() {
                return Err("标题不能为空".to_string());
            }
            if title.chars().any(|c| c.is_control()) {
                return Err("标题不能包含控制字符".to_string());
            }
            input.title = Some(title.to_string());
        }
        let summary = self.summary.trim();
        let current_summary = meta.summary.as_deref().unwrap_or("");
        if summary != current_summary {
            input.summary = Some(summary.to_string());
        }
        if self.kind != meta.kind {
            input.kind = Some(self.kind);
        }
        if self.status != meta.status {
            input.status = Some(self.status);
        }
        let tags = split_tags_input(&self.tags);
        if tags != meta.tags {
            input.tags = Some(tags);
        }
        let applies_to = split_lines_input(&self.applies_to);
        if applies_to != meta.applies_to {
            input.applies_to = Some(applies_to);
        }
        let sources = split_lines_input(&self.sources);
        if sources != meta.sources {
            input.sources = Some(sources);
        }
        let review_after = parse_date_input(&self.review_after, "建议复核日期 review_after")?;
        input.review_after = match (review_after, meta.review_after) {
            (None, None) => Patch::Missing,
            (None, Some(_)) => Patch::Null,
            (Some(d), Some(old)) if d == old => Patch::Missing,
            (Some(d), _) => Patch::Value(d),
        };
        let expires_at = parse_date_input(&self.expires_at, "失效日期 expires_at")?;
        input.expires_at = match (expires_at, meta.expires_at) {
            (None, None) => Patch::Missing,
            (None, Some(_)) => Patch::Null,
            (Some(d), Some(old)) if d == old => Patch::Missing,
            (Some(d), _) => Patch::Value(d),
        };
        let superseded_by = self.superseded_by.trim();
        let current_superseded = meta.superseded_by.as_deref().unwrap_or("");
        input.superseded_by = if superseded_by == current_superseded {
            Patch::Missing
        } else if superseded_by.is_empty() {
            Patch::Null
        } else {
            Patch::Value(superseded_by.to_string())
        };
        Ok(input)
    }

    /// True when saving the form would send at least one metadata field.
    pub fn is_dirty(&self, meta: &NoteMetadata) -> bool {
        match self.build_update(meta, None) {
            Ok(input) => !update_is_noop(&input),
            Err(_) => true,
        }
    }
}

/// True when an [`UpdateInput`] would change nothing on the server.
pub fn update_is_noop(input: &UpdateInput) -> bool {
    input.title.is_none()
        && input.body.is_none()
        && input.append.is_none()
        && input.summary.is_none()
        && input.kind.is_none()
        && input.tags.is_none()
        && input.aliases.is_none()
        && input.applies_to.is_none()
        && input.sources.is_none()
        && input.review_after.is_missing()
        && input.expires_at.is_missing()
        && input.status.is_none()
        && input.superseded_by.is_missing()
}

/// Which action the verify form takes for `expires_at`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ExpiresAction {
    /// Do not send `expires_at` (keep as-is). Core rejects verifying an
    /// already-expired note without an explicit new date or clear.
    #[default]
    Keep,
    /// Explicitly clear `expires_at` (`Patch::Null`).
    Clear,
    /// Set a new expiry date.
    Set(String),
}

/// Form state for "标记已核实" (always recorded as a human verification).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifyForm {
    pub basis: String,
    /// `Some(policy)` sends an explicit review policy; `None` lets core use
    /// the vault default policy.
    pub review_policy: Option<note_core::config::ReviewPolicy>,
    /// Non-empty means an explicit absolute review date (mutually exclusive
    /// with an explicit policy).
    pub review_after: String,
    pub expires_action: ExpiresAction,
}

impl VerifyForm {
    pub fn build_input(&self) -> Result<VerifyInput, String> {
        if self.review_policy.is_some() && !self.review_after.trim().is_empty() {
            return Err(
                "复核策略与自定义复核日期只能二选一（或都留空使用 vault 默认策略）".to_string(),
            );
        }
        let review_after = match parse_date_input(&self.review_after, "建议复核日期 review_after")?
        {
            Some(date) => Patch::Value(date),
            None => Patch::Missing,
        };
        let expires_at = match &self.expires_action {
            ExpiresAction::Keep => Patch::Missing,
            ExpiresAction::Clear => Patch::Null,
            ExpiresAction::Set(value) => match parse_date_input(value, "失效日期 expires_at")? {
                Some(date) => Patch::Value(date),
                None => return Err("请填写新的失效日期，或选择“清空 expires_at”".to_string()),
            },
        };
        let basis = self.basis.trim();
        Ok(VerifyInput {
            verification_basis: if basis.is_empty() {
                None
            } else {
                Some(basis.to_string())
            },
            review_policy: self.review_policy,
            review_after,
            expires_at,
        })
    }
}

/// Build a trust review input. Promoting to `trusted` requires a non-empty
/// basis; demoting ignores the basis and never sends one.
pub fn build_trust_input(trusted: bool, basis: &str) -> Result<TrustInput, String> {
    if trusted {
        let basis = basis.trim();
        if basis.is_empty() {
            return Err("提升为可信必须填写评审依据（basis）".to_string());
        }
        Ok(TrustInput {
            trusted: true,
            basis: Some(basis.to_string()),
        })
    } else {
        Ok(TrustInput {
            trusted: false,
            basis: None,
        })
    }
}

// ---------------------------------------------------------------------------
// Display helpers (all human-readable labels used by the UI + tests)
// ---------------------------------------------------------------------------

pub fn freshness_label(status: FreshnessStatus) -> &'static str {
    match status {
        FreshnessStatus::Fresh => "有效（新鲜）",
        FreshnessStatus::ReviewDue => "待复核",
        FreshnessStatus::Unverified => "未核实",
        FreshnessStatus::Expired => "已过期",
        FreshnessStatus::Inactive => "非活跃",
    }
}

pub fn inactive_reason_label(reason: InactiveReason) -> &'static str {
    match reason {
        InactiveReason::Archived => "已归档",
        InactiveReason::Deprecated => "已弃用",
        InactiveReason::Superseded => "已被替代",
    }
}

pub fn freshness_detail(status: FreshnessStatus, reason: Option<InactiveReason>) -> String {
    match reason {
        Some(reason) => format!(
            "{}（{}）",
            freshness_label(status),
            inactive_reason_label(reason)
        ),
        None => freshness_label(status).to_string(),
    }
}

pub fn kind_label(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Knowledge => "知识 knowledge",
        NoteKind::Project => "项目 project",
        NoteKind::Log => "日志 log",
    }
}

pub fn status_label(status: NoteStatus) -> &'static str {
    match status {
        NoteStatus::Active => "active（活跃）",
        NoteStatus::Deprecated => "deprecated（已弃用）",
        NoteStatus::Archived => "archived（已归档）",
    }
}

pub fn actor_label(actor: Actor) -> &'static str {
    match actor {
        Actor::Human => "人工",
        Actor::Ai => "AI",
    }
}

/// Human-readable verification statement. AI verification is *never* shown as
/// human certification.
pub fn verification_label(meta: Option<&NoteMetadata>) -> String {
    let Some(meta) = meta else {
        return "未核实（未纳管笔记，无元数据）".to_string();
    };
    match meta.verified_at {
        Some(date) => {
            let who = match meta.verified_by {
                Some(Actor::Human) => "人工已核实",
                Some(Actor::Ai) => "AI 已核实（AI 自评，不是人工认证）",
                None => "已核实（未注明核实者）",
            };
            format!("{who} · {date}")
        }
        None => "未核实（仅记录声明，系统无法验证真伪）".to_string(),
    }
}

pub fn verification_basis_label(meta: Option<&NoteMetadata>) -> String {
    meta.and_then(|m| m.verification_basis.clone())
        .filter(|b| !b.trim().is_empty())
        .unwrap_or_else(|| "（未填写核实依据）".to_string())
}

pub fn trust_state_label(assessment: &TrustAssessment) -> String {
    if assessment.effective == TrustState::Trusted {
        "有效可信（trusted）".to_string()
    } else if assessment.declared == TrustState::Trusted {
        "未信任：曾声明可信但评审已失效".to_string()
    } else {
        "未信任（untrusted）".to_string()
    }
}

pub fn trust_invalid_label(reason: TrustInvalidReason) -> &'static str {
    match reason {
        TrustInvalidReason::BodyChanged => "正文在评审后发生变化，评审摘要不再匹配，需要重新评审",
        TrustInvalidReason::ReviewFieldsMissing => "信任评审字段不完整，需要重新评审",
    }
}

/// One-line trust review summary: effective/declared, reviewer type, time,
/// basis and invalidation reason. AI review is always labelled as AI.
pub fn trust_summary_lines(assessment: &TrustAssessment) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "有效状态：{}",
        if assessment.effective == TrustState::Trusted {
            "可信 trusted"
        } else {
            "未信任 untrusted"
        }
    ));
    lines.push(format!(
        "声明状态：{}",
        if assessment.declared == TrustState::Trusted {
            "trusted"
        } else {
            "untrusted"
        }
    ));
    match assessment.reviewed_by {
        Some(actor @ Actor::Human) => {
            lines.push(format!("评审者：人工（human，{}）", actor.as_str()))
        }
        Some(actor @ Actor::Ai) => lines.push(format!(
            "评审者：AI（ai，{}）——这是 AI 评审记录，不是人工认证",
            actor.as_str()
        )),
        None => lines.push("评审者：无评审记录".to_string()),
    }
    match assessment.reviewed_at {
        Some(at) => lines.push(format!("评审时间：{}", at.format("%Y-%m-%d %H:%M:%S UTC"))),
        None => lines.push("评审时间：—".to_string()),
    }
    match &assessment.review_basis {
        Some(basis) if !basis.trim().is_empty() => lines.push(format!("评审依据：{basis}")),
        _ => lines.push("评审依据：—".to_string()),
    }
    if let Some(reason) = assessment.invalid_reason {
        lines.push(format!("失效原因：{}", trust_invalid_label(reason)));
    }
    if let Some(digest) = &assessment.body_digest {
        let short: String = digest.chars().take(23).collect();
        lines.push(format!("评审时正文摘要：{short}…"));
    }
    lines
}

/// Lease banner text shown while an AI holds an active task lease.
pub fn lease_banner_text(lease: &LeaseSummary) -> String {
    format!(
        "AI 正在编辑（到期：{} UTC，持有者：{}，fencing #{}）",
        lease.expires_at.format("%Y-%m-%d %H:%M:%S"),
        lease.holder,
        lease.fencing
    )
}

pub fn format_utc(ts: DateTime<Utc>) -> String {
    ts.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

pub fn format_date_opt(date: Option<NaiveDate>) -> String {
    date.map(|d| d.format(DATE_FORMAT).to_string())
        .unwrap_or_else(|| "未设置".to_string())
}

/// Metadata summary lines for the note header/right panel.
pub fn metadata_summary_lines(meta: &NoteMetadata, today: NaiveDate) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("ID：{}", meta.id));
    lines.push(format!("标题：{}", meta.title));
    if let Some(summary) = &meta.summary {
        lines.push(format!("摘要：{summary}"));
    }
    lines.push(format!("kind：{}", kind_label(meta.kind)));
    lines.push(format!("status：{}", status_label(meta.status)));
    lines.push(format!(
        "标签：{}",
        if meta.tags.is_empty() {
            "—".to_string()
        } else {
            meta.tags.join(", ")
        }
    ));
    lines.push(format!(
        "适用范围：{}",
        if meta.applies_to.is_empty() {
            "—".to_string()
        } else {
            meta.applies_to.join("；")
        }
    ));
    lines.push(format!(
        "创建：{}",
        meta.created_at.format("%Y-%m-%d %H:%M UTC")
    ));
    lines.push(format!(
        "更新：{}",
        meta.updated_at.format("%Y-%m-%d %H:%M UTC")
    ));
    lines.push(format!("最后核实：{}", format_date_opt(meta.verified_at)));
    lines.push(format!(
        "建议复核：{}（今天 {today}）",
        format_date_opt(meta.review_after)
    ));
    lines.push(format!("失效日期：{}", format_date_opt(meta.expires_at)));
    lines.push(format!(
        "替代笔记 superseded_by：{}",
        meta.superseded_by.as_deref().unwrap_or("—")
    ));
    if !meta.sources.is_empty() {
        lines.push(format!("来源：{}", meta.sources.join("；")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use note_core::model::{NoteMetadata, TrustAssessment};

    fn sample_meta() -> NoteMetadata {
        let mut meta = NoteMetadata::new(
            "01AAAAAAAAAAAAAAAAAAAAAAAA".to_string(),
            "Original Title".to_string(),
            Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
        );
        meta.summary = Some("old summary".into());
        meta.tags = vec!["alpha".into(), "beta".into()];
        meta.applies_to = vec!["app version 1".into()];
        meta.sources = vec!["doc-a".into()];
        meta.review_after = Some(NaiveDate::from_ymd_opt(2026, 6, 1).unwrap());
        meta.expires_at = Some(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap());
        meta.superseded_by = Some("01BBBBBBBBBBBBBBBBBBBBBBBB".into());
        meta
    }

    #[test]
    fn build_update_only_includes_changed_fields() {
        let meta = sample_meta();
        let mut form = MetadataForm::from_metadata(&meta);
        // Nothing changed -> no-op.
        let input = form.build_update(&meta, None).unwrap();
        assert!(update_is_noop(&input));
        assert!(!form.is_dirty(&meta));

        // Change only the title and status.
        form.title = "  New Title  ".into();
        form.status = NoteStatus::Archived;
        let input = form.build_update(&meta, None).unwrap();
        assert_eq!(input.title.as_deref(), Some("New Title"));
        assert_eq!(input.status, Some(NoteStatus::Archived));
        assert!(input.body.is_none());
        assert!(input.summary.is_none());
        assert!(input.kind.is_none());
        assert!(input.tags.is_none());
        assert!(input.applies_to.is_none());
        assert!(input.sources.is_none());
        assert!(input.review_after.is_missing());
        assert!(input.expires_at.is_missing());
        assert!(input.superseded_by.is_missing());
        assert!(!update_is_noop(&input));
        assert!(form.is_dirty(&meta));

        // Clearing optional fields becomes explicit Patch::Null.
        form.review_after.clear();
        form.expires_at.clear();
        form.superseded_by.clear();
        form.summary.clear();
        let input = form.build_update(&meta, Some("new body")).unwrap();
        assert_eq!(input.review_after, Patch::Null);
        assert_eq!(input.expires_at, Patch::Null);
        assert_eq!(input.superseded_by, Patch::Null);
        assert_eq!(input.summary.as_deref(), Some(""));
        assert_eq!(input.body.as_deref(), Some("new body"));
    }

    #[test]
    fn list_fields_normalize_and_dates_validate() {
        let meta = sample_meta();
        let mut form = MetadataForm::from_metadata(&meta);
        form.tags = "Alpha, gamma，GAMMA\nbeta".into();
        form.applies_to = "app version 1\napp version 2\n\n".into();
        form.sources = "doc-a\ndoc-b".into();
        form.review_after = "2026-07-01".into();
        form.expires_at = "2027-01-15".into();
        form.superseded_by = "01CCCCCCCCCCCCCCCCCCCCCCCC".into();
        let input = form.build_update(&meta, None).unwrap();
        assert_eq!(
            input.tags,
            Some(vec![
                "alpha".to_string(),
                "gamma".to_string(),
                "beta".to_string()
            ])
        );
        assert_eq!(
            input.applies_to,
            Some(vec![
                "app version 1".to_string(),
                "app version 2".to_string()
            ])
        );
        assert_eq!(
            input.sources,
            Some(vec!["doc-a".to_string(), "doc-b".to_string()])
        );
        assert_eq!(
            input.review_after,
            Patch::Value(NaiveDate::from_ymd_opt(2026, 7, 1).unwrap())
        );
        assert_eq!(
            input.expires_at,
            Patch::Value(NaiveDate::from_ymd_opt(2027, 1, 15).unwrap())
        );
        assert_eq!(
            input.superseded_by,
            Patch::Value("01CCCCCCCCCCCCCCCCCCCCCCCC".into())
        );

        form.review_after = "2026-13-40".into();
        let err = form.build_update(&meta, None).unwrap_err();
        assert!(err.contains("review_after"), "{err}");
        form.review_after = "2026-1-1".into();
        assert!(form.build_update(&meta, None).is_err());
        form.review_after = String::new();
        form.title = "   ".into();
        assert!(form.build_update(&meta, None).unwrap_err().contains("标题"));
    }

    #[test]
    fn verify_form_validation_and_patches() {
        let mut form = VerifyForm::default();
        let input = form.build_input().unwrap();
        assert_eq!(input.review_after, Patch::Missing);
        assert_eq!(input.expires_at, Patch::Missing);
        assert!(input.review_policy.is_none());
        assert!(input.verification_basis.is_none());

        form.basis = "  实测通过  ".into();
        form.review_policy = Some(note_core::config::ReviewPolicy::Fast);
        form.expires_action = ExpiresAction::Clear;
        let input = form.build_input().unwrap();
        assert_eq!(input.verification_basis.as_deref(), Some("实测通过"));
        assert_eq!(
            input.review_policy,
            Some(note_core::config::ReviewPolicy::Fast)
        );
        assert_eq!(input.expires_at, Patch::Null);
        assert_eq!(input.review_after, Patch::Missing);

        form.review_after = "2027-01-01".into();
        assert!(
            form.build_input().is_err(),
            "policy and explicit date are mutually exclusive"
        );
        form.review_policy = None;
        form.expires_action = ExpiresAction::Set("2027-02-01".into());
        let input = form.build_input().unwrap();
        assert_eq!(
            input.review_after,
            Patch::Value(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
        );
        assert_eq!(
            input.expires_at,
            Patch::Value(NaiveDate::from_ymd_opt(2027, 2, 1).unwrap())
        );

        form.expires_action = ExpiresAction::Set("bad-date".into());
        assert!(form.build_input().is_err());
    }

    #[test]
    fn trust_input_requires_basis_for_promotion() {
        assert!(build_trust_input(true, "   ").is_err());
        let input = build_trust_input(true, " checked sources ").unwrap();
        assert!(input.trusted);
        assert_eq!(input.basis.as_deref(), Some("checked sources"));
        let demote = build_trust_input(false, "ignored").unwrap();
        assert!(!demote.trusted);
        assert!(demote.basis.is_none());
    }

    #[test]
    fn ai_verification_and_ai_trust_are_never_labelled_human() {
        let mut meta = sample_meta();
        meta.verified_at = Some(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        meta.verified_by = Some(Actor::Ai);
        let label = verification_label(Some(&meta));
        assert!(label.contains("AI 已核实"), "{label}");
        assert!(!label.contains("人工已核实"), "{label}");

        meta.verified_by = Some(Actor::Human);
        let label = verification_label(Some(&meta));
        assert!(label.contains("人工已核实"), "{label}");

        meta.verified_by = None;
        let label = verification_label(Some(&meta));
        assert!(label.contains("未注明核实者"), "{label}");

        let mut assessment = TrustAssessment {
            effective: TrustState::Trusted,
            declared: TrustState::Trusted,
            reviewed_by: Some(Actor::Ai),
            reviewed_at: Some(Utc.with_ymd_and_hms(2026, 12, 10, 8, 0, 0).unwrap()),
            review_basis: Some("AI checked".into()),
            body_digest: Some("blake3:abc".into()),
            invalid_reason: None,
        };
        let lines = trust_summary_lines(&assessment);
        let text = lines.join("\n");
        assert!(text.contains("评审者：AI"), "{text}");
        assert!(text.contains("不是人工认证"), "{text}");
        assert!(text.contains("评审依据：AI checked"), "{text}");
        assert!(trust_state_label(&assessment).contains("可信"));

        assessment.effective = TrustState::Untrusted;
        assessment.invalid_reason = Some(TrustInvalidReason::BodyChanged);
        let text = trust_summary_lines(&assessment).join("\n");
        assert!(text.contains("未信任"), "{text}");
        assert!(text.contains("正文"), "{text}");
        assert!(trust_state_label(&assessment).contains("评审已失效"));
    }

    #[test]
    fn lease_banner_mentions_ai_and_expiry() {
        let lease = LeaseSummary {
            id: "01AAAAAAAAAAAAAAAAAAAAAAAA".into(),
            holder: "mcp-ai".into(),
            fencing: 3,
            acquired_at: Utc.with_ymd_and_hms(2026, 12, 18, 4, 0, 0).unwrap(),
            expires_at: Utc.with_ymd_and_hms(2026, 12, 18, 4, 15, 0).unwrap(),
            ttl_seconds: 900,
        };
        let text = lease_banner_text(&lease);
        assert!(text.starts_with("AI 正在编辑（到期："), "{text}");
        assert!(text.contains("2026-12-18 04:15:00 UTC"), "{text}");
        assert!(text.contains("mcp-ai"), "{text}");
    }
}
