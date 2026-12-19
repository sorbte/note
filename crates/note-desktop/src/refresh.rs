//! Background refresh worker: full-vault list/review/graph/backlinks
//! recomputation and search run on a dedicated thread so the egui UI thread
//! only submits requests and polls results.
//!
//! * Requests carry a monotonically increasing generation and the vault root.
//! * The worker coalesces queued work: only the newest pending base request and
//!   the newest pending list request survive; a base job always runs before a
//!   list job.
//! * The UI only applies a result whose generation and vault root still match
//!   the latest submitted request, so stale results never overwrite newer state
//!   or a newly selected note.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use note_core::service::{BacklinksResult, NoteService};

use crate::browse::{self, ListPage, ListQuery, NoteListItem, ReviewResult};
use crate::session::format_core_error;

/// Which note the backlinks panel should describe for a base refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BacklinksTarget {
    /// Stable note id, when the open note is managed.
    pub note_id: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct BaseRequest {
    pub generation: u64,
    pub vault_root: PathBuf,
    pub backlinks_target: Option<BacklinksTarget>,
    /// When true the worker runs `note.reindex()` (derived cache only) before
    /// gathering fresh data.
    pub reindex: bool,
}

#[derive(Debug, Clone)]
pub struct ListRequest {
    pub generation: u64,
    pub vault_root: PathBuf,
    pub query: ListQuery,
}

/// Result of a base refresh: full note list (all trust/freshness states), the
/// review/doctor snapshot (which carries the refreshed link graph) and the
/// backlinks for the requested target note.
#[derive(Debug, Clone)]
pub struct BaseResult {
    pub generation: u64,
    pub vault_root: PathBuf,
    pub all_items: Vec<NoteListItem>,
    pub all_error: Option<String>,
    pub all_warnings: Vec<String>,
    pub review: ReviewResult,
    pub backlinks: Option<BacklinksResult>,
    pub backlinks_error: Option<String>,
    pub backlinks_target: Option<BacklinksTarget>,
    pub reindex_message: Option<Result<String, String>>,
}

/// Result of a search/list refresh.
#[derive(Debug, Clone)]
pub struct ListResult {
    pub generation: u64,
    pub vault_root: PathBuf,
    pub page: ListPage,
}

#[derive(Debug, Clone)]
pub enum WorkerRequest {
    Base(BaseRequest),
    List(ListRequest),
}

#[derive(Debug, Clone)]
pub enum WorkerResult {
    // Boxed so the channel message enum stays small (`BaseResult` carries the
    // full review/doctor/link-graph snapshot).
    Base(Box<BaseResult>),
    List(Box<ListResult>),
}

/// Non-blocking poll result of the worker channel.
#[derive(Debug, Clone)]
pub enum PollOutcome {
    Result(WorkerResult),
    Empty,
    Disconnected,
}

/// Compute a base refresh synchronously. Used by the worker thread and as a
/// degraded fallback only if spawning the worker thread failed.
pub fn run_base_job(note: &NoteService, request: &BaseRequest) -> BaseResult {
    let reindex_message = if request.reindex {
        Some(match note.reindex() {
            Ok(status) => Ok(format!(
                "索引已重建（仅派生缓存）：generation {}，文档 {}，manifest {}",
                status.generation, status.documents, status.manifest_entries
            )),
            Err(err) => Err(format!("重建索引失败：{}", format_core_error(&err))),
        })
    } else {
        None
    };
    // Reconcile once for the graph, then derive the full list, review items and
    // backlinks from that same snapshot. If the graph cannot be produced, keep
    // the previous independent fallbacks so doctor may still return a report.
    let (graph_result, all_items, all_error, all_warnings, review) = match note.graph() {
        Ok(graph) => {
            let all = browse::collect_all_items_with_graph(note, &graph);
            let review = browse::review_from_service_with_graph(note, &graph);
            (Ok(graph), all.items, all.error, all.warnings, review)
        }
        Err(err) => {
            let all = browse::collect_all_items(note);
            let review = browse::review_from_service(note);
            (Err(err), all.items, all.error, all.warnings, review)
        }
    };
    let (backlinks, backlinks_error) = match &request.backlinks_target {
        Some(target) => match &target.note_id {
            Some(id) => match &graph_result {
                Ok(graph) => match note_core::service::backlinks_from_graph(graph, id, None) {
                    Ok(result) => (Some(result), None),
                    Err(err) => (None, Some(format_core_error(&err))),
                },
                Err(_) => match note.backlinks(id, None) {
                    Ok(result) => (Some(result), None),
                    Err(err) => (None, Some(format_core_error(&err))),
                },
            },
            // Unmanaged notes have no stable id -> no backlinks target.
            None => (None, None),
        },
        None => (None, None),
    };
    BaseResult {
        generation: request.generation,
        vault_root: request.vault_root.clone(),
        all_items,
        all_error,
        all_warnings,
        review,
        backlinks,
        backlinks_error,
        backlinks_target: request.backlinks_target.clone(),
        reindex_message,
    }
}

