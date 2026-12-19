//! Note list, search, filters, sorting and the review ("待处理/评审") view.
//!
//! All data comes from `note-core` public APIs: `search` for full-text queries,
//! `graph` + `read_by_path` for listing, and `doctor::run_doctor` for review
//! findings. The GUI never reads note files or index internals directly.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use note_core::doctor::{DoctorReport, run_doctor};
use note_core::lease::{LeaseSummary, all_active_summaries};
use note_core::links::LinkGraph;
use note_core::model::{
    Actor, FreshnessStatus, InactiveReason, NoteKind, NoteStatus, TrustAssessment, TrustState,
    normalize_tags,
};
use note_core::search::{SearchHit, SearchInput};
use note_core::service::{NoteService, ReadResult};

use crate::session::{fallback_title_from_path, format_core_error};

pub const SEARCH_LIMIT: usize = 2000;

#[derive(Debug, Clone, PartialEq)]
pub struct NoteListItem {
    pub path: String,
    pub id: Option<String>,
    pub title: String,
    pub summary: Option<String>,
    pub snippet: String,
    pub kind: Option<NoteKind>,
    pub status: Option<NoteStatus>,
    pub tags: Vec<String>,
    pub applies_to: Vec<String>,
    pub freshness: FreshnessStatus,
    pub inactive_reason: Option<InactiveReason>,
    pub trust: TrustAssessment,
    pub verified_at: Option<NaiveDate>,
    pub verified_by: Option<Actor>,
    pub verification_basis: Option<String>,
    pub review_after: Option<NaiveDate>,
    pub expires_at: Option<NaiveDate>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub revision: Option<String>,
    pub unmanaged: bool,
    pub lease: Option<LeaseSummary>,
    pub warnings: Vec<String>,
    pub score: Option<f32>,
}

fn untrusted_assessment() -> TrustAssessment {
    TrustAssessment {
        effective: TrustState::Untrusted,
        declared: TrustState::Untrusted,
        reviewed_by: None,
        reviewed_at: None,
        review_basis: None,
        body_digest: None,
        invalid_reason: None,
    }
}

impl NoteListItem {
    pub fn from_read(
        read: &ReadResult,
        fallback_title: &str,
        snippet: &str,
        score: Option<f32>,
    ) -> Self {
        let meta = read.metadata.as_ref();
        Self {
            path: read.path.clone(),
            id: read.id.clone(),
            title: meta
                .map(|m| m.title.clone())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| fallback_title.to_string()),
            summary: meta.and_then(|m| m.summary.clone()),
            snippet: snippet.to_string(),
            kind: meta.map(|m| m.kind),
            status: meta.map(|m| m.status),
            tags: meta.map(|m| m.tags.clone()).unwrap_or_default(),
            applies_to: meta.map(|m| m.applies_to.clone()).unwrap_or_default(),
            freshness: read.freshness,
            inactive_reason: read.inactive_reason,
            trust: read.trust.clone(),
            verified_at: meta.and_then(|m| m.verified_at),
            verified_by: read.verified_by,
            verification_basis: meta.and_then(|m| m.verification_basis.clone()),
            review_after: meta.and_then(|m| m.review_after),
            expires_at: meta.and_then(|m| m.expires_at),
            created_at: meta.map(|m| m.created_at),
            updated_at: meta.map(|m| m.updated_at),
            revision: Some(read.revision.clone()),
            unmanaged: read.unmanaged,
            lease: read.lease.clone(),
            warnings: read.warnings.clone(),
            score,
        }
    }

    /// Project a core search hit without any extra file I/O. The hit already
    /// carries the source-derived metadata, trust, freshness and revision that
    /// the search revalidation step read.
    pub fn from_hit(hit: &SearchHit) -> Self {
        Self {
            path: hit.path.clone(),
            id: hit.id.clone(),
            title: hit.title.clone(),
            summary: hit.summary.clone(),
            snippet: hit.snippet.clone(),
            kind: hit.kind,
            status: hit.status,
            tags: hit.tags.clone(),
            applies_to: hit.applies_to.clone(),
            freshness: hit.freshness,
            inactive_reason: hit.inactive_reason,
            trust: hit.trust.clone(),
            verified_at: hit.verified_at,
            verified_by: hit.verified_by,
            verification_basis: hit.verification_basis.clone(),
            review_after: hit.review_after,
            expires_at: hit.expires_at,
            created_at: hit.created_at,
            updated_at: hit.updated_at,
            revision: hit.revision.clone(),
            unmanaged: hit.unmanaged,
            lease: None,
            warnings: hit.read_warnings.clone(),
            score: Some(hit.score),
        }
    }

    /// Minimal item for a graph node whose file could not be read.
    pub fn from_unreadable_node(path: &str, id: Option<String>, title: &str) -> Self {
        Self {
            path: path.to_string(),
            id,
            title: title.to_string(),
            summary: None,
            snippet: String::new(),
            kind: None,
            status: None,
            tags: Vec::new(),
            applies_to: Vec::new(),
            freshness: FreshnessStatus::Unverified,
            inactive_reason: None,
            trust: untrusted_assessment(),
            verified_at: None,
            verified_by: None,
            verification_basis: None,
            review_after: None,
            expires_at: None,
            created_at: None,
            updated_at: None,
            revision: None,
            unmanaged: true,
            lease: None,
            warnings: vec!["无法读取笔记源文件".to_string()],
            score: None,
        }
    }

    pub fn is_trusted(&self) -> bool {
        self.trust.effective == TrustState::Trusted
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    Any,
    Active,
    Deprecated,
    Archived,
}

