//! Pure workspace UI state for the redesigned shell: open tabs, sidebar tree
//! filters, search popup state and transient dialog flags.
//!
//! Keeping this state outside the domain code makes the native UI predictable
//! for headless tests and keeps tab switching/serialization logic testable.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::browse::{NoteListItem, ReviewCategory, ReviewFilter, ReviewItem};
use crate::ui_theme::TEXT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarFilter {
    #[default]
    All,
    /// Whole-review scope: every note with at least one review reason.
    Review,
    /// A single category in the secondary popup.
    Category(ReviewCategory),
    /// Broken / ambiguous / duplicate block / embed-cycle findings.
    LinkStructure,
}

impl SidebarFilter {
    pub fn from_review_filter(filter: ReviewFilter) -> Self {
        match filter {
            ReviewFilter::All => Self::Review,
            ReviewFilter::Category(ReviewCategory::ReviewDue) => {
                Self::Category(ReviewCategory::ReviewDue)
            }
            ReviewFilter::Category(ReviewCategory::Unverified) => {
                Self::Category(ReviewCategory::Unverified)
            }
            ReviewFilter::Category(ReviewCategory::Expired) => {
                Self::Category(ReviewCategory::Expired)
            }
            ReviewFilter::Category(ReviewCategory::Inactive) => {
                Self::Category(ReviewCategory::Inactive)
            }
            ReviewFilter::LinkStructure => Self::LinkStructure,
            ReviewFilter::Category(_) => Self::Review,
        }
    }

    pub fn is_review(self) -> bool {
        !matches!(self, Self::All)
    }

    pub fn matches_category(self, category: ReviewCategory) -> bool {
        match self {
            Self::All => true,
            Self::Review => is_design_review_category(category),
            Self::Category(expected) => category == expected,
            Self::LinkStructure => category.is_link_structure(),
        }
    }

    pub fn review_filter(self) -> ReviewFilter {
        match self {
            Self::All | Self::Review => ReviewFilter::All,
            Self::Category(category) => ReviewFilter::Category(category),
            Self::LinkStructure => ReviewFilter::LinkStructure,
        }
    }

    pub fn matches_item(self, item: &ReviewItem) -> bool {
        match self {
            Self::All => true,
            Self::Review => is_design_review_category(item.category),
            Self::Category(category) => item.category == category,
            Self::LinkStructure => item.category.is_link_structure(),
        }
    }

    pub fn matches_note(self, path: Option<&str>, items: &[ReviewItem]) -> bool {
        match self {
            Self::All => true,
            _ => items.iter().any(|item| {
                self.matches_item(item)
                    && match path {
                        Some(path) => item.path.as_deref() == Some(path),
                        None => false,
                    }
            }),
        }
    }

    /// Set of note paths that pass this filter. `None` means the filter is
    /// "all notes" and does not restrict the tree.
    pub fn allowed_paths(self, items: &[ReviewItem]) -> Option<HashSet<String>> {
        match self {
            Self::All => None,
            _ => Some(
                items
                    .iter()
                    .filter(|item| self.matches_item(item))
                    .filter_map(|item| item.path.clone())
                    .collect(),
            ),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部笔记",
            Self::Review => "仅显示评审",
            Self::Category(category) => category.label(),
            Self::LinkStructure => "断链/引用",
        }
    }
}

/// The five categories exposed by the design's secondary review menu.
pub fn is_design_review_category(category: ReviewCategory) -> bool {
    matches!(
        category,
        ReviewCategory::ReviewDue
            | ReviewCategory::Unverified
            | ReviewCategory::Expired
            | ReviewCategory::Inactive
            | ReviewCategory::BrokenLink
            | ReviewCategory::Ambiguous
            | ReviewCategory::DuplicateBlockId
            | ReviewCategory::EmbedCycle
    )
}

pub fn category_for_secondary(index: usize) -> SidebarFilter {
    match index {
        0 => SidebarFilter::Category(ReviewCategory::ReviewDue),
        1 => SidebarFilter::Category(ReviewCategory::Unverified),
        2 => SidebarFilter::Category(ReviewCategory::Expired),
        3 => SidebarFilter::Category(ReviewCategory::Inactive),
        _ => SidebarFilter::LinkStructure,
    }
}

pub fn secondary_index(filter: SidebarFilter) -> Option<usize> {
    match filter {
        SidebarFilter::Category(ReviewCategory::ReviewDue) => Some(0),
        SidebarFilter::Category(ReviewCategory::Unverified) => Some(1),
        SidebarFilter::Category(ReviewCategory::Expired) => Some(2),
        SidebarFilter::Category(ReviewCategory::Inactive) => Some(3),
        SidebarFilter::LinkStructure => Some(4),
        _ => None,
    }
}