/// Compute a search/list refresh synchronously (worker thread path).
pub fn run_list_job(note: &NoteService, request: &ListRequest) -> ListResult {
    let page = browse::list_notes(note, &request.query);
    ListResult {
        generation: request.generation,
        vault_root: request.vault_root.clone(),
        page,
    }
}

/// Pure local filtering/sorting against the cached full item list, used for
/// empty search text (cheap; no filesystem access) so filter changes are
/// instant while search still runs in the worker.
pub fn build_local_list(
    all_items: &[NoteListItem],
    all_error: Option<&str>,
    all_warnings: &[String],
    query: &ListQuery,
) -> ListPage {
    if let Some(error) = all_error {
        return ListPage {
            error: Some(error.to_string()),
            ..ListPage::default()
        };
    }
    let items = browse::filter_and_sort(all_items.to_vec(), query, None);
    ListPage {
        items,
        total_before_filter: all_items.len(),
        error: None,
        warnings: all_warnings.to_vec(),
        omitted: browse::hidden_counts(all_items),
    }
}

/// True only when a base result still belongs to the latest request and vault.
pub fn base_result_is_current(
    result_generation: u64,
    latest_generation: u64,
    result_vault: &Path,
    current_vault: &Path,
) -> bool {
    result_generation > 0 && result_generation == latest_generation && result_vault == current_vault
}

/// True only when a list result still belongs to the latest request and vault.
pub fn list_result_is_current(
    result_generation: u64,
    latest_generation: u64,
    result_vault: &Path,
    current_vault: &Path,
) -> bool {
    result_generation > 0 && result_generation == latest_generation && result_vault == current_vault
}

fn worker_loop(
    note: NoteService,
    rx: Receiver<WorkerRequest>,
    tx: Sender<WorkerResult>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    let mut pending_base: Option<BaseRequest> = None;
    let mut pending_list: Option<ListRequest> = None;
    let wake_ui = |wake: &Option<Arc<dyn Fn() + Send + Sync>>| {
        if let Some(wake) = wake {
            wake();
        }
    };
    loop {
        if pending_base.is_none() && pending_list.is_none() {
            match rx.recv() {
                Ok(WorkerRequest::Base(request)) => pending_base = Some(request),
                Ok(WorkerRequest::List(request)) => pending_list = Some(request),
                Err(_) => break,
            }
        }
        // Coalesce everything already queued: newest per kind wins.
        while let Ok(request) = rx.try_recv() {
            match request {
                WorkerRequest::Base(base) => pending_base = Some(base),
                WorkerRequest::List(list) => pending_list = Some(list),
            }
        }
        if let Some(base) = pending_base.take() {
            let result = run_base_job(&note, &base);
            if tx.send(WorkerResult::Base(Box::new(result))).is_err() {
                break;
            }
            wake_ui(&wake);
            continue;
        }
        // Absorb requests that arrived while we were about to start the list
        // job; a fresh base request must run first.
        while let Ok(request) = rx.try_recv() {
            match request {
                WorkerRequest::Base(base) => pending_base = Some(base),
                WorkerRequest::List(list) => pending_list = Some(list),
            }
        }
        if pending_base.is_some() {
            continue;
        }
        if let Some(list) = pending_list.take() {
            let result = run_list_job(&note, &list);
            if tx.send(WorkerResult::List(Box::new(result))).is_err() {
                break;
            }
            wake_ui(&wake);
        }
    }
}