impl StatusFilter {
    pub const ALL: [StatusFilter; 4] = [
        StatusFilter::Any,
        StatusFilter::Active,
        StatusFilter::Deprecated,
        StatusFilter::Archived,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "全部状态",
            Self::Active => "active",
            Self::Deprecated => "deprecated",
            Self::Archived => "archived（已归档）",
        }
    }

    pub fn matches(self, status: Option<NoteStatus>) -> bool {
        match self {
            Self::Any => true,
            Self::Active => status == Some(NoteStatus::Active),
            Self::Deprecated => status == Some(NoteStatus::Deprecated),
            Self::Archived => status == Some(NoteStatus::Archived),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FreshnessFilter {
    #[default]
    Any,
    Fresh,
    ReviewDue,
    Unverified,
    Expired,
    Inactive,
}

impl FreshnessFilter {
    pub const ALL: [FreshnessFilter; 6] = [
        FreshnessFilter::Any,
        FreshnessFilter::Fresh,
        FreshnessFilter::ReviewDue,
        FreshnessFilter::Unverified,
        FreshnessFilter::Expired,
        FreshnessFilter::Inactive,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "全部时效",
            Self::Fresh => "有效（fresh）",
            Self::ReviewDue => "待复核（review_due）",
            Self::Unverified => "未核实（unverified）",
            Self::Expired => "已过期（expired）",
            Self::Inactive => "非活跃（inactive）",
        }
    }

    pub fn matches(self, freshness: FreshnessStatus) -> bool {
        match self {
            Self::Any => true,
            Self::Fresh => freshness == FreshnessStatus::Fresh,
            Self::ReviewDue => freshness == FreshnessStatus::ReviewDue,
            Self::Unverified => freshness == FreshnessStatus::Unverified,
            Self::Expired => freshness == FreshnessStatus::Expired,
            Self::Inactive => freshness == FreshnessStatus::Inactive,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrustFilter {
    #[default]
    TrustedOnly,
    UntrustedOnly,
    All,
}

impl TrustFilter {
    pub const ALL: [TrustFilter; 3] = [
        TrustFilter::TrustedOnly,
        TrustFilter::UntrustedOnly,
        TrustFilter::All,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TrustedOnly => "仅有效可信",
            Self::UntrustedOnly => "仅未信任 / 信任失效",
            Self::All => "可信与未信任全部",
        }
    }

    pub fn matches(self, assessment: &TrustAssessment) -> bool {
        match self {
            Self::TrustedOnly => assessment.effective == TrustState::Trusted,
            Self::UntrustedOnly => assessment.effective != TrustState::Trusted,
            Self::All => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    UpdatedDesc,
    CreatedDesc,
    TitleAsc,
    Relevance,
}

impl SortKey {
    pub const ALL: [SortKey; 4] = [
        SortKey::UpdatedDesc,
        SortKey::CreatedDesc,
        SortKey::TitleAsc,
        SortKey::Relevance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::UpdatedDesc => "按更新时间（新→旧）",
            Self::CreatedDesc => "按创建时间（新→旧）",
            Self::TitleAsc => "按标题（A→Z）",
            Self::Relevance => "按相关度（搜索时）",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListQuery {
    pub text: String,
    pub tags: Vec<String>,
    pub kind: Option<NoteKind>,
    pub status: StatusFilter,
    pub freshness: FreshnessFilter,
    pub trust: TrustFilter,
    /// Explicit review mode: includes untrusted, expired and inactive notes and
    /// shows a warning banner. When false the default view never mixes in
    /// untrusted/expired/inactive notes.
    pub review_mode: bool,
    pub sort: SortKey,
}

impl Default for ListQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            tags: Vec::new(),
            kind: None,
            status: StatusFilter::Any,
            freshness: FreshnessFilter::Any,
            trust: TrustFilter::TrustedOnly,
            review_mode: false,
            sort: SortKey::UpdatedDesc,
        }
    }
}

impl ListQuery {
    pub fn normalized_tags(&self) -> Vec<String> {
        normalize_tags(self.tags.clone())
    }
}

fn sort_items(items: &mut [NoteListItem], sort: SortKey, relevance: Option<&[String]>) {
    let effective = if sort == SortKey::Relevance && relevance.is_none() {
        SortKey::UpdatedDesc
    } else {
        sort
    };
    match effective {
        SortKey::UpdatedDesc => items.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.path.cmp(&b.path))
        }),
        SortKey::CreatedDesc => items.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| a.path.cmp(&b.path))
        }),
        SortKey::TitleAsc => items.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| a.path.cmp(&b.path))
        }),
        SortKey::Relevance => {
            let order = relevance.unwrap_or(&[]);
            let mut positions: HashMap<&str, usize> = HashMap::with_capacity(order.len());
            for (index, path) in order.iter().enumerate() {
                positions.entry(path.as_str()).or_insert(index);
            }
            items.sort_by(|a, b| {
                let ia = positions
                    .get(a.path.as_str())
                    .copied()
                    .unwrap_or(usize::MAX);
                let ib = positions
                    .get(b.path.as_str())
                    .copied()
                    .unwrap_or(usize::MAX);
                ia.cmp(&ib)
                    .then_with(|| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)))
                    .then_with(|| a.path.cmp(&b.path))
            });
        }
    }
}