/// Unique-note counts for the main and secondary review menu entries.
#[derive(Debug, Clone, Default)]
pub struct ReviewCounts {
    pub all: usize,
    pub review: usize,
    pub due: usize,
    pub unverified: usize,
    pub expired: usize,
    pub inactive: usize,
    pub links: usize,
}

impl ReviewCounts {
    pub fn secondary(&self) -> [usize; 5] {
        [
            self.due,
            self.unverified,
            self.expired,
            self.inactive,
            self.links,
        ]
    }
}

pub fn review_counts(items: &[ReviewItem], note_count: usize) -> ReviewCounts {
    let mut counts = ReviewCounts {
        all: note_count,
        ..ReviewCounts::default()
    };
    let mut review_notes: HashSet<String> = HashSet::new();
    let mut due: HashSet<String> = HashSet::new();
    let mut unverified: HashSet<String> = HashSet::new();
    let mut expired: HashSet<String> = HashSet::new();
    let mut inactive: HashSet<String> = HashSet::new();
    let mut links: HashSet<String> = HashSet::new();

    for item in items {
        let Some(path) = item.path.as_deref() else {
            continue;
        };
        if !is_design_review_category(item.category) {
            continue;
        }
        review_notes.insert(path.to_string());
        match item.category {
            ReviewCategory::ReviewDue => {
                due.insert(path.to_string());
            }
            ReviewCategory::Unverified => {
                unverified.insert(path.to_string());
            }
            ReviewCategory::Expired => {
                expired.insert(path.to_string());
            }
            ReviewCategory::Inactive => {
                inactive.insert(path.to_string());
            }
            ReviewCategory::BrokenLink
            | ReviewCategory::Ambiguous
            | ReviewCategory::DuplicateBlockId
            | ReviewCategory::EmbedCycle => {
                links.insert(path.to_string());
            }
            _ => {}
        }
    }
    counts.review = review_notes.len();
    counts.due = due.len();
    counts.unverified = unverified.len();
    counts.expired = expired.len();
    counts.inactive = inactive.len();
    counts.links = links.len();
    counts
}

/// A sidebar group. The design groups notes by their first tag; bones without
/// tags fall back to their kind so no note disappears from the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteGroup {
    pub key: String,
    pub label: String,
    pub notes: Vec<NoteListItem>,
}

const GROUP_ORDER: [&str; 4] = ["原则", "工作方式", "项目", "归档"];

pub fn group_label_for(item: &NoteListItem) -> String {
    let raw = item
        .tags
        .first()
        .map(|tag| tag.trim().trim_start_matches('#').to_string())
        .filter(|tag| !tag.is_empty())
        .unwrap_or_else(|| {
            item.kind
                .map(|kind| match kind {
                    note_core::model::NoteKind::Knowledge => "知识",
                    note_core::model::NoteKind::Project => "项目",
                    note_core::model::NoteKind::Log => "日志",
                })
                .unwrap_or("未分组")
                .to_string()
        });
    let label = match raw.as_str() {
        "设计原则" => "原则",
        "工作方式" => "工作方式",
        "项目" => "项目",
        "归档" => "归档",
        other => other,
    };
    label.to_string()
}

/// Group visible items by their first tag, keeping the design's group order
/// and original relative order within each group.
pub fn build_note_groups(items: &[NoteListItem]) -> Vec<NoteGroup> {
    let mut map: HashMap<String, NoteGroup> = HashMap::new();
    let mut insertion: Vec<String> = Vec::new();
    for item in items {
        let label = group_label_for(item);
        if !map.contains_key(&label) {
            insertion.push(label.clone());
            map.insert(
                label.clone(),
                NoteGroup {
                    key: label.clone(),
                    label: label.clone(),
                    notes: Vec::new(),
                },
            );
        }
        map.get_mut(&label).unwrap().notes.push(item.clone());
    }
    let mut groups: Vec<NoteGroup> = Vec::new();
    for preferred in GROUP_ORDER {
        if let Some(group) = map.remove(preferred) {
            groups.push(group);
        }
    }
    for label in insertion {
        if let Some(group) = map.remove(&label) {
            groups.push(group);
        }
    }
    groups
}