/// Handle to the background refresh thread. Dropping it closes the request
/// channel and joins the worker (so no thread keeps reading a vault while it is
/// being torn down after exit).
pub struct RefreshWorker {
    tx: Option<Sender<WorkerRequest>>,
    rx: Receiver<WorkerResult>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for RefreshWorker {
    fn drop(&mut self) {
        // Closing the request channel lets the worker finish its current job
        // and exit its loop; joining avoids background reads after shutdown.
        self.tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl RefreshWorker {
    /// Spawn the worker thread with a cloned [`NoteService`]. `wake` is called
    /// after each result is sent (the app passes `ctx.request_repaint()`).
    pub fn spawn(
        note: NoteService,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<Self, String> {
        let (request_tx, request_rx) = mpsc::channel::<WorkerRequest>();
        let (result_tx, result_rx) = mpsc::channel::<WorkerResult>();
        let handle = thread::Builder::new()
            .name("note-refresh".to_string())
            .spawn(move || worker_loop(note, request_rx, result_tx, wake))
            .map_err(|err| format!("启动后台刷新线程失败：{err}"))?;
        Ok(Self {
            tx: Some(request_tx),
            rx: result_rx,
            handle: Some(handle),
        })
    }

    fn sender(&self) -> Result<&Sender<WorkerRequest>, String> {
        self.tx
            .as_ref()
            .ok_or_else(|| "后台刷新线程已退出".to_string())
    }

    pub fn submit_base(&self, request: BaseRequest) -> Result<(), String> {
        self.sender()?
            .send(WorkerRequest::Base(request))
            .map_err(|_| "后台刷新线程已退出".to_string())
    }

    pub fn submit_list(&self, request: ListRequest) -> Result<(), String> {
        self.sender()?
            .send(WorkerRequest::List(request))
            .map_err(|_| "后台刷新线程已退出".to_string())
    }

    /// Non-blocking poll for the next worker result.
    pub fn poll(&self) -> PollOutcome {
        match self.rx.try_recv() {
            Ok(result) => PollOutcome::Result(result),
            Err(TryRecvError::Empty) => PollOutcome::Empty,
            Err(TryRecvError::Disconnected) => PollOutcome::Disconnected,
        }
    }

    /// Blocking receive with timeout. Tests use this to pump results without
    /// polling; production code only uses [`Self::poll`].
    pub fn recv_timeout(&self, timeout: std::time::Duration) -> Option<WorkerResult> {
        self.rx.recv_timeout(timeout).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::ListQuery;
    use note_core::model::{Actor, CreateInput};
    use note_core::service::NoteService;
    use std::time::Duration;
    use tempfile::TempDir;

    fn temp_vault() -> (TempDir, NoteService) {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let cache_root = dir.path().join("cache");
        NoteService::init(&vault, Some("UTC".into()), Some(cache_root.clone())).unwrap();
        let service = NoteService::open_system(&vault, Some(cache_root)).unwrap();
        (dir, service)
    }

    fn create(service: &NoteService, title: &str, body: &str) -> (String, String) {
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

    #[test]
    fn stale_result_guards_check_generation_and_vault() {
        let vault_a = Path::new("/vault-a");
        let vault_b = Path::new("/vault-b");
        assert!(base_result_is_current(3, 3, vault_a, vault_a));
        assert!(list_result_is_current(2, 2, vault_a, vault_a));
        // Old generation must never be applied, even for the same vault.
        assert!(!base_result_is_current(2, 3, vault_a, vault_a));
        assert!(!list_result_is_current(1, 2, vault_a, vault_a));
        // Zero is "nothing requested yet".
        assert!(!base_result_is_current(0, 0, vault_a, vault_a));
        assert!(!list_result_is_current(0, 0, vault_a, vault_a));
        // A result computed for another vault must never be applied.
        assert!(!base_result_is_current(3, 3, vault_b, vault_a));
        assert!(!list_result_is_current(2, 2, vault_b, vault_a));
    }

    #[test]
    fn worker_runs_base_and_list_jobs_for_real_vault() {
        let (_dir, service) = temp_vault();
        let (id, path) = create(&service, "Alpha Note", "ownership and alpha body\n");
        create(&service, "Beta Note", "unrelated beta body\n");
        let worker = RefreshWorker::spawn(service.clone(), None).unwrap();
        worker
            .submit_base(BaseRequest {
                generation: 1,
                vault_root: service.vault_root.clone(),
                backlinks_target: Some(BacklinksTarget {
                    note_id: Some(id.clone()),
                    path: path.clone(),
                }),
                reindex: false,
            })
            .unwrap();
        let base = match worker.recv_timeout(Duration::from_secs(20)) {
            Some(WorkerResult::Base(base)) => base,
            other => panic!("expected base result, got {other:?}"),
        };
        assert_eq!(base.generation, 1);
        assert_eq!(base.vault_root, service.vault_root);
        assert!(base.all_error.is_none(), "{:?}", base.all_error);
        assert_eq!(base.all_items.len(), 2);
        assert!(
            base.review.graph.is_some(),
            "review carries refreshed link graph"
        );
        assert!(
            base.backlinks.as_ref().is_some_and(|b| b.target_id == id),
            "backlinks computed off the UI thread: {:?}",
            base.backlinks
        );
        assert!(base.reindex_message.is_none());

        let query = ListQuery {
            text: "ownership".into(),
            // The fixture note is unverified/untrusted, so search must
            // explicitly opt into review mode to see it.
            review_mode: true,
            trust: crate::browse::TrustFilter::All,
            ..ListQuery::default()
        };
        worker
            .submit_list(ListRequest {
                generation: 7,
                vault_root: service.vault_root.clone(),
                query: query.clone(),
            })
            .unwrap();
        let list = match worker.recv_timeout(Duration::from_secs(20)) {
            Some(WorkerResult::List(list)) => list,
            other => panic!("expected list result, got {other:?}"),
        };
        assert_eq!(list.generation, 7);
        assert_eq!(list.page.items.len(), 1, "{:?}", list.page.items);
        assert_eq!(list.page.items[0].title, "Alpha Note");
        assert!(list.page.error.is_none());
    }

    #[test]
    fn worker_coalesces_to_latest_requests_and_keeps_base_before_list() {
        let (_dir, service) = temp_vault();
        create(&service, "Gamma", "gamma body\n");
        let worker = RefreshWorker::spawn(service.clone(), None).unwrap();
        // Flood both kinds without waiting: the newest generation of each kind
        // must be the one that is eventually delivered (older ones coalesced).
        let mut last_list_query = ListQuery::default();
        for generation in 1..=12u64 {
            let query = ListQuery {
                text: if generation == 12 {
                    "gamma".into()
                } else {
                    format!("missing-token-{generation}")
                },
                review_mode: true,
                trust: crate::browse::TrustFilter::All,
                ..ListQuery::default()
            };
            last_list_query = query.clone();
            worker
                .submit_list(ListRequest {
                    generation: 100 + generation,
                    vault_root: service.vault_root.clone(),
                    query,
                })
                .unwrap();
            if generation % 3 == 0 {
                worker
                    .submit_base(BaseRequest {
                        generation,
                        vault_root: service.vault_root.clone(),
                        backlinks_target: None,
                        reindex: false,
                    })
                    .unwrap();
            }
        }
        let mut saw_base_generation = None;
        let mut saw_final_list = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while (saw_base_generation != Some(12) || !saw_final_list)
            && std::time::Instant::now() < deadline
        {
            match worker.recv_timeout(Duration::from_millis(500)) {
                Some(WorkerResult::Base(base)) => {
                    assert!(
                        saw_base_generation.is_none_or(|old| old < base.generation),
                        "base generations must not go backwards"
                    );
                    saw_base_generation = Some(base.generation);
                }
                Some(WorkerResult::List(list)) => {
                    if list.generation == 112 {
                        assert!(
                            list.page.items.iter().any(|i| i.title == "Gamma"),
                            "latest list query must be the one delivered"
                        );
                        saw_final_list = true;
                    }
                }
                None => continue,
            }
        }
        assert_eq!(
            saw_base_generation,
            Some(12),
            "latest base request must be delivered even if older ones are coalesced"
        );
        assert!(saw_final_list, "latest list request must be delivered");
        assert_eq!(
            build_local_list(&[], None, &[], &last_list_query)
                .items
                .len(),
            0
        );
    }
}
