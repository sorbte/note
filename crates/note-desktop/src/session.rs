//! Open-note editing session and conflict state machine.
//!
//! Pure application logic (no egui): the UI drives a [`NoteSession`] and this
//! module guarantees that
//! * saves always carry the loaded base revision (`expected_revision`) and a
//!   human [`WriteContext`], so an AI lease held on the note is invalidated by
//!   a successful human write;
//! * `REVISION_CONFLICT` never overwrites the disk: the local buffer is kept
//!   and an explicit [`ConflictChoice`] is required (`重新加载` / `保留我的副本`
//!   (saved as a new note) / `取消`);
//! * external file changes auto-reload only when the buffer is clean; dirty
//!   buffers are never replaced and show the same conflict choices;
//! * all core errors are surfaced, never swallowed.

use chrono::NaiveDate;
use note_core::error::CoreError;
use note_core::lease::LeaseSummary;
use note_core::model::{
    Actor, CreateInput, FreshnessStatus, InactiveReason, MoveInput, NoteKind, NoteMetadata,
    NoteStatus, Patch, TrustAssessment, TrustInput, UpdateInput, VerifyInput, WriteContext,
};
use note_core::service::{
    BacklinkUpdateReport, LeaseTakeoverResult, NoteService, NoteView, ReadResult,
};

use crate::editor::{DocumentBuffer, EditorMode, newline_of_raw};
use crate::metadata_form::{
    MetadataForm, format_date, parse_date_input, split_lines_input, split_tags_input,
    update_is_noop,
};

/// Format a core error for display (stable error code + message, never hides it).
pub fn format_core_error(err: &CoreError) -> String {
    match &err.current_revision {
        Some(revision) => format!(
            "{}: {}（服务端当前 revision：{revision}）",
            err.code, err.message
        ),
        None => format!("{}: {}", err.code, err.message),
    }
}