/// Default-expanded groups. With the bundled/demo data the first two groups
/// (原则, 工作方式) are open and later folders rest quiet, matching the design.
pub fn default_open_groups(groups: &[NoteGroup]) -> HashSet<String> {
    groups
        .iter()
        .take(2)
        .map(|group| group.key.clone())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabKind {
    Note { path: String },
    Graph,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContextTab {
    #[default]
    Outline,
    Backlinks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabEntry {
    pub id: u64,
    pub kind: TabKind,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabAction {
    Activate(u64),
    Close(u64),
    NewEmpty,
    NewNote,
    ReopenClosed,
}

#[derive(Debug, Clone, Default)]
pub struct SearchHitView {
    pub path: String,
    pub title: String,
    pub group: String,
    pub snippet: String,
    /// Path of the folder/category in the design: e.g. `原则 / 笔记`.
    pub crumb: String,
}

#[derive(Debug, Clone, Default)]
pub struct SearchUiState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub hits: Vec<SearchHitView>,
    pub last_query: Option<String>,
    pub last_count: usize,
    pub focus_requested: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WorkspaceState {
    pub library_visible: bool,
    pub library_width: f32,
    pub context_visible: bool,
    pub context_tab: ContextTab,
    pub outline_active: usize,
    pub scroll_to_heading: Option<usize>,
    pub verify_button_rect: Option<[f32; 4]>,
    pub more_button_rect: Option<[f32; 4]>,
    pub tabs: Vec<TabEntry>,
    pub active_tab: Option<u64>,
    pub closed_tabs: Vec<TabEntry>,
    pub next_tab_id: u64,
    pub initialized: bool,
    pub group_open: HashSet<String>,
    pub groups_initialized: bool,
    pub filter: SidebarFilter,
    pub filter_popup_open: bool,
    pub filter_button_rect: Option<[f32; 4]>,
    pub filter_sub_hovered: bool,
    pub filter_sub_hover_since: Option<Instant>,
    pub filter_kb_main: Option<usize>,
    pub filter_kb_sub: Option<usize>,
    pub filter_kb_sub_suppressed: bool,
    pub ai_button_rect: Option<[f32; 4]>,
    pub tab_scroll_x: f32,
    pub tab_menu_anchor: Option<[f32; 4]>,
    pub tab_drag_id: Option<u64>,
    pub tab_drop_index: Option<usize>,
    pub tab_context: Option<(u64, [f32; 4])>,
    pub search: SearchUiState,
    pub ai_access_open: bool,
    pub more_menu_open: bool,
    pub verify_popover_open: bool,
    pub info_modal_open: bool,
    pub verify_modal_open: bool,
    pub trust_modal_open: bool,
    pub move_modal_open: bool,
    pub delete_modal_open: bool,
    pub new_note_modal_open: bool,
    pub tab_menu_open: bool,
    pub source_editing: bool,
    pub status_since: Option<Instant>,
    pub last_status: Option<String>,
    pub last_autosave_at: Option<Instant>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            library_visible: true,
            library_width: 220.0,
            context_visible: true,
            context_tab: ContextTab::Outline,
            outline_active: 0,
            scroll_to_heading: None,
            verify_button_rect: None,
            more_button_rect: None,
            tabs: Vec::new(),
            active_tab: None,
            closed_tabs: Vec::new(),
            next_tab_id: 1,
            initialized: false,
            group_open: HashSet::new(),
            groups_initialized: false,
            filter: SidebarFilter::All,
            filter_popup_open: false,
            filter_button_rect: None,
            filter_sub_hovered: false,
            filter_sub_hover_since: None,
            filter_kb_main: None,
            filter_kb_sub: None,
            filter_kb_sub_suppressed: false,
            ai_button_rect: None,
            tab_scroll_x: 0.0,
            tab_menu_anchor: None,
            tab_drag_id: None,
            tab_drop_index: None,
            tab_context: None,
            search: SearchUiState::default(),
            ai_access_open: false,
            more_menu_open: false,
            verify_popover_open: false,
            info_modal_open: false,
            verify_modal_open: false,
            trust_modal_open: false,
            move_modal_open: false,
            delete_modal_open: false,
            new_note_modal_open: false,
            tab_menu_open: false,
            source_editing: false,
            status_since: None,
            last_status: None,
            last_autosave_at: None,
        }
    }
}

impl WorkspaceState {
    fn next_id(&mut self) -> u64 {
        let id = self.next_tab_id.max(1);
        self.next_tab_id = id.saturating_add(1);
        id
    }

    pub fn ensure_note_tab(&mut self, path: &str, title: &str) -> u64 {
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| matches!(&tab.kind, TabKind::Note { path: p } if p == path))
        {
            if !title.trim().is_empty() {
                tab.title = title.to_string();
            }
            self.active_tab = Some(tab.id);
            return tab.id;
        }
        let id = self.next_id();
        self.tabs.push(TabEntry {
            id,
            kind: TabKind::Note {
                path: path.to_string(),
            },
            title: if title.trim().is_empty() {
                "未命名笔记".to_string()
            } else {
                title.to_string()
            },
        });
        self.active_tab = Some(id);
        id
    }

    pub fn ensure_graph_tab(&mut self) -> u64 {
        if let Some(tab) = self.tabs.iter().find(|tab| tab.kind == TabKind::Graph) {
            self.active_tab = Some(tab.id);
            return tab.id;
        }
        let id = self.next_id();
        self.tabs.push(TabEntry {
            id,
            kind: TabKind::Graph,
            title: "链接图谱".to_string(),
        });
        self.active_tab = Some(id);
        id
    }

    pub fn add_empty_tab(&mut self) -> u64 {
        let id = self.next_id();
        self.tabs.push(TabEntry {
            id,
            kind: TabKind::Empty,
            title: "空标签页".to_string(),
        });
        self.active_tab = Some(id);
        id
    }

    pub fn tab_by_id(&self, id: u64) -> Option<&TabEntry> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn active_entry(&self) -> Option<&TabEntry> {
        self.active_tab.and_then(|id| self.tab_by_id(id))
    }

    pub fn active_note_path(&self) -> Option<&str> {
        match &self.active_entry()?.kind {
            TabKind::Note { path } => Some(path.as_str()),
            _ => None,
        }
    }

    pub fn is_active_graph(&self) -> bool {
        matches!(
            self.active_entry().map(|tab| &tab.kind),
            Some(TabKind::Graph)
        )
    }

    pub fn is_active_empty(&self) -> bool {
        matches!(
            self.active_entry().map(|tab| &tab.kind),
            Some(TabKind::Empty)
        )
    }

    pub fn update_note_title(&mut self, path: &str, title: &str) {
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| matches!(&tab.kind, TabKind::Note { path: p } if p == path))
        {
            tab.title = title.to_string();
        }
    }

    /// Remove a tab. Returns `true` when the removed tab was active.
    pub fn remove_tab(&mut self, id: u64) -> bool {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        let was_active = self.active_tab == Some(id);
        let removed = self.tabs.remove(index);
        self.closed_tabs.push(removed);
        if self.closed_tabs.len() > 12 {
            self.closed_tabs.remove(0);
        }
        if was_active {
            if self.tabs.is_empty() {
                let new_id = self.add_empty_tab();
                self.active_tab = Some(new_id);
            } else {
                let next_index = index.min(self.tabs.len() - 1);
                self.active_tab = Some(self.tabs[next_index].id);
            }
        }
        was_active
    }

    pub fn neighbor_of(&self, id: u64) -> Option<u64> {
        let index = self.tabs.iter().position(|tab| tab.id == id)?;
        if self.tabs.len() <= 1 {
            return None;
        }
        if index + 1 < self.tabs.len() {
            Some(self.tabs[index + 1].id)
        } else {
            Some(self.tabs[index - 1].id)
        }
    }

    pub fn review_visible_items(
        &self,
        all_items: &[NoteListItem],
        review_items: &[ReviewItem],
    ) -> Vec<NoteListItem> {
        let allowed = self.filter.allowed_paths(review_items);
        all_items
            .iter()
            .filter(|item| {
                allowed
                    .as_ref()
                    .is_none_or(|paths| paths.contains(&item.path))
            })
            .cloned()
            .collect()
    }

    pub fn color_for_selected_text(&self) -> eframe::egui::Color32 {
        TEXT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_filter_categories_cover_design_categories() {
        assert!(SidebarFilter::Review.matches_category(ReviewCategory::ReviewDue));
        assert!(SidebarFilter::Review.matches_category(ReviewCategory::Ambiguous));
        assert!(!SidebarFilter::Review.matches_category(ReviewCategory::IndexIssue));
        assert!(SidebarFilter::LinkStructure.matches_category(ReviewCategory::EmbedCycle));
        assert!(!SidebarFilter::LinkStructure.matches_category(ReviewCategory::ReviewDue));
    }

    #[test]
    fn tabs_always_leave_one_empty_tab() {
        let mut ws = WorkspaceState::default();
        let id = ws.add_empty_tab();
        assert!(ws.remove_tab(id));
        assert_eq!(ws.tabs.len(), 1);
        assert!(ws.is_active_empty());
    }

    #[test]
    fn note_tabs_dedupe_by_path() {
        let mut ws = WorkspaceState::default();
        let a = ws.ensure_note_tab("notes/a.md", "A");
        let b = ws.ensure_note_tab("notes/b.md", "B");
        let a2 = ws.ensure_note_tab("notes/a.md", "A2");
        assert_eq!(a, a2);
        assert_ne!(a, b);
        assert_eq!(ws.tabs.len(), 2);
        assert_eq!(ws.active_tab, Some(a));
        assert_eq!(ws.tab_by_id(a).unwrap().title, "A2");
    }
}