/// Filter and sort already-loaded note items. This is a pure function so the
/// review/default scope rules are directly unit-tested.
pub fn filter_and_sort(
    items: Vec<NoteListItem>,
    query: &ListQuery,
    relevance: Option<&[String]>,
) -> Vec<NoteListItem> {
    let required_tags = query.normalized_tags();
    let mut out: Vec<NoteListItem> = items
        .into_iter()
        .filter(|item| {
            if !query.review_mode {
                // Default view: never mix in untrusted, expired or inactive notes.
                if item.trust.effective != TrustState::Trusted {
                    return false;
                }
                if matches!(
                    item.freshness,
                    FreshnessStatus::Expired | FreshnessStatus::Inactive
                ) {
                    return false;
                }
            }
            if !query.trust.matches(&item.trust) {
                return false;
            }
            if !required_tags
                .iter()
                .all(|tag| item.tags.iter().any(|t| t == tag))
            {
                return false;
            }
            if let Some(kind) = query.kind
                && item.kind != Some(kind)
            {
                return false;
            }
            if !query.status.matches(item.status) {
                return false;
            }
            if !query.freshness.matches(item.freshness) {
                return false;
            }
            true
        })
        .collect();
    sort_items(&mut out, query.sort, relevance);
    out
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OmittedCounts {
    pub expired: usize,
    pub inactive: usize,
    pub untrusted: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ListPage {
    pub items: Vec<NoteListItem>,
    pub total_before_filter: usize,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub omitted: OmittedCounts,
}

#[derive(Debug, Clone, Default)]
pub struct AllItems {
    pub items: Vec<NoteListItem>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

/// Collect every note in the vault (including untrusted/expired/inactive) by
/// combining the derived graph node list with `read_by_path` for metadata.
pub fn collect_all_items(note: &NoteService) -> AllItems {
    match note.graph() {
        Ok(graph) => collect_all_items_with_graph(note, &graph),
        Err(err) => AllItems {
            items: Vec::new(),
            warnings: Vec::new(),
            error: Some(format_core_error(&err)),
        },
    }
}

/// Collect the full list against a graph the caller already reconciled, so a
/// combined refresh does not scan the vault once for the graph and again for
/// the list.
pub fn collect_all_items_with_graph(note: &NoteService, graph: &LinkGraph) -> AllItems {
    let mut items = Vec::with_capacity(graph.nodes.len());
    let mut warnings = Vec::new();
    for node in &graph.nodes {
        match note.read_by_path(&node.path) {
            Ok(read) => items.push(NoteListItem::from_read(&read, &node.title, "", None)),
            Err(err) => {
                warnings.push(format!(
                    "读取 {} 失败：{}",
                    node.path,
                    format_core_error(&err)
                ));
                items.push(NoteListItem::from_unreadable_node(
                    &node.path,
                    node.id.clone(),
                    &node.title,
                ));
            }
        }
    }
    AllItems {
        items,
        warnings,
        error: None,
    }
}

/// Full-text search via `NoteService::search`. Core revalidates every returned
/// hit against its Markdown source, so the desktop projection can reuse the
/// hit directly instead of re-reading each file a second time.
pub fn search_notes(
    note: &NoteService,
    query: &ListQuery,
) -> Result<(Vec<NoteListItem>, OmittedCounts, Vec<String>), String> {
    let input = SearchInput {
        query: query.text.trim().to_string(),
        tags: query.normalized_tags(),
        kind: query.kind,
        include_expired: query.review_mode,
        include_inactive: query.review_mode,
        include_untrusted: query.review_mode,
        limit: SEARCH_LIMIT,
    };
    let output = note.search(&input).map_err(|err| format_core_error(&err))?;
    // One lease-directory scan preserves the previous per-item lease summary
    // without re-reading every note, and tolerates unreadable lease state the
    // same way the old per-hit `read_by_path` path did.
    let leases: HashMap<String, LeaseSummary> = all_active_summaries(&note.vault_root, note.now())
        .unwrap_or_default()
        .into_iter()
        .map(|lease| (lease.id.clone(), lease))
        .collect();
    let items: Vec<NoteListItem> = output
        .results
        .iter()
        .map(|hit| {
            let mut item = NoteListItem::from_hit(hit);
            if let Some(id) = item.id.as_deref() {
                item.lease = leases.get(id).cloned();
            }
            item
        })
        .collect();
    let omitted = OmittedCounts {
        expired: output.omitted_expired,
        inactive: output.omitted_inactive,
        untrusted: output.omitted_untrusted,
    };
    Ok((items, omitted, output.warnings))
}

/// Produce the visible note list for the current query.
pub fn list_notes(note: &NoteService, query: &ListQuery) -> ListPage {
    if !query.text.trim().is_empty() {
        match search_notes(note, query) {
            Ok((items, omitted, warnings)) => {
                let total = items.len();
                let relevance: Vec<String> = items.iter().map(|i| i.path.clone()).collect();
                let items = filter_and_sort(items, query, Some(&relevance));
                ListPage {
                    items,
                    total_before_filter: total,
                    error: None,
                    warnings,
                    omitted,
                }
            }
            Err(err) => ListPage {
                error: Some(err),
                ..ListPage::default()
            },
        }
    } else {
        let all = collect_all_items(note);
        if let Some(error) = all.error {
            return ListPage {
                error: Some(error),
                ..ListPage::default()
            };
        }
        let total = all.items.len();
        let items = filter_and_sort(all.items, query, None);
        ListPage {
            items,
            total_before_filter: total,
            error: None,
            warnings: all.warnings,
            omitted: OmittedCounts::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Review / pending view
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReviewCategory {
    ReviewDue,
    Expired,
    Unverified,
    Untrusted,
    Inactive,
    Unmanaged,
    DuplicateId,
    BrokenLink,
    Ambiguous,
    DuplicateBlockId,
    EmbedCycle,
    IndexIssue,
    Other,
}

impl ReviewCategory {
    pub const ALL: [ReviewCategory; 13] = [
        ReviewCategory::ReviewDue,
        ReviewCategory::Expired,
        ReviewCategory::Unverified,
        ReviewCategory::Untrusted,
        ReviewCategory::Inactive,
        ReviewCategory::Unmanaged,
        ReviewCategory::DuplicateId,
        ReviewCategory::BrokenLink,
        ReviewCategory::Ambiguous,
        ReviewCategory::DuplicateBlockId,
        ReviewCategory::EmbedCycle,
        ReviewCategory::IndexIssue,
        ReviewCategory::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ReviewDue => "待复核",
            Self::Expired => "已过期",
            Self::Unverified => "未核实",
            Self::Untrusted => "未信任 / 信任失效",
            Self::Inactive => "非活跃（归档/弃用/被替代）",
            Self::Unmanaged => "解析异常 / 未纳管",
            Self::DuplicateId => "重复 ID",
            Self::BrokenLink => "断链 / 缺失引用",
            Self::Ambiguous => "歧义链接",
            Self::DuplicateBlockId => "重复块 ID",
            Self::EmbedCycle => "嵌入环",
            Self::IndexIssue => "索引异常",
            Self::Other => "其他（附件/替代关系/租约等）",
        }
    }

    pub fn is_link_structure(self) -> bool {
        matches!(
            self,
            Self::BrokenLink | Self::Ambiguous | Self::DuplicateBlockId | Self::EmbedCycle
        )
    }

    fn rank(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(99)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewItem {
    pub category: ReviewCategory,
    pub title: String,
    pub detail: String,
    /// Vault-relative path to open when clicked (None for vault-wide issues).
    pub path: Option<String>,
    pub note_id: Option<String>,
}

/// Filter for the review view. `LinkStructure` groups broken links, ambiguous
/// links, duplicate block IDs and embed cycles (the "link structure" patrol
/// scope).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewFilter {
    #[default]
    All,
    Category(ReviewCategory),
    LinkStructure,
}

impl ReviewFilter {
    pub fn matches(self, category: ReviewCategory) -> bool {
        match self {
            Self::All => true,
            Self::Category(c) => c == category,
            Self::LinkStructure => category.is_link_structure(),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::All => "全部".to_string(),
            Self::Category(c) => c.label().to_string(),
            Self::LinkStructure => "断链/歧义/块/嵌入环".to_string(),
        }
    }
}

/// Local mirror of runtime `NavigationTarget` so this module stays independent
/// of the runtime crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewNavTarget {
    ReviewDue,
    Expired,
    BrokenLink,
    IndexIssue,
    Other,
}

/// Map a notification's navigation target to the review filter it should open.
pub fn review_filter_for_target(target: ReviewNavTarget) -> ReviewFilter {
    match target {
        ReviewNavTarget::ReviewDue => ReviewFilter::Category(ReviewCategory::ReviewDue),
        ReviewNavTarget::Expired => ReviewFilter::Category(ReviewCategory::Expired),
        ReviewNavTarget::BrokenLink => ReviewFilter::LinkStructure,
        ReviewNavTarget::IndexIssue => ReviewFilter::Category(ReviewCategory::IndexIssue),
        ReviewNavTarget::Other => ReviewFilter::All,
    }
}

fn path_item(
    items: &mut Vec<ReviewItem>,
    category: ReviewCategory,
    path: &str,
    detail: String,
    nodes_by_path: &HashMap<&str, &note_core::links::GraphNode>,
) {
    let node = nodes_by_path.get(path).copied();
    let title = node
        .map(|n| n.title.clone())
        .unwrap_or_else(|| fallback_title_from_path(path));
    items.push(ReviewItem {
        category,
        title,
        detail,
        path: Some(path.to_string()),
        note_id: node.and_then(|n| n.id.clone()),
    });
}

/// Build review items from a doctor report and the derived link graph.
pub fn build_review_items(report: &DoctorReport, graph: &LinkGraph) -> Vec<ReviewItem> {
    let mut items: Vec<ReviewItem> = Vec::new();
    let nodes_by_path: HashMap<&str, &note_core::links::GraphNode> = graph
        .nodes
        .iter()
        .map(|node| (node.path.as_str(), node))
        .collect();
    let mut first_node_by_id: HashMap<&str, &note_core::links::GraphNode> = HashMap::new();
    for node in &graph.nodes {
        if let Some(id) = node.id.as_deref() {
            first_node_by_id.entry(id).or_insert(node);
        }
    }
    let today = report.today;
    for path in &report.review_due_paths {
        path_item(
            &mut items,
            ReviewCategory::ReviewDue,
            path,
            format!("已到建议复核日期（review_after 已到，今天 {today}），请重新核实"),
            &nodes_by_path,
        );
    }
    for path in &report.expired_paths {
        path_item(
            &mut items,
            ReviewCategory::Expired,
            path,
            format!(
                "已超过 expires_at（今天 {today}），不应再作为当前事实使用；核实需给出未来失效日期或显式清空"
            ),
            &nodes_by_path,
        );
    }
    for path in &report.unverified_paths {
        path_item(
            &mut items,
            ReviewCategory::Unverified,
            path,
            "没有核实声明（verified_at 为空）；使用前请核实".to_string(),
            &nodes_by_path,
        );
    }
    for path in &report.untrusted_paths {
        path_item(
            &mut items,
            ReviewCategory::Untrusted,
            path,
            "未信任（trust 未评审或仍为 untrusted）；默认列表与默认搜索不返回".to_string(),
            &nodes_by_path,
        );
    }
    for path in &report.trust_invalidated_paths {
        path_item(
            &mut items,
            ReviewCategory::Untrusted,
            path,
            "曾声明可信但评审已失效：正文在评审后变化或评审字段不完整，需要重新评审".to_string(),
            &nodes_by_path,
        );
    }
    for path in &report.inactive_paths {
        path_item(
            &mut items,
            ReviewCategory::Inactive,
            path,
            "非活跃（已归档 / 已弃用 / 已被替代）；默认搜索不返回，可保留作历史参考".to_string(),
            &nodes_by_path,
        );
    }
    for issue in &report.issues {
        let category = match issue.kind.as_str() {
            "unmanaged" => ReviewCategory::Unmanaged,
            "duplicate_id" => ReviewCategory::DuplicateId,
            "broken_link"
            | "missing_block"
            | "missing_heading"
            | "broken_attachment"
            | "attachment_outside_vault" => ReviewCategory::BrokenLink,
            "ambiguous_link" | "ambiguous_block" | "ambiguous_heading" => ReviewCategory::Ambiguous,
            "duplicate_block_id" => ReviewCategory::DuplicateBlockId,
            "embed_cycle" => ReviewCategory::EmbedCycle,
            "index_unavailable" => ReviewCategory::IndexIssue,
            _ => ReviewCategory::Other,
        };
        let node = issue
            .path
            .as_deref()
            .and_then(|path| nodes_by_path.get(path).copied());
        let (path, note_id) = match (&issue.path, &issue.id) {
            (Some(p), _) => (
                Some(p.clone()),
                node.and_then(|n| n.id.clone()).or_else(|| issue.id.clone()),
            ),
            (None, Some(id)) => (
                first_node_by_id.get(id.as_str()).map(|n| n.path.clone()),
                Some(id.clone()),
            ),
            (None, None) => (None, None),
        };
        let title = if issue.kind == "duplicate_id" {
            format!("重复 ID：{}", issue.id.clone().unwrap_or_default())
        } else if let Some(node) = node {
            node.title.clone()
        } else if let Some(path) = &issue.path {
            fallback_title_from_path(path)
        } else if let Some(id) = &issue.id {
            format!("笔记 {id}")
        } else {
            format!("{}（vault 级）", issue.kind)
        };
        items.push(ReviewItem {
            category,
            title,
            detail: issue.message.clone(),
            path,
            note_id,
        });
    }
    items.sort_by(|a, b| {
        a.category
            .rank()
            .cmp(&b.category.rank())
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.detail.cmp(&b.detail))
    });
    items
}

#[derive(Debug, Clone, Default)]
pub struct ReviewResult {
    pub items: Vec<ReviewItem>,
    pub report: Option<DoctorReport>,
    pub graph: Option<LinkGraph>,
    pub error: Option<String>,
    pub graph_error: Option<String>,
}

/// Run doctor + graph and build the review list. Doctor only reads Markdown
/// (it may reconcile/rebuild the derived cache).
pub fn review_from_service(note: &NoteService) -> ReviewResult {
    let (graph, graph_error) = match note.graph() {
        Ok(graph) => (graph, None),
        Err(err) => (LinkGraph::default(), Some(format_core_error(&err))),
    };
    match run_doctor(note, false) {
        Ok(report) => {
            let items = build_review_items(&report, &graph);
            ReviewResult {
                items,
                report: Some(report),
                graph: Some(graph),
                error: None,
                graph_error,
            }
        }
        Err(err) => ReviewResult {
            items: Vec::new(),
            report: None,
            graph: Some(graph),
            error: Some(format_core_error(&err)),
            graph_error,
        },
    }
}

/// Run doctor while reusing a graph snapshot from the caller's single
/// reconcile. The approved Graph only comes from `NoteService::graph()`, so it
/// has the same source-derived contents as the separate call it replaces.
pub fn review_from_service_with_graph(note: &NoteService, graph: &LinkGraph) -> ReviewResult {
    match run_doctor(note, false) {
        Ok(report) => ReviewResult {
            items: build_review_items(&report, graph),
            report: Some(report),
            graph: Some(graph.clone()),
            error: None,
            graph_error: None,
        },
        Err(err) => ReviewResult {
            items: Vec::new(),
            report: None,
            graph: Some(graph.clone()),
            error: Some(format_core_error(&err)),
            graph_error: None,
        },
    }
}

/// Count review items per category (for category chips).
pub fn review_counts(items: &[ReviewItem]) -> HashMap<ReviewCategory, usize> {
    let mut counts = HashMap::new();
    for item in items {
        *counts.entry(item.category).or_insert(0) += 1;
    }
    counts
}

/// Counts of untrusted/expired/inactive notes among all items, used to explain
/// what the default view is hiding.
pub fn hidden_counts(items: &[NoteListItem]) -> OmittedCounts {
    let mut omitted = OmittedCounts::default();
    for item in items {
        if item.trust.effective != TrustState::Trusted {
            omitted.untrusted += 1;
        } else if item.freshness == FreshnessStatus::Expired {
            omitted.expired += 1;
        } else if item.freshness == FreshnessStatus::Inactive {
            omitted.inactive += 1;
        }
    }
    omitted
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use note_core::model::{CreateInput, Patch, TrustInput, VerifyInput, WriteContext};
    use tempfile::TempDir;

    fn temp_vault() -> (TempDir, NoteService) {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let cache_root = dir.path().join("cache");
        NoteService::init(&vault, Some("UTC".into()), Some(cache_root.clone())).unwrap();
        let service = NoteService::open_system(&vault, Some(cache_root)).unwrap();
        (dir, service)
    }

    fn trusted_fresh(service: &NoteService, title: &str, body: &str, tags: &[&str]) -> String {
        let created = service
            .create(
                CreateInput {
                    title: title.into(),
                    body: body.into(),
                    tags: tags.iter().map(|s| s.to_string()).collect(),
                    verified: true,
                    verification_basis: Some("test verified".into()),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        let id = created.note.id.clone();
        let rev = created.note.revision.clone();
        service
            .trust(
                &id,
                &rev,
                TrustInput {
                    trusted: true,
                    basis: Some("reviewed".into()),
                },
                &WriteContext::human(),
            )
            .unwrap();
        id
    }

    fn fake_item(
        path: &str,
        title: &str,
        trusted: bool,
        freshness: FreshnessStatus,
    ) -> NoteListItem {
        NoteListItem {
            path: path.into(),
            id: Some(format!("id-{title}")),
            title: title.into(),
            summary: None,
            snippet: String::new(),
            kind: Some(NoteKind::Knowledge),
            status: Some(NoteStatus::Active),
            tags: vec!["rust".into()],
            applies_to: vec![],
            freshness,
            inactive_reason: None,
            trust: TrustAssessment {
                effective: if trusted {
                    TrustState::Trusted
                } else {
                    TrustState::Untrusted
                },
                declared: TrustState::Untrusted,
                reviewed_by: None,
                reviewed_at: None,
                review_basis: None,
                body_digest: None,
                invalid_reason: None,
            },
            verified_at: None,
            verified_by: None,
            verification_basis: None,
            review_after: None,
            expires_at: None,
            created_at: Some(Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()),
            updated_at: Some(Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap()),
            revision: None,
            unmanaged: false,
            lease: None,
            warnings: vec![],
            score: None,
        }
    }

    #[test]
    fn default_view_hides_untrusted_expired_inactive_but_review_view_shows_them() {
        let items = vec![
            fake_item("a.md", "A", true, FreshnessStatus::Fresh),
            fake_item("b.md", "B", false, FreshnessStatus::Fresh),
            fake_item("c.md", "C", true, FreshnessStatus::Expired),
            fake_item("d.md", "D", true, FreshnessStatus::Inactive),
            fake_item("e.md", "E", true, FreshnessStatus::ReviewDue),
            fake_item("f.md", "F", false, FreshnessStatus::ReviewDue),
        ];
        let normal = ListQuery::default();
        let visible_items = filter_and_sort(items.clone(), &normal, None);
        let visible: Vec<&str> = visible_items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(visible.len(), 2);
        assert!(visible.contains(&"a.md") && visible.contains(&"e.md"));

        let review = ListQuery {
            review_mode: true,
            trust: TrustFilter::All,
            ..ListQuery::default()
        };
        let all_visible = filter_and_sort(items.clone(), &review, None);
        assert_eq!(all_visible.len(), 6);

        let review_untrusted = ListQuery {
            review_mode: true,
            trust: TrustFilter::UntrustedOnly,
            ..ListQuery::default()
        };
        let untrusted_items = filter_and_sort(items.clone(), &review_untrusted, None);
        let untrusted: Vec<&str> = untrusted_items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(untrusted.len(), 2);
        assert!(untrusted.contains(&"b.md") && untrusted.contains(&"f.md"));

        // Even with trust = All, the normal view must not show untrusted notes.
        let normal_all = ListQuery {
            trust: TrustFilter::All,
            ..ListQuery::default()
        };
        assert!(
            filter_and_sort(items, &normal_all, None)
                .iter()
                .all(|i| i.is_trusted())
        );
    }

    #[test]
    fn filters_by_tags_kind_status_freshness_and_sorts() {
        let mut items = vec![
            fake_item("a.md", "Bravo", true, FreshnessStatus::Fresh),
            fake_item("b.md", "alpha", true, FreshnessStatus::ReviewDue),
            fake_item("c.md", "Charlie", true, FreshnessStatus::Fresh),
        ];
        items[0].tags = vec!["rust".into(), "gui".into()];
        items[1].tags = vec!["rust".into()];
        items[2].tags = vec!["other".into()];
        items[1].kind = Some(NoteKind::Project);
        items[2].kind = Some(NoteKind::Log);
        items[2].updated_at = Some(Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).unwrap());
        items[0].created_at = Some(Utc.with_ymd_and_hms(2026, 5, 1, 0, 0, 0).unwrap());

        let query = ListQuery {
            tags: vec!["rust".into()],
            ..ListQuery::default()
        };
        let hit_items = filter_and_sort(items.clone(), &query, None);
        let hits: Vec<&str> = hit_items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(hits.len(), 2);
        assert!(!hits.contains(&"c.md"));

        let kind = ListQuery {
            kind: Some(NoteKind::Project),
            ..ListQuery::default()
        };
        assert_eq!(filter_and_sort(items.clone(), &kind, None)[0].path, "b.md");

        let fresh = ListQuery {
            freshness: FreshnessFilter::Fresh,
            ..ListQuery::default()
        };
        assert_eq!(filter_and_sort(items.clone(), &fresh, None).len(), 2);

        let sort_updated = filter_and_sort(items.clone(), &ListQuery::default(), None);
        assert_eq!(sort_updated[0].path, "c.md");
        // a and b share updated_at, so they are ordered by path.
        assert_eq!(sort_updated[1].path, "a.md");
        assert_eq!(sort_updated[2].path, "b.md");

        let sort_title = filter_and_sort(
            items.clone(),
            &ListQuery {
                sort: SortKey::TitleAsc,
                ..ListQuery::default()
            },
            None,
        );
        let titles: Vec<&str> = sort_title.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["alpha", "Bravo", "Charlie"]);

        let sort_created = filter_and_sort(
            items.clone(),
            &ListQuery {
                sort: SortKey::CreatedDesc,
                ..ListQuery::default()
            },
            None,
        );
        assert_eq!(sort_created[0].path, "a.md");

        let relevance = vec!["b.md".to_string(), "a.md".to_string(), "c.md".to_string()];
        let sort_rel = filter_and_sort(
            items,
            &ListQuery {
                sort: SortKey::Relevance,
                ..ListQuery::default()
            },
            Some(&relevance),
        );
        let order: Vec<&str> = sort_rel.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(order, vec!["b.md", "a.md", "c.md"]);
    }

    #[test]
    fn list_and_search_use_real_core_services() {
        let (_dir, service) = temp_vault();
        let a = trusted_fresh(
            &service,
            "Rust Ownership",
            "Ownership and borrowing rules for systems code",
            &["rust"],
        );
        let b = trusted_fresh(
            &service,
            "Rust Async",
            "Async tasks and executors in rust",
            &["rust", "async"],
        );
        let _untrusted = service
            .create(
                CreateInput {
                    title: "Unreviewed Clip".into(),
                    body: "Ownership untrusted snippet".into(),
                    verified: true,
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        // A verified but untrusted note is visible in review mode only.
        let _ = (a, b);

        let page = list_notes(&service, &ListQuery::default());
        assert!(page.error.is_none(), "{:?}", page.error);
        assert_eq!(page.items.len(), 2, "untrusted note hidden by default");
        assert!(page.items.iter().all(|i| i.is_trusted()));
        // Sorted by updated_at desc; titles present.
        assert!(
            page.items
                .iter()
                .any(|i| i.title == "Rust Ownership" && i.verified_by == Some(Actor::Human))
        );

        let review = list_notes(
            &service,
            &ListQuery {
                review_mode: true,
                trust: TrustFilter::All,
                sort: SortKey::TitleAsc,
                ..ListQuery::default()
            },
        );
        assert_eq!(review.items.len(), 3);
        assert!(
            review
                .items
                .iter()
                .any(|i| !i.is_trusted() && i.title == "Unreviewed Clip")
        );

        // Full-text query uses note-core search; untrusted hits are omitted by default.
        let search = list_notes(
            &service,
            &ListQuery {
                text: "ownership".into(),
                ..ListQuery::default()
            },
        );
        assert!(search.error.is_none(), "{:?}", search.error);
        assert!(search.items.iter().any(|i| i.title == "Rust Ownership"));
        assert!(search.items.iter().all(|i| i.is_trusted()));
        assert_eq!(
            search.omitted.untrusted, 1,
            "search reports omitted untrusted count"
        );

        let search_review = list_notes(
            &service,
            &ListQuery {
                text: "ownership".into(),
                review_mode: true,
                trust: TrustFilter::All,
                ..ListQuery::default()
            },
        );
        assert_eq!(search_review.items.len(), 2);

        // Tags filter through core search.
        let tagged = list_notes(
            &service,
            &ListQuery {
                text: "rust".into(),
                tags: vec!["async".into()],
                ..ListQuery::default()
            },
        );
        assert_eq!(tagged.items.len(), 1);
        assert_eq!(tagged.items[0].title, "Rust Async");

        // Query with no searchable terms surfaces the core error instead of panicking.
        let bad = list_notes(
            &service,
            &ListQuery {
                text: "!!!".into(),
                ..ListQuery::default()
            },
        );
        assert!(bad.error.as_deref().unwrap_or("").contains("INVALID_INPUT"));
    }

    #[test]
    fn review_view_collects_all_doctor_categories_from_real_vault() {
        let (dir, service) = temp_vault();
        // Fresh trusted note (not flagged).
        let _fresh = trusted_fresh(&service, "Fresh Trusted", "fresh content", &["ok"]);
        // Review due: verified with a past review_after.
        let rd = service
            .create(
                CreateInput {
                    title: "Review Due".into(),
                    body: "needs review".into(),
                    verified: true,
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        service
            .verify(
                &rd.note.id,
                &rd.note.revision,
                VerifyInput {
                    review_after: Patch::Value(NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                    ..VerifyInput::default()
                },
                &WriteContext::human(),
            )
            .unwrap();
        // Expired.
        service
            .create(
                CreateInput {
                    title: "Expired Note".into(),
                    body: "expired".into(),
                    verified: true,
                    expires_at: Some(NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        // Unverified & untrusted default note linking to a missing note.
        let broken = service
            .create(
                CreateInput {
                    title: "Broken Linker".into(),
                    body: "see [[Does Not Exist]] and ![[Also Missing]] and ^dup\n\n^dup\n".into(),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        let _ = broken;
        // Unmanaged file with raw HTML.
        let vault_root = dir.path().join("vault");
        std::fs::write(
            vault_root.join("notes/raw-unmanaged.md"),
            "<script>alert(1)</script>\n",
        )
        .unwrap();
        // Duplicate ID: copy an existing managed note.
        let dup_src = vault_root.join("notes/review-due.md");
        if dup_src.exists() {
            std::fs::copy(&dup_src, vault_root.join("notes/review-due-copy.md")).unwrap();
        }

        let review = review_from_service(&service);
        assert!(review.error.is_none(), "{:?}", review.error);
        let items = &review.items;
        let has = |cat: ReviewCategory| items.iter().any(|i| i.category == cat);
        assert!(has(ReviewCategory::ReviewDue), "review due missing");
        assert!(has(ReviewCategory::Expired), "expired missing");
        assert!(has(ReviewCategory::Unverified), "unverified missing");
        assert!(has(ReviewCategory::Untrusted), "untrusted missing");
        assert!(has(ReviewCategory::Unmanaged), "unmanaged missing");
        assert!(has(ReviewCategory::BrokenLink), "broken link missing");
        assert!(
            has(ReviewCategory::DuplicateBlockId),
            "duplicate block id missing"
        );
        assert!(has(ReviewCategory::Ambiguous) || has(ReviewCategory::BrokenLink));
        if vault_root.join("notes/review-due-copy.md").exists() {
            assert!(has(ReviewCategory::DuplicateId), "duplicate id missing");
        }
        // Items pointing at notes carry a path to open.
        let unverified_item = items
            .iter()
            .find(|i| i.category == ReviewCategory::Unverified && i.title.contains("Broken Linker"))
            .expect("unverified linker item");
        assert_eq!(
            unverified_item.path.as_deref(),
            Some("notes/broken-linker.md")
        );

        // Filter mapping for notification navigation targets.
        assert_eq!(
            review_filter_for_target(ReviewNavTarget::ReviewDue),
            ReviewFilter::Category(ReviewCategory::ReviewDue)
        );
        assert_eq!(
            review_filter_for_target(ReviewNavTarget::Expired),
            ReviewFilter::Category(ReviewCategory::Expired)
        );
        let link_filter = review_filter_for_target(ReviewNavTarget::BrokenLink);
        assert!(link_filter.matches(ReviewCategory::BrokenLink));
        assert!(link_filter.matches(ReviewCategory::Ambiguous));
        assert!(link_filter.matches(ReviewCategory::DuplicateBlockId));
        assert!(link_filter.matches(ReviewCategory::EmbedCycle));
        assert!(!link_filter.matches(ReviewCategory::Expired));
        assert_eq!(
            review_filter_for_target(ReviewNavTarget::IndexIssue),
            ReviewFilter::Category(ReviewCategory::IndexIssue)
        );
        assert_eq!(
            review_filter_for_target(ReviewNavTarget::Other),
            ReviewFilter::All
        );
    }

    #[test]
    fn search_notes_projects_active_lease_summary_without_rereading_notes() {
        let (_dir, service) = temp_vault();
        let id = trusted_fresh(
            &service,
            "Lease search target",
            "leasesearchtoken body",
            &[],
        );
        let grant = service.lease_acquire(&id, Some(600)).unwrap();
        let query = ListQuery {
            text: "leasesearchtoken".into(),
            ..ListQuery::default()
        };
        let (items, _omitted, _warnings) = search_notes(&service, &query).unwrap();
        assert_eq!(items.len(), 1);
        let lease = items[0]
            .lease
            .as_ref()
            .expect("search projection must preserve the active lease summary");
        assert_eq!(lease.id, grant.id);
        assert_eq!(lease.expires_at, grant.expires_at);
    }

    #[test]
    fn search_notes_preserves_read_by_path_warning_semantics() {
        let (dir, service) = temp_vault();
        let unmanaged_path = service.vault_root.join("notes/unmanaged-warning.md");
        std::fs::write(
            &unmanaged_path,
            "# Unmanaged warning\n\nunmanagedwarningtoken body\n",
        )
        .unwrap();
        let review_query = |text: &str| ListQuery {
            text: text.into(),
            review_mode: true,
            trust: TrustFilter::All,
            ..ListQuery::default()
        };
        let (unmanaged_items, _, _) =
            search_notes(&service, &review_query("unmanagedwarningtoken")).unwrap();
        assert_eq!(unmanaged_items.len(), 1);
        let read_unmanaged = service.read_by_path("notes/unmanaged-warning.md").unwrap();
        assert_eq!(unmanaged_items[0].warnings, read_unmanaged.warnings);
        assert!(
            unmanaged_items[0]
                .warnings
                .iter()
                .any(|warning| warning.contains("parse issue: missing YAML frontmatter"))
        );

        let target = trusted_fresh(&service, "Superseded target", "target body", &[]);
        let old = trusted_fresh(
            &service,
            "Old superseded note",
            "supersededuniquetoken body",
            &[],
        );
        let revision = service.read_by_id(&old).unwrap().revision;
        service
            .update(
                &old,
                &revision,
                note_core::model::UpdateInput {
                    superseded_by: Patch::Value(target),
                    ..note_core::model::UpdateInput::default()
                },
                &WriteContext::human(),
            )
            .unwrap();
        let (superseded_items, _, _) =
            search_notes(&service, &review_query("supersededuniquetoken")).unwrap();
        assert_eq!(superseded_items.len(), 1);
        let old_path = service.read_by_id(&old).unwrap().path;
        let read_old = service.read_by_path(&old_path).unwrap();
        assert_eq!(superseded_items[0].warnings, read_old.warnings);
        assert!(
            superseded_items[0]
                .warnings
                .iter()
                .any(|warning| warning.contains("SUPERSEDED: this note points to newer note id"))
        );
        drop(dir);
    }
}