pub fn fallback_title_from_path(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.strip_suffix(".md").unwrap_or(file);
    if stem.trim().is_empty() {
        path.to_string()
    } else {
        stem.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictKind {
    /// `note` rejected a save with `REVISION_CONFLICT`.
    SaveRejected,
    /// Watcher/poll noticed the file on disk changed while we have local edits.
    ExternalChanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictInfo {
    pub kind: ConflictKind,
    pub path: String,
    /// Body the local buffer was based on.
    pub base_body: String,
    /// Current local buffer (with unsaved edits).
    pub local_body: String,
    /// Current on-disk body.
    pub disk_body: String,
    /// Current on-disk revision.
    pub disk_revision: String,
    pub disk_title: String,
    pub message: String,
    /// Latest known local metadata draft (form values, including unsaved edits
    /// and invalid dates). Carried so "保留我的副本" saves body *and* metadata.
    /// Boxed to keep `ConflictInfo` (and outcome enums) small.
    pub local_metadata: Option<Box<MetadataForm>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    /// Discard local edits and load the disk version.
    Reload,
    /// Save the local buffer as a brand-new note and reload the original.
    KeepMineAsCopy,
    /// Keep editing; the conflict stays visible and saves remain guarded.
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictResolution {
    Reloaded,
    SavedCopy {
        note_id: String,
        path: String,
    },
    /// The local copy was created, but the original note could not be reloaded
    /// from disk afterwards. The conflict state and local buffer are kept.
    SavedCopyReloadFailed {
        note_id: String,
        path: String,
        error: String,
    },
    /// The local copy was created but some draft metadata could not be written
    /// to it (e.g. invalid/looping `superseded_by`). Conflict state is kept.
    SavedCopyIncomplete {
        note_id: String,
        path: String,
        error: String,
    },
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalSyncOutcome {
    Unchanged,
    Reloaded {
        path: String,
        title: String,
    },
    Conflict(ConflictInfo),
    /// The file disappeared from disk (externally deleted or moved away).
    Deleted,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved {
        warnings: Vec<String>,
        revision: String,
    },
    NoChanges,
    Conflict(ConflictInfo),
    Failed(String),
}

impl SaveOutcome {
    pub fn is_saved(&self) -> bool {
        matches!(self, Self::Saved { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveOutcome {
    Moved {
        old_path: String,
        new_path: String,
        revision: String,
        backlinks: BacklinkUpdateReport,
        warnings: Vec<String>,
    },
    Conflict(ConflictInfo),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteOutcome {
    Deleted {
        already_deleted: bool,
        warnings: Vec<String>,
    },
    Conflict(ConflictInfo),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct NoteSession {
    pub path: String,
    pub note_id: Option<String>,
    pub title: String,
    pub revision: String,
    pub metadata: Option<NoteMetadata>,
    pub freshness: FreshnessStatus,
    pub inactive_reason: Option<InactiveReason>,
    pub trust: TrustAssessment,
    pub verified_by: Option<Actor>,
    pub warnings: Vec<String>,
    pub unmanaged: bool,
    pub lease: Option<LeaseSummary>,
    pub today: NaiveDate,
    pub body_at_load: String,
    pub raw_at_load: String,
    pub buffer: DocumentBuffer,
    pub conflict: Option<ConflictInfo>,
    pub external_deleted: bool,
}

impl NoteSession {
    pub fn from_read(read: &ReadResult, mode: EditorMode) -> Self {
        let newline = newline_of_raw(&read.raw);
        let title = read
            .metadata
            .as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_else(|| fallback_title_from_path(&read.path));
        let buffer = DocumentBuffer::new(&read.body, newline, mode);
        Self {
            path: read.path.clone(),
            note_id: read.id.clone(),
            title,
            revision: read.revision.clone(),
            metadata: read.metadata.clone(),
            freshness: read.freshness,
            inactive_reason: read.inactive_reason,
            trust: read.trust.clone(),
            verified_by: read.verified_by,
            warnings: read.warnings.clone(),
            unmanaged: read.unmanaged,
            lease: read.lease.clone(),
            today: read.today,
            body_at_load: read.body.clone(),
            raw_at_load: read.raw.clone(),
            buffer,
            conflict: None,
            external_deleted: false,
        }
    }

    pub fn open_by_path(note: &NoteService, path: &str, mode: EditorMode) -> Result<Self, String> {
        let read = note
            .read_by_path(path)
            .map_err(|err| format!("无法读取笔记 {path}：{}", format_core_error(&err)))?;
        Ok(Self::from_read(&read, mode))
    }

    pub fn open_by_id(note: &NoteService, id: &str, mode: EditorMode) -> Result<Self, String> {
        let read = note
            .read_by_id(id)
            .map_err(|err| format!("无法读取笔记 {id}：{}", format_core_error(&err)))?;
        Ok(Self::from_read(&read, mode))
    }

    fn apply_read(&mut self, read: &ReadResult) {
        let mode = self.buffer.mode();
        *self = Self::from_read(read, mode);
    }

    /// Refresh everything derived from a fresh read with the *same* revision
    /// (cross-day rollover, clock change, external move by id): freshness,
    /// inactive reason, metadata baseline, trust assessment, verifier, warnings,
    /// today, lease and path. The local buffer (dirty or not) and any metadata
    /// draft held by the UI are deliberately untouched.
    pub fn apply_same_revision_read(&mut self, read: &ReadResult) {
        self.path = read.path.clone();
        self.title = read
            .metadata
            .as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_else(|| fallback_title_from_path(&read.path));
        self.revision = read.revision.clone();
        self.metadata = read.metadata.clone();
        self.freshness = read.freshness;
        self.inactive_reason = read.inactive_reason;
        self.trust = read.trust.clone();
        self.verified_by = read.verified_by;
        self.warnings = read.warnings.clone();
        self.unmanaged = read.unmanaged;
        self.lease = read.lease.clone();
        self.today = read.today;
        self.raw_at_load = read.raw.clone();
        self.external_deleted = false;
    }

    pub fn is_dirty(&self) -> bool {
        self.buffer.is_dirty()
    }

    /// Load the latest disk state of this note into the session (discards local
    /// unsaved edits). Follows the note id if the file was moved externally.
    pub fn reload_from_disk(&mut self, note: &NoteService) -> Result<(), String> {
        let read = match note.read_by_path(&self.path) {
            Ok(read) => read,
            Err(err) if err.code == note_core::ErrorCode::NotFound => {
                if let Some(id) = &self.note_id {
                    note.read_by_id(id).map_err(|e| format_core_error(&e))?
                } else {
                    return Err("笔记文件已不存在".to_string());
                }
            }
            Err(err) => return Err(format_core_error(&err)),
        };
        self.apply_read(&read);
        self.external_deleted = false;
        self.conflict = None;
        Ok(())
    }

    fn make_save_conflict(
        &mut self,
        note: &NoteService,
        detail: &str,
    ) -> Result<ConflictInfo, String> {
        let Some(id) = self.note_id.clone() else {
            return Err("未纳管笔记没有稳定 ID，无法读取磁盘最新版本".to_string());
        };
        let read = match note.read_by_id(&id) {
            Ok(read) => read,
            Err(err) => return Err(format_core_error(&err)),
        };
        let disk_title = read
            .metadata
            .as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_else(|| fallback_title_from_path(&read.path));
        let info = ConflictInfo {
            kind: ConflictKind::SaveRejected,
            path: read.path.clone(),
            base_body: self.body_at_load.clone(),
            local_body: self.buffer.body(),
            disk_body: read.body.clone(),
            disk_revision: read.revision.clone(),
            disk_title: disk_title.clone(),
            local_metadata: self.metadata_form().map(Box::new),
            message: format!(
                "保存被拒绝：{detail}。磁盘版本未被覆盖（当前 revision {}）；请选择“重新加载”、“查看差异”、“保留我的副本（另存为新笔记）”或“取消”。",
                read.revision
            ),
        };
        self.conflict = Some(info.clone());
        Ok(info)
    }

    /// Detect external changes to the open note. Clean buffers reload
    /// automatically; dirty buffers are never replaced.
    pub fn check_external(&mut self, note: &NoteService) -> ExternalSyncOutcome {
        let dirty = self.buffer.is_dirty();
        self.check_external_with_dirty(note, dirty)
    }

    /// Like [`Self::check_external`] but lets the caller include additional
    /// unsaved state (e.g. a dirty metadata form) in the dirty check.
    pub fn check_external_with_dirty(
        &mut self,
        note: &NoteService,
        dirty: bool,
    ) -> ExternalSyncOutcome {
        let read = match note.read_by_path(&self.path) {
            Ok(read) => read,
            Err(err) if err.code == note_core::ErrorCode::NotFound => {
                let Some(id) = self.note_id.clone() else {
                    self.external_deleted = true;
                    return ExternalSyncOutcome::Deleted;
                };
                match note.read_by_id(&id) {
                    Ok(read) => read,
                    Err(err) if err.code == note_core::ErrorCode::NotFound => {
                        self.external_deleted = true;
                        return ExternalSyncOutcome::Deleted;
                    }
                    Err(err) => return ExternalSyncOutcome::Failed(format_core_error(&err)),
                }
            }
            Err(err) => return ExternalSyncOutcome::Failed(format_core_error(&err)),
        };
        self.external_deleted = false;
        if read.revision == self.revision {
            // Same bytes (possibly a move, a day rollover or a clock change):
            // refresh every derived/read field, but never touch the local buffer
            // (dirty or not) or unsaved metadata drafts.
            self.apply_same_revision_read(&read);
            return ExternalSyncOutcome::Unchanged;
        }
        if dirty {
            let disk_title = read
                .metadata
                .as_ref()
                .map(|m| m.title.clone())
                .unwrap_or_else(|| fallback_title_from_path(&read.path));
            let info = ConflictInfo {
                kind: ConflictKind::ExternalChanged,
                path: read.path.clone(),
                base_body: self.body_at_load.clone(),
                local_body: self.buffer.body(),
                disk_body: read.body.clone(),
                disk_revision: read.revision.clone(),
                disk_title,
                local_metadata: self.metadata_form().map(Box::new),
                message: format!(
                    "检测到外部修改：磁盘内容已变化（当前 revision {}），本地有未保存的修改，缓冲区未被自动替换；请选择“重新加载”、“查看差异”、“保留我的副本（另存为新笔记）”或“取消”。",
                    read.revision
                ),
            };
            self.conflict = Some(info.clone());
            return ExternalSyncOutcome::Conflict(info);
        }
        let mode = self.buffer.mode();
        let reloaded = Self::from_read(&read, mode);
        let path = reloaded.path.clone();
        let title = reloaded.title.clone();
        *self = reloaded;
        ExternalSyncOutcome::Reloaded { path, title }
    }

    /// Resolve a pending conflict explicitly.
    pub fn resolve_conflict(
        &mut self,
        note: &NoteService,
        choice: ConflictChoice,
    ) -> ConflictResolution {
        let Some(conflict) = self.conflict.clone() else {
            return ConflictResolution::Cancelled;
        };
        match choice {
            ConflictChoice::Cancel => ConflictResolution::Cancelled,
            ConflictChoice::Reload => match self.reload_from_disk(note) {
                Ok(()) => ConflictResolution::Reloaded,
                Err(err) => ConflictResolution::Failed(format!("重新加载失败：{err}")),
            },
            ConflictChoice::KeepMineAsCopy => {
                // Create a new note holding the local body *and* the local
                // metadata draft; never write to (or overwrite) the original.
                let local_body = self.buffer.body();
                let local_form = conflict
                    .local_metadata
                    .as_deref()
                    .cloned()
                    .or_else(|| self.metadata_form());
                self.save_local_copy(note, &conflict, &local_body, local_form.as_ref())
            }
        }
    }

    fn save_local_copy(
        &mut self,
        note: &NoteService,
        conflict: &ConflictInfo,
        local_body: &str,
        local_form: Option<&MetadataForm>,
    ) -> ConflictResolution {
        let disk_title = conflict.disk_title.trim();
        let fallback_title = format!("{disk_title}（冲突副本）");
        let mut title = fallback_title.clone();
        let mut kind = NoteKind::Knowledge;
        let mut status = NoteStatus::Active;
        let mut summary = String::new();
        let mut tags = Vec::new();
        let mut applies_to = Vec::new();
        let mut sources = Vec::new();
        let mut review_after = None;
        let mut expires_at = None;
        let mut superseded_by = String::new();
        if let Some(form) = local_form {
            let local_title = form.title.trim();
            title = if local_title.is_empty() {
                fallback_title
            } else if local_title.ends_with("（冲突副本）") {
                local_title.to_string()
            } else {
                format!("{local_title}（冲突副本）")
            };
            kind = form.kind;
            status = form.status;
            summary = form.summary.trim().to_string();
            tags = split_tags_input(&form.tags);
            applies_to = split_lines_input(&form.applies_to);
            sources = split_lines_input(&form.sources);
            review_after = match parse_date_input(&form.review_after, "review_after") {
                Ok(date) => date,
                Err(err) => {
                    return ConflictResolution::Failed(format!(
                        "本地元数据草稿无效，未创建副本（冲突保留，草稿未丢弃）：{err}"
                    ));
                }
            };
            expires_at = match parse_date_input(&form.expires_at, "expires_at") {
                Ok(date) => date,
                Err(err) => {
                    return ConflictResolution::Failed(format!(
                        "本地元数据草稿无效，未创建副本（冲突保留，草稿未丢弃）：{err}"
                    ));
                }
            };
            superseded_by = form.superseded_by.trim().to_string();
        }
        let aliases = self
            .metadata
            .as_ref()
            .map(|meta| meta.aliases.clone())
            .unwrap_or_default();
        let create = CreateInput {
            title,
            body: local_body.to_string(),
            summary: if summary.is_empty() {
                None
            } else {
                Some(summary)
            },
            kind: Some(kind),
            tags,
            aliases,
            applies_to,
            sources,
            ..CreateInput::default()
        };
        let created = match note.create(create, Actor::Human) {
            Ok(created) => created,
            Err(err) => {
                return ConflictResolution::Failed(format!(
                    "另存冲突副本失败：{}",
                    format_core_error(&err)
                ));
            }
        };
        let copy_id = created.note.id.clone();
        let copy_path = created.note.path.clone();
        // CreateInput cannot carry these draft fields; apply them with a human
        // update on the brand-new copy so no local metadata draft is lost.
        let mut extra = UpdateInput::default();
        if status != NoteStatus::Active {
            extra.status = Some(status);
        }
        if let Some(date) = review_after {
            extra.review_after = Patch::Value(date);
        }
        if let Some(date) = expires_at {
            extra.expires_at = Patch::Value(date);
        }
        if !superseded_by.is_empty() {
            extra.superseded_by = Patch::Value(superseded_by);
        }
        if !update_is_noop(&extra)
            && let Err(err) = note.update(
                &copy_id,
                &created.note.revision,
                extra,
                &WriteContext::human(),
            )
        {
            return ConflictResolution::SavedCopyIncomplete {
                note_id: copy_id,
                path: copy_path,
                error: format_core_error(&err),
            };
        }
        match self.reload_from_disk(note) {
            Ok(()) => ConflictResolution::SavedCopy {
                note_id: copy_id,
                path: copy_path,
            },
            Err(error) => ConflictResolution::SavedCopyReloadFailed {
                note_id: copy_id,
                path: copy_path,
                error,
            },
        }
    }

    fn apply_view_after_write(&mut self, note: &NoteService, view: &NoteView, fallback_body: &str) {
        let mode = self.buffer.mode();
        // Read the single written file by path (O(1), no whole-vault id scan);
        // this keeps the session current synchronously while list/review/graph/
        // backlinks refresh runs asynchronously in the worker thread.
        match note.read_by_path(&view.path) {
            Ok(read) => {
                *self = Self::from_read(&read, mode);
            }
            Err(_) => {
                // Fallback: refresh metadata from the write response and keep a
                // clean buffer rebuilt from the body we just submitted.
                self.path = view.path.clone();
                self.note_id = Some(view.id.clone());
                self.title = view.title.clone();
                self.revision = view.revision.clone();
                self.metadata = Some(view.metadata.clone());
                self.freshness = view.freshness;
                self.inactive_reason = view.inactive_reason;
                self.trust = view.trust.clone();
                self.verified_by = view.verified_by;
                self.warnings = view.warnings.clone();
                self.unmanaged = false;
                self.lease = view.lease.clone();
                self.today = view.today;
                self.body_at_load = fallback_body.to_string();
                self.raw_at_load = fallback_body.to_string();
                let newline = self.buffer.newline();
                self.buffer = DocumentBuffer::new(fallback_body, newline, mode);
                self.conflict = None;
                self.external_deleted = false;
            }
        }
        self.conflict = None;
        self.external_deleted = false;
    }

    fn require_managed_id(&self) -> Result<String, String> {
        if self.unmanaged {
            return Err("未纳管笔记不能通过 note 写入：请先在笔记中点击“纳管（adopt）”，修复/补全 frontmatter".to_string());
        }
        match &self.note_id {
            Some(id) => Ok(id.clone()),
            None => Err("未纳管笔记没有稳定 ID，不能通过 note 写入".to_string()),
        }
    }

    /// Submit an update built by the caller (body and/or changed metadata
    /// fields only). Handles `REVISION_CONFLICT` explicitly.
    pub fn save_update(&mut self, note: &NoteService, input: UpdateInput) -> SaveOutcome {
        self.save_update_with_draft(note, input, None)
    }

    fn save_update_with_draft(
        &mut self,
        note: &NoteService,
        input: UpdateInput,
        draft: Option<&MetadataForm>,
    ) -> SaveOutcome {
        if update_is_noop(&input) {
            return SaveOutcome::NoChanges;
        }
        let id = match self.require_managed_id() {
            Ok(id) => id,
            Err(message) => return SaveOutcome::Failed(message),
        };
        let submitted_body = input
            .body
            .clone()
            .unwrap_or_else(|| self.body_at_load.clone());
        let context = WriteContext::human();
        match note.update(&id, &self.revision, input, &context) {
            Ok(view) => {
                let warnings = view.warnings.clone();
                let revision = view.revision.clone();
                self.apply_view_after_write(note, &view, &submitted_body);
                SaveOutcome::Saved { warnings, revision }
            }
            Err(err) if err.code == note_core::ErrorCode::RevisionConflict => {
                match self.make_save_conflict(note, &format_core_error(&err)) {
                    Ok(mut info) => {
                        // Record the exact local metadata draft that was being
                        // saved, so "保留我的副本" can preserve it later.
                        if let Some(form) = draft {
                            info.local_metadata = Some(Box::new(form.clone()));
                            if let Some(current) = self.conflict.as_mut() {
                                current.local_metadata = Some(Box::new(form.clone()));
                            }
                        }
                        SaveOutcome::Conflict(info)
                    }
                    Err(message) => {
                        SaveOutcome::Failed(format!("保存冲突，且无法读取磁盘最新版本：{message}"))
                    }
                }
            }
            Err(err) => SaveOutcome::Failed(format_core_error(&err)),
        }
    }

    /// Save only the changed metadata fields (never rewrites the body).
    pub fn save_metadata(&mut self, note: &NoteService, form: &MetadataForm) -> SaveOutcome {
        let Some(meta) = self.metadata.clone() else {
            return SaveOutcome::Failed("未纳管笔记没有可编辑的元数据；请先纳管".to_string());
        };
        match form.build_update(&meta, None) {
            Ok(input) => self.save_update_with_draft(note, input, Some(form)),
            Err(err) => SaveOutcome::Failed(err),
        }
    }

    /// Save body edits together with changed metadata fields.
    pub fn save_body_and_metadata(
        &mut self,
        note: &NoteService,
        form: &MetadataForm,
    ) -> SaveOutcome {
        let Some(meta) = self.metadata.clone() else {
            return SaveOutcome::Failed("未纳管笔记没有可编辑的元数据；请先纳管".to_string());
        };
        let body = if self.buffer.is_dirty() {
            Some(self.buffer.body())
        } else {
            None
        };
        match form.build_update(&meta, body.as_deref()) {
            Ok(input) => self.save_update_with_draft(note, input, Some(form)),
            Err(err) => SaveOutcome::Failed(err),
        }
    }

    /// Save only body edits (the metadata panel is untouched).
    pub fn save_body(&mut self, note: &NoteService) -> SaveOutcome {
        if !self.buffer.is_dirty() {
            return SaveOutcome::NoChanges;
        }
        let input = UpdateInput {
            body: Some(self.buffer.body()),
            ..UpdateInput::default()
        };
        self.save_update(note, input)
    }

    /// Mark the note verified through the human entry (records `human`).
    pub fn verify_note(&mut self, note: &NoteService, input: VerifyInput) -> SaveOutcome {
        let id = match self.require_managed_id() {
            Ok(id) => id,
            Err(message) => return SaveOutcome::Failed(message),
        };
        let context = WriteContext::human();
        match note.verify(&id, &self.revision, input, &context) {
            Ok(view) => {
                let warnings = view.warnings.clone();
                let revision = view.revision.clone();
                let body = self.body_at_load.clone();
                self.apply_view_after_write(note, &view, &body);
                SaveOutcome::Saved { warnings, revision }
            }
            Err(err) if err.code == note_core::ErrorCode::RevisionConflict => {
                match self.make_save_conflict(note, &format_core_error(&err)) {
                    Ok(info) => SaveOutcome::Conflict(info),
                    Err(message) => {
                        SaveOutcome::Failed(format!("核实冲突，且无法读取磁盘最新版本：{message}"))
                    }
                }
            }
            Err(err) => SaveOutcome::Failed(format_core_error(&err)),
        }
    }

    /// Promote/demote trust through the human entry (records `human`).
    pub fn set_trust(&mut self, note: &NoteService, input: TrustInput) -> SaveOutcome {
        let id = match self.require_managed_id() {
            Ok(id) => id,
            Err(message) => return SaveOutcome::Failed(message),
        };
        let context = WriteContext::human();
        match note.trust(&id, &self.revision, input, &context) {
            Ok(view) => {
                let warnings = view.warnings.clone();
                let revision = view.revision.clone();
                let body = self.body_at_load.clone();
                self.apply_view_after_write(note, &view, &body);
                SaveOutcome::Saved { warnings, revision }
            }
            Err(err) if err.code == note_core::ErrorCode::RevisionConflict => {
                match self.make_save_conflict(note, &format_core_error(&err)) {
                    Ok(info) => SaveOutcome::Conflict(info),
                    Err(message) => SaveOutcome::Failed(format!(
                        "信任评审冲突，且无法读取磁盘最新版本：{message}"
                    )),
                }
            }
            Err(err) => SaveOutcome::Failed(format_core_error(&err)),
        }
    }

    /// Archive (`status: archived`): the note stays in the vault.
    pub fn archive(&mut self, note: &NoteService) -> SaveOutcome {
        let input = UpdateInput {
            status: Some(NoteStatus::Archived),
            ..UpdateInput::default()
        };
        self.save_update(note, input)
    }

    /// Adopt an unmanaged note (human-only GUI entry). Preserves the original
    /// bytes as the body; core assigns id/frontmatter.
    pub fn adopt(&mut self, note: &NoteService, title: Option<&str>) -> Result<(), String> {
        if self.note_id.is_some() && !self.unmanaged {
            return Err("笔记已是纳管状态".to_string());
        }
        let view = note
            .adopt(&self.path, title)
            .map_err(|err| format_core_error(&err))?;
        let body = self.buffer.body();
        self.apply_view_after_write(note, &view, &body);
        Ok(())
    }

    /// Rename / move the note file. Reports per-note backlink update results
    /// exactly as returned by core (partial failure is surfaced, not hidden).
    pub fn move_to(
        &mut self,
        note: &NoteService,
        new_path: &str,
        update_backlinks: bool,
    ) -> MoveOutcome {
        let id = match self.require_managed_id() {
            Ok(id) => id,
            Err(message) => return MoveOutcome::Failed(message),
        };
        let new_path = new_path.trim().to_string();
        if new_path.is_empty() {
            return MoveOutcome::Failed("请输入新的 vault 内相对路径（以 .md 结尾）".to_string());
        }
        let input = MoveInput {
            id,
            expected_revision: self.revision.clone(),
            new_path,
            update_backlinks,
        };
        let context = WriteContext::human();
        match note.move_note(input, &context) {
            Ok(result) => {
                let old_path = result.old_path.clone();
                let new_path = result.new_path.clone();
                let revision = result.revision.clone();
                let backlinks = result.backlinks.clone();
                let warnings = result.warnings.clone();
                let mode = self.buffer.mode();
                match note.read_by_path(&new_path) {
                    Ok(read) => *self = Self::from_read(&read, mode),
                    Err(_) => {
                        // Single-file fallback: use the authoritative move
                        // response instead of scanning the whole vault by id.
                        self.path = new_path.clone();
                        self.note_id = Some(result.id.clone());
                        self.title = result.metadata.title.clone();
                        self.revision = result.revision.clone();
                        self.metadata = Some(result.metadata.clone());
                        self.freshness = result.freshness;
                        self.inactive_reason = result.inactive_reason;
                        self.trust = result.trust.clone();
                        self.verified_by = result.verified_by;
                        self.warnings = result.warnings.clone();
                        self.unmanaged = false;
                        self.today = result.today;
                        self.lease = note.lease_status(&result.id).ok().flatten();
                        self.conflict = None;
                        self.external_deleted = false;
                    }
                }
                MoveOutcome::Moved {
                    old_path,
                    new_path,
                    revision,
                    backlinks,
                    warnings,
                }
            }
            Err(err) if err.code == note_core::ErrorCode::RevisionConflict => {
                match self.make_save_conflict(note, &format_core_error(&err)) {
                    Ok(info) => MoveOutcome::Conflict(info),
                    Err(message) => {
                        MoveOutcome::Failed(format!("移动冲突，且无法读取磁盘最新版本：{message}"))
                    }
                }
            }
            Err(err) => MoveOutcome::Failed(format_core_error(&err)),
        }
    }

    /// Permanently delete the note (no trash, no undo). The caller must have
    /// obtained explicit confirmation; `idempotency_key` is a freshly generated
    /// ULID per confirmed delete.
    pub fn delete_note(&mut self, note: &NoteService, idempotency_key: &str) -> DeleteOutcome {
        let id = match self.require_managed_id() {
            Ok(id) => id,
            Err(message) => return DeleteOutcome::Failed(message),
        };
        let context = WriteContext::human();
        match note.delete(&id, &self.revision, idempotency_key, &context) {
            Ok(result) => DeleteOutcome::Deleted {
                already_deleted: result.already_deleted,
                warnings: result.warnings,
            },
            Err(err) if err.code == note_core::ErrorCode::RevisionConflict => {
                match self.make_save_conflict(note, &format_core_error(&err)) {
                    Ok(info) => DeleteOutcome::Conflict(info),
                    Err(message) => DeleteOutcome::Failed(format!(
                        "删除冲突，且无法读取磁盘最新版本：{message}"
                    )),
                }
            }
            Err(err) => DeleteOutcome::Failed(format_core_error(&err)),
        }
    }

    /// Refresh the active lease summary from the vault.
    pub fn refresh_lease(&mut self, note: &NoteService) {
        let Some(id) = &self.note_id else {
            self.lease = None;
            return;
        };
        if let Ok(lease) = note.lease_status(id) {
            self.lease = lease;
        }
    }

    /// Explicitly take over the note from an AI editor: invalidates any active
    /// lease so old AI tokens are rejected by core, even if revision matches.
    pub fn take_over_lease(&mut self, note: &NoteService) -> Result<LeaseTakeoverResult, String> {
        let id = self.require_managed_id()?;
        let result = note
            .lease_takeover(&id)
            .map_err(|err| format_core_error(&err))?;
        self.refresh_lease(note);
        Ok(result)
    }

    /// Discard all unsaved local edits (back to the loaded/saved body).
    pub fn discard_unsaved(&mut self) {
        self.buffer.revert_all();
    }

    pub fn metadata_form(&self) -> Option<MetadataForm> {
        self.metadata.as_ref().map(MetadataForm::from_metadata)
    }

    pub fn metadata_summary(&self) -> String {
        match &self.metadata {
            Some(meta) => format!(
                "{} · {} · 最后核实 {} · 复核 {} · 失效 {}",
                crate::metadata_form::kind_label(meta.kind),
                crate::metadata_form::status_label(meta.status),
                format_date(meta.verified_at),
                format_date(meta.review_after),
                format_date(meta.expires_at),
            ),
            None => "未纳管笔记（无 frontmatter / 元数据）".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use note_core::model::{CreateInput, Patch};
    use std::fs;
    use tempfile::TempDir;

    fn temp_vault() -> (TempDir, NoteService) {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let cache_root = dir.path().join("cache");
        NoteService::init(&vault, Some("UTC".into()), Some(cache_root.clone())).unwrap();
        let service = NoteService::open_system(&vault, Some(cache_root)).unwrap();
        (dir, service)
    }

    fn create_note(service: &NoteService, title: &str, body: &str) -> (String, String) {
        let created = service
            .create(
                CreateInput {
                    title: title.into(),
                    body: body.into(),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        (created.note.id, created.note.path)
    }

    fn edit_paragraph(session: &mut NoteSession, new_text: &str) {
        session.buffer.set_mode(EditorMode::Wysiwyg);
        if let Some(block) = session.buffer.doc_mut().blocks.first_mut()
            && let crate::markdown_blocks::BlockKind::Paragraph { text } = &mut block.kind
        {
            *text = new_text.to_string();
            block.edited = true;
            return;
        }
        panic!("first block is not a paragraph");
    }

    #[test]
    fn clean_external_change_auto_reloads_while_dirty_change_keeps_buffer() {
        let (dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Note", "original body\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        assert_eq!(session.buffer.body(), "original body\n");

        // Simulate an external editor rewriting the body with the same frontmatter.
        let full_path = dir.path().join("vault").join(&path);
        let raw = fs::read_to_string(&full_path).unwrap();
        let new_raw = raw.replace("original body", "external body");
        fs::write(&full_path, new_raw).unwrap();

        // Clean buffer: auto reload.
        let outcome = session.check_external(&service);
        assert!(
            matches!(outcome, ExternalSyncOutcome::Reloaded { .. }),
            "{outcome:?}"
        );
        assert_eq!(session.buffer.body(), "external body\n");
        assert!(session.conflict.is_none());

        // Edit locally, then another external change: buffer is kept, conflict shown.
        edit_paragraph(&mut session, "local edit");
        let raw = fs::read_to_string(&full_path).unwrap();
        fs::write(
            &full_path,
            raw.replace("external body", "second external body"),
        )
        .unwrap();
        let outcome = session.check_external(&service);
        match outcome {
            ExternalSyncOutcome::Conflict(info) => {
                assert_eq!(info.kind, ConflictKind::ExternalChanged);
                assert_eq!(info.local_body, "local edit\n");
                assert_eq!(info.disk_body, "second external body\n");
                assert!(info.disk_revision.len() > 10);
            }
            other => panic!("expected conflict, got {other:?}"),
        }
        // Local buffer untouched and disk untouched.
        assert_eq!(session.buffer.body(), "local edit\n");
        assert!(
            fs::read_to_string(&full_path)
                .unwrap()
                .contains("second external body")
        );
    }

    #[test]
    fn save_conflict_is_never_silent_and_reload_choice_discards_local() {
        let (_dir, service) = temp_vault();
        let (id, _path) = create_note(&service, "Note", "base body\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();

        // Another writer (AI) updates the note first.
        let view = service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    body: Some("ai body\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        assert_ne!(
            view.revision, session.revision,
            "session still has stale revision"
        );

        edit_paragraph(&mut session, "human local body");
        let outcome = session.save_body(&service);
        match &outcome {
            SaveOutcome::Conflict(info) => {
                assert_eq!(info.kind, ConflictKind::SaveRejected);
                assert_eq!(info.local_body, "human local body\n");
                assert_eq!(info.disk_body, "ai body\n");
                assert_eq!(info.base_body, "base body\n");
                assert!(
                    info.message.contains("REVISION_CONFLICT"),
                    "{}",
                    info.message
                );
            }
            other => panic!("expected save conflict, got {other:?}"),
        }
        // Disk still has the AI version; the human buffer was not written.
        let disk = service.read_by_id(&id).unwrap();
        assert_eq!(disk.body, "ai body\n");
        assert_eq!(session.buffer.body(), "human local body\n");
        assert!(
            matches!(session.save_body(&service), SaveOutcome::Conflict(_)),
            "still guarded"
        );

        // Cancel keeps the conflict and buffer.
        assert_eq!(
            session.resolve_conflict(&service, ConflictChoice::Cancel),
            ConflictResolution::Cancelled
        );
        assert!(session.conflict.is_some());
        assert_eq!(session.buffer.body(), "human local body\n");

        // Reload discards local edits and loads the disk version.
        assert_eq!(
            session.resolve_conflict(&service, ConflictChoice::Reload),
            ConflictResolution::Reloaded
        );
        assert!(session.conflict.is_none());
        assert_eq!(session.buffer.body(), "ai body\n");
        assert_eq!(session.revision, service.read_by_id(&id).unwrap().revision);
        assert!(!session.is_dirty());
    }

    #[test]
    fn keep_mine_as_copy_creates_new_note_and_leaves_original_intact() {
        let (_dir, service) = temp_vault();
        let (id, _path) = create_note(&service, "Conflict Note", "base\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();
        service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    body: Some("other writer body\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        edit_paragraph(&mut session, "my precious local text");
        assert!(matches!(
            session.save_body(&service),
            SaveOutcome::Conflict(_)
        ));

        let resolution = session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy);
        let (copy_id, copy_path) = match resolution {
            ConflictResolution::SavedCopy { note_id, path } => (note_id, path),
            other => panic!("expected saved copy, got {other:?}"),
        };
        assert_ne!(copy_id, id);
        let copy = service.read_by_id(&copy_id).unwrap();
        assert_eq!(copy.body, "my precious local text\n");
        assert!(copy.metadata.as_ref().unwrap().title.contains("冲突副本"));
        assert_eq!(copy.path, copy_path);
        // Original still holds the other writer's content; local edits reloaded away.
        let original = service.read_by_id(&id).unwrap();
        assert_eq!(original.body, "other writer body\n");
        assert!(session.conflict.is_none());
        assert_eq!(session.buffer.body(), "other writer body\n");
    }

    #[test]
    fn metadata_save_sends_only_changed_fields_and_preserves_body() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Meta Note", "body stays exactly\n");
        let mut session = NoteSession::open_by_path(&service, &path, EditorMode::Wysiwyg).unwrap();
        let meta = session.metadata.clone().unwrap();
        let mut form = MetadataForm::from_metadata(&meta);
        // No changes -> NoChanges.
        assert_eq!(
            session.save_metadata(&service, &form),
            SaveOutcome::NoChanges
        );
        form.title = "Renamed".into();
        form.tags = "one, Two, one".into();
        form.review_after = "2030-01-02".into();
        let outcome = session.save_metadata(&service, &form);
        assert!(outcome.is_saved(), "{outcome:?}");
        let read = service.read_by_id(&id).unwrap();
        let meta2 = read.metadata.unwrap();
        assert_eq!(meta2.title, "Renamed");
        assert_eq!(meta2.tags, vec!["one".to_string(), "two".to_string()]);
        assert_eq!(meta2.review_after, NaiveDate::from_ymd_opt(2030, 1, 2));
        assert_eq!(meta2.kind, meta.kind);
        assert_eq!(meta2.status, meta.status);
        assert_eq!(
            read.body, "body stays exactly\n",
            "metadata save must not rewrite the body"
        );
        // Clearing an optional date sends Patch::Null (verified through the saved state).
        let mut form2 = MetadataForm::from_metadata(&meta2);
        form2.review_after.clear();
        form2.superseded_by.clear();
        assert!(session.save_metadata(&service, &form2).is_saved());
        let meta3 = service.read_by_id(&id).unwrap().metadata.unwrap();
        assert_eq!(meta3.review_after, None);
    }

    #[test]
    fn body_and_metadata_save_together_and_verification_records_human() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Combo", "old body\n");
        let mut session = NoteSession::open_by_path(&service, &path, EditorMode::Wysiwyg).unwrap();
        let meta = session.metadata.clone().unwrap();
        assert_eq!(meta.verified_at, None);
        assert_eq!(meta.verified_by, None);
        edit_paragraph(&mut session, "new body");
        let mut form = MetadataForm::from_metadata(&meta);
        form.tags = "fresh".into();
        let outcome = session.save_body_and_metadata(&service, &form);
        assert!(outcome.is_saved(), "{outcome:?}");
        let read = service.read_by_id(&id).unwrap();
        assert_eq!(read.body, "new body\n");
        assert_eq!(
            read.metadata.as_ref().unwrap().tags,
            vec!["fresh".to_string()]
        );

        // Verify via the session: recorded as human; basis stored.
        let outcome = session.verify_note(
            &service,
            VerifyInput {
                verification_basis: Some("manually re-checked".into()),
                review_policy: Some(note_core::config::ReviewPolicy::Fast),
                review_after: Patch::Missing,
                expires_at: Patch::Missing,
            },
        );
        assert!(outcome.is_saved(), "{outcome:?}");
        let read = service.read_by_id(&id).unwrap();
        let meta = read.metadata.unwrap();
        assert_eq!(meta.verified_by, Some(Actor::Human));
        assert!(meta.verified_at.is_some());
        assert_eq!(
            meta.verification_basis.as_deref(),
            Some("manually re-checked")
        );
        assert_eq!(session.verified_by, Some(Actor::Human));
        assert_eq!(session.freshness, FreshnessStatus::Fresh);
    }

    #[test]
    fn verifying_an_expired_note_requires_new_expiry_or_clear() {
        let (_dir, service) = temp_vault();
        let created = service
            .create(
                CreateInput {
                    title: "Expired".into(),
                    body: "old fact\n".into(),
                    verified: true,
                    expires_at: Some(NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        assert_eq!(created.note.freshness, FreshnessStatus::Expired);
        let mut session =
            NoteSession::open_by_id(&service, &created.note.id, EditorMode::Wysiwyg).unwrap();
        // Without expires_at action, core rejects and the error is surfaced.
        let outcome = session.verify_note(
            &service,
            VerifyInput {
                verification_basis: Some("checked".into()),
                review_policy: None,
                review_after: Patch::Missing,
                expires_at: Patch::Missing,
            },
        );
        match outcome {
            SaveOutcome::Failed(message) => assert!(message.contains("INVALID_INPUT"), "{message}"),
            other => panic!("expected failure, got {other:?}"),
        }
        // Clearing expires_at allows verification; the error above left state intact.
        let outcome = session.verify_note(
            &service,
            VerifyInput {
                verification_basis: Some("re-checked and expiry removed".into()),
                review_policy: Some(note_core::config::ReviewPolicy::None),
                review_after: Patch::Missing,
                expires_at: Patch::Null,
            },
        );
        assert!(outcome.is_saved(), "{outcome:?}");
        let read = service.read_by_id(&created.note.id).unwrap();
        assert_eq!(read.freshness, FreshnessStatus::Fresh);
        assert_eq!(read.metadata.unwrap().expires_at, None);
    }

    #[test]
    fn lease_is_visible_and_human_save_or_takeover_invalidates_it() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Leased", "leased body\n");
        let grant = service.lease_acquire(&id, Some(600)).unwrap();

        let mut session = NoteSession::open_by_path(&service, &path, EditorMode::Wysiwyg).unwrap();
        let lease = session
            .lease
            .clone()
            .expect("active lease visible after read");
        let banner = crate::metadata_form::lease_banner_text(&lease);
        assert!(banner.starts_with("AI 正在编辑（到期："), "{banner}");

        // Explicit takeover invalidates the lease for old AI tokens.
        let takeover = session.take_over_lease(&service).unwrap();
        assert!(takeover.invalidated);
        assert!(session.lease.is_none());
        let err = service
            .update(
                &id,
                &session.revision,
                UpdateInput {
                    body: Some("stale ai write\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(Some(grant.token.clone())),
            )
            .unwrap_err();
        assert_eq!(err.code, note_core::ErrorCode::LeaseLost);

        // Acquire a fresh lease; a human save is not blocked and invalidates it too.
        let grant2 = service.lease_acquire(&id, Some(600)).unwrap();
        session.refresh_lease(&service);
        assert!(session.lease.is_some());
        edit_paragraph(&mut session, "human saves while AI lease active");
        let outcome = session.save_body(&service);
        assert!(outcome.is_saved(), "{outcome:?}");
        session.refresh_lease(&service);
        assert!(
            session.lease.is_none(),
            "human save must invalidate the AI lease"
        );
        let err = service
            .update(
                &id,
                &session.revision,
                UpdateInput {
                    body: Some("stale ai write 2\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(Some(grant2.token)),
            )
            .unwrap_err();
        assert_eq!(err.code, note_core::ErrorCode::LeaseLost);
    }

    #[test]
    fn archive_move_and_delete_flow() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Target", "target body\n");
        let (other_id, other_path) = create_note(&service, "Linker", "points to [[Target]]\n");
        assert_ne!(id, other_id);

        // Move + backlink update report.
        let mut session = NoteSession::open_by_path(&service, &path, EditorMode::Wysiwyg).unwrap();
        let moved = session.move_to(&service, "notes/renamed/target.md", true);
        let (old_path, new_path, backlinks) = match moved {
            MoveOutcome::Moved {
                old_path,
                new_path,
                backlinks,
                ..
            } => (old_path, new_path, backlinks),
            other => panic!("expected moved, got {other:?}"),
        };
        assert_eq!(old_path, path);
        assert_eq!(new_path, "notes/renamed/target.md");
        assert_eq!(
            backlinks.updated,
            vec![other_path.clone()],
            "wikilink backlink updated"
        );
        assert!(backlinks.failed.is_empty());
        assert_eq!(session.path, "notes/renamed/target.md");
        let linker = service.read_by_id(&other_id).unwrap();
        assert!(
            linker.body.contains("[[target]]") && !linker.body.contains("[[Target]]"),
            "inbound wikilink was rewritten to the new note name: {}",
            linker.body
        );

        // Move conflict: stale session (someone else edits), target exists error surfaces.
        let _ = service
            .update(
                &id,
                &session.revision,
                UpdateInput {
                    body: Some("changed elsewhere\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        match session.move_to(&service, "notes/other.md", true) {
            MoveOutcome::Conflict(info) => assert_eq!(info.kind, ConflictKind::SaveRejected),
            other => panic!("expected move conflict, got {other:?}"),
        }
        session.resolve_conflict(&service, ConflictChoice::Reload);

        // Archive keeps the note in the vault.
        let outcome = session.archive(&service);
        assert!(outcome.is_saved(), "{outcome:?}");
        let read = service.read_by_id(&id).unwrap();
        assert_eq!(read.metadata.as_ref().unwrap().status, NoteStatus::Archived);
        assert_eq!(read.freshness, FreshnessStatus::Inactive);
        assert_eq!(session.freshness, FreshnessStatus::Inactive);

        // Delete is permanent; idempotency key is a fresh ULID.
        let key = ulid::Ulid::generate().to_string();
        match session.delete_note(&service, &key) {
            DeleteOutcome::Deleted {
                already_deleted, ..
            } => assert!(!already_deleted),
            other => panic!("expected deleted, got {other:?}"),
        }
        assert_eq!(
            service.read_by_id(&id).unwrap_err().code,
            note_core::ErrorCode::NotFound
        );
    }

    #[test]
    fn delete_conflict_does_not_delete_disk_version() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "ToDelete", "body\n");
        let mut session = NoteSession::open_by_path(&service, &path, EditorMode::Wysiwyg).unwrap();
        service
            .update(
                &id,
                &session.revision,
                UpdateInput {
                    body: Some("updated by ai\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        let key = ulid::Ulid::generate().to_string();
        match session.delete_note(&service, &key) {
            DeleteOutcome::Conflict(info) => assert_eq!(info.kind, ConflictKind::SaveRejected),
            other => panic!("expected conflict, got {other:?}"),
        }
        assert!(
            service.read_by_id(&id).is_ok(),
            "note must still exist after rejected delete"
        );
    }

    #[test]
    fn external_move_keeps_revision_and_session_follows_the_new_path() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Moved Externally", "body\n");
        let mut session = NoteSession::open_by_path(&service, &path, EditorMode::Wysiwyg).unwrap();
        let moved = service
            .move_note(
                MoveInput {
                    id: id.clone(),
                    expected_revision: session.revision.clone(),
                    new_path: "notes/elsewhere/moved.md".into(),
                    update_backlinks: true,
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        assert_eq!(moved.new_path, "notes/elsewhere/moved.md");
        let outcome = session.check_external(&service);
        assert!(
            matches!(outcome, ExternalSyncOutcome::Unchanged),
            "{outcome:?}"
        );
        assert_eq!(session.path, "notes/elsewhere/moved.md");
        // Saving still works against the new path with the same revision.
        edit_paragraph(&mut session, "edited after external move");
        let saved = session.save_body(&service);
        assert!(saved.is_saved(), "{saved:?}");
        assert_eq!(
            service.read_by_id(&id).unwrap().body,
            "edited after external move\n"
        );
    }

    #[test]
    fn keep_mine_as_copy_uses_latest_edits_made_after_the_conflict_was_shown() {
        let (_dir, service) = temp_vault();
        let (id, _path) = create_note(&service, "Late Edits", "base\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();
        service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    body: Some("other writer\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        edit_paragraph(&mut session, "first local edit");
        assert!(matches!(
            session.save_body(&service),
            SaveOutcome::Conflict(_)
        ));
        assert_eq!(
            session.resolve_conflict(&service, ConflictChoice::Cancel),
            ConflictResolution::Cancelled
        );
        // Continue editing despite the pending conflict.
        edit_paragraph(&mut session, "latest local edit after cancel");
        // The UI refreshes the stored local copy from the buffer before resolving;
        // emulate that contract here.
        if let Some(info) = session.conflict.as_mut() {
            info.local_body = session.buffer.body();
        }
        let copy = match session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy) {
            ConflictResolution::SavedCopy { note_id, .. } => note_id,
            other => panic!("expected saved copy, got {other:?}"),
        };
        assert_eq!(
            service.read_by_id(&copy).unwrap().body,
            "latest local edit after cancel\n"
        );
        assert_eq!(service.read_by_id(&id).unwrap().body, "other writer\n");
    }

    #[test]
    fn keep_mine_as_copy_uses_metadata_only_draft_and_local_body() {
        let (_dir, service) = temp_vault();
        let (id, _path) = create_note(&service, "Meta Original", "stable body\n");
        let replacement = service
            .create(
                CreateInput {
                    title: "Replacement".into(),
                    body: "replacement body\n".into(),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        let replacement_id = replacement.note.id.clone();
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();
        // Another writer edits only metadata -> our metadata save conflicts.
        service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    summary: Some("other writer summary".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        let mut draft = session.metadata_form().unwrap();
        draft.title = "Local Meta Draft".into();
        draft.summary = "  local summary 本地  ".into();
        draft.kind = NoteKind::Project;
        draft.status = NoteStatus::Deprecated;
        draft.tags = "Alpha, beta，ALPHA".into();
        draft.applies_to = "env-a\nenv-b".into();
        draft.sources = "src-1\nsrc two".into();
        draft.review_after = "2030-01-02".into();
        draft.expires_at = "2030-12-31".into();
        draft.superseded_by = replacement_id.clone();
        // No body edits at all: this is a metadata-only conflict.
        assert!(!session.buffer.is_dirty());
        let outcome = session.save_metadata(&service, &draft);
        let info = match outcome {
            SaveOutcome::Conflict(info) => info,
            other => panic!("expected conflict, got {other:?}"),
        };
        assert_eq!(info.local_body, "stable body\n");
        assert_eq!(info.local_metadata.as_deref(), Some(&draft));
        // Simulate app-level refresh of the snapshot before resolving.
        if let Some(current) = session.conflict.as_mut() {
            current.local_body = session.buffer.body();
            current.local_metadata = Some(Box::new(draft.clone()));
        }
        let resolution = session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy);
        let (copy_id, copy_path) = match resolution {
            ConflictResolution::SavedCopy { note_id, path } => (note_id, path),
            other => panic!("expected saved copy, got {other:?}"),
        };
        let copy = service.read_by_id(&copy_id).unwrap();
        let meta = copy.metadata.as_ref().unwrap();
        assert_eq!(copy.body, "stable body\n", "local body is preserved");
        assert_eq!(copy.path, copy_path);
        assert_eq!(meta.title, "Local Meta Draft（冲突副本）");
        assert_eq!(meta.summary.as_deref(), Some("local summary 本地"));
        assert_eq!(meta.kind, NoteKind::Project);
        assert_eq!(meta.status, NoteStatus::Deprecated);
        assert_eq!(meta.tags, vec!["alpha".to_string(), "beta".to_string()]);
        assert_eq!(
            meta.applies_to,
            vec!["env-a".to_string(), "env-b".to_string()]
        );
        assert_eq!(
            meta.sources,
            vec!["src-1".to_string(), "src two".to_string()]
        );
        assert_eq!(
            meta.review_after,
            Some(NaiveDate::from_ymd_opt(2030, 1, 2).unwrap())
        );
        assert_eq!(
            meta.expires_at,
            Some(NaiveDate::from_ymd_opt(2030, 12, 31).unwrap())
        );
        assert_eq!(meta.superseded_by.as_deref(), Some(replacement_id.as_str()));
        // New copy is unverified/untrusted by default; draft verification state
        // is never fabricated.
        let assert_actor = meta.verified_by;
        assert_eq!(assert_actor, None);
        assert_eq!(
            service
                .read_by_id(&id)
                .unwrap()
                .metadata
                .unwrap()
                .summary
                .as_deref(),
            Some("other writer summary"),
            "original keeps other writer's disk version"
        );
        assert!(session.conflict.is_none());
        assert_eq!(
            session.metadata.as_ref().unwrap().summary.as_deref(),
            Some("other writer summary")
        );
        assert_eq!(session.buffer.body(), "stable body\n");
    }

    #[test]
    fn keep_mine_as_copy_preserves_body_and_metadata_draft_together() {
        let (_dir, service) = temp_vault();
        let (id, _path) = create_note(&service, "Combo", "base body\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();
        service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    body: Some("other writer combo body\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        edit_paragraph(&mut session, "my combined local body");
        let mut draft = session.metadata_form().unwrap();
        draft.title = "Combo Local Title".into();
        draft.summary = "combo summary".into();
        draft.kind = NoteKind::Log;
        draft.tags = "combo, 本地".into();
        draft.applies_to = "repo-combo".into();
        draft.sources = "https://example.invalid/source".into();
        draft.review_after = "2031-03-04".into();
        draft.expires_at = "2031-12-31".into();
        let outcome = session.save_body_and_metadata(&service, &draft);
        let info = match outcome {
            SaveOutcome::Conflict(info) => info,
            other => panic!("expected conflict, got {other:?}"),
        };
        assert_eq!(info.local_body, "my combined local body\n");
        assert_eq!(info.local_metadata.as_deref(), Some(&draft));
        // Use the unrefreshed session state on purpose: save_body_and_metadata
        // itself must have stamped the exact draft that was being saved.
        let resolution = session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy);
        let copy_id = match resolution {
            ConflictResolution::SavedCopy { note_id, .. } => note_id,
            other => panic!("expected saved copy, got {other:?}"),
        };
        let copy = service.read_by_id(&copy_id).unwrap();
        let meta = copy.metadata.as_ref().unwrap();
        assert_eq!(copy.body, "my combined local body\n");
        assert_eq!(meta.title, "Combo Local Title（冲突副本）");
        assert_eq!(meta.summary.as_deref(), Some("combo summary"));
        assert_eq!(meta.kind, NoteKind::Log);
        assert_eq!(meta.tags, vec!["combo".to_string(), "本地".to_string()]);
        assert_eq!(meta.applies_to, vec!["repo-combo".to_string()]);
        assert_eq!(
            meta.sources,
            vec!["https://example.invalid/source".to_string()]
        );
        assert_eq!(
            meta.review_after,
            Some(NaiveDate::from_ymd_opt(2031, 3, 4).unwrap())
        );
        assert_eq!(
            meta.expires_at,
            Some(NaiveDate::from_ymd_opt(2031, 12, 31).unwrap())
        );
        assert_eq!(
            service.read_by_id(&id).unwrap().body,
            "other writer combo body\n"
        );
        assert_eq!(session.buffer.body(), "other writer combo body\n");
        assert!(session.conflict.is_none());
    }

    #[test]
    fn invalid_metadata_draft_date_blocks_copy_and_keeps_conflict_and_draft() {
        let (_dir, service) = temp_vault();
        let (id, _path) = create_note(&service, "Bad Draft", "base\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();
        service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    body: Some("other writer\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        edit_paragraph(&mut session, "local kept");
        assert!(matches!(
            session.save_body(&service),
            SaveOutcome::Conflict(_)
        ));
        let mut draft = session.metadata_form().unwrap();
        draft.review_after = "2030-13-40".into();
        if let Some(current) = session.conflict.as_mut() {
            current.local_metadata = Some(Box::new(draft.clone()));
        }
        match session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy) {
            ConflictResolution::Failed(err) => assert!(err.contains("review_after"), "{err}"),
            other => panic!("expected invalid draft failure, got {other:?}"),
        }
        assert!(session.conflict.is_some(), "conflict must stay pending");
        assert_eq!(session.buffer.body(), "local kept\n");
        assert_eq!(
            session.conflict.as_ref().unwrap().local_metadata.as_deref(),
            Some(&draft),
            "draft is not discarded on validation failure"
        );
    }

    #[test]
    fn saved_copy_reports_incomplete_metadata_when_draft_superseded_by_is_invalid() {
        let (_dir, service) = temp_vault();
        let (id, _path) = create_note(&service, "Bad Supersede", "base\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();
        service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    body: Some("other writer supersede\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        edit_paragraph(&mut session, "local copy body");
        assert!(matches!(
            session.save_body(&service),
            SaveOutcome::Conflict(_)
        ));
        let mut draft = session.metadata_form().unwrap();
        draft.summary = "partial copy summary".into();
        draft.superseded_by = "01MISSINGMISSINGMISSING00".into();
        if let Some(current) = session.conflict.as_mut() {
            current.local_metadata = Some(Box::new(draft.clone()));
        }
        match session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy) {
            ConflictResolution::SavedCopyIncomplete {
                note_id,
                path,
                error,
            } => {
                assert!(error.contains("superseded_by"), "{error}");
                let copy = service.read_by_id(&note_id).unwrap();
                assert_eq!(copy.path, path);
                assert_eq!(copy.body, "local copy body\n");
                assert_eq!(
                    copy.metadata.as_ref().unwrap().summary.as_deref(),
                    Some("partial copy summary")
                );
            }
            other => panic!("expected SavedCopyIncomplete, got {other:?}"),
        }
        // The conflict and local draft/body are kept for the user to correct.
        assert!(session.conflict.is_some());
        assert_eq!(session.buffer.body(), "local copy body\n");
        assert_eq!(
            session
                .conflict
                .as_ref()
                .and_then(|c| c.local_metadata.as_ref())
                .map(|f| f.summary.as_str()),
            Some("partial copy summary")
        );
    }

    #[test]
    fn saved_copy_reload_failure_is_reported_and_conflict_is_kept() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Vanishing Original", "base\n");
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        let base_rev = session.revision.clone();
        service
            .update(
                &id,
                &base_rev,
                UpdateInput {
                    body: Some("other writer body\n".into()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .unwrap();
        edit_paragraph(&mut session, "local body before external delete");
        assert!(matches!(
            session.save_body(&service),
            SaveOutcome::Conflict(_)
        ));
        // Race: the original file is deleted on disk before the user resolves
        // the conflict with "keep my copy".
        std::fs::remove_file(service.vault_root.join(&path)).unwrap();
        let resolution = session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy);
        let (copy_id, copy_path, error) = match resolution {
            ConflictResolution::SavedCopyReloadFailed {
                note_id,
                path,
                error,
            } => (note_id, path, error),
            other => panic!("expected SavedCopyReloadFailed, got {other:?}"),
        };
        assert!(
            error.contains("NOT_FOUND") || error.contains("不存在"),
            "reload error must be surfaced: {error}"
        );
        let copy = service.read_by_id(&copy_id).unwrap();
        assert_eq!(copy.path, copy_path);
        assert_eq!(copy.body, "local body before external delete\n");
        // Conflict state and local buffer are kept; nothing pretends the
        // original was reloaded.
        assert!(session.conflict.is_some());
        assert_eq!(session.buffer.body(), "local body before external delete\n");
        assert_eq!(session.path, path);
        assert!(!service.vault_root.join(&path).exists());
    }

    #[test]
    fn same_revision_refresh_updates_all_derived_fields_without_touching_dirty_buffer() {
        let (_dir, service) = temp_vault();
        let (id, path) = create_note(&service, "Day Rollover", "rolled body\n");
        let grant = service.lease_acquire(&id, Some(600)).unwrap();
        let lease_id = grant.id.clone();
        let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
        assert_eq!(
            session.lease.as_ref().map(|l| l.id.as_str()),
            Some(lease_id.as_str())
        );
        edit_paragraph(&mut session, "dirty local edit survives rollover");
        assert!(session.buffer.is_dirty());
        let mut read = service.read_by_path(&path).unwrap();
        assert_eq!(read.revision, session.revision);
        let later = read.today + chrono::Duration::days(400);
        read.today = later;
        read.freshness = FreshnessStatus::Expired;
        read.inactive_reason = Some(InactiveReason::Deprecated);
        read.trust.effective = note_core::model::TrustState::Untrusted;
        read.trust.declared = note_core::model::TrustState::Trusted;
        read.trust.reviewed_by = Some(Actor::Ai);
        read.trust.review_basis = Some("synthetic AI basis".into());
        read.trust.invalid_reason = Some(note_core::model::TrustInvalidReason::BodyChanged);
        read.verified_by = Some(Actor::Human);
        read.warnings = vec![
            "EXPIRED: synthetic".to_string(),
            "TRUST INVALIDATED: synthetic".to_string(),
        ];
        session.apply_same_revision_read(&read);
        assert_eq!(session.today, later);
        assert_eq!(session.freshness, FreshnessStatus::Expired);
        assert_eq!(session.inactive_reason, Some(InactiveReason::Deprecated));
        assert_eq!(session.trust, read.trust);
        assert_eq!(session.verified_by, Some(Actor::Human));
        assert_eq!(session.warnings, read.warnings);
        assert_eq!(session.metadata, read.metadata);
        assert_eq!(
            session.lease.as_ref().map(|l| l.id.as_str()),
            Some(lease_id.as_str())
        );
        assert_eq!(session.path, path);
        assert_eq!(session.revision, read.revision);
        // Local unsaved edits and the load baseline are untouched.
        assert!(session.buffer.is_dirty());
        assert_eq!(
            session.buffer.body(),
            "dirty local edit survives rollover\n"
        );
        assert_eq!(session.body_at_load, "rolled body\n");
    }
}
