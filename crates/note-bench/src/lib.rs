//! Reproducible synthetic workload for M5.
//!
//! The generated vault is deliberately labelled as synthetic. It exercises the
//! same public `note-core` / `note-desktop` paths as a real vault without
//! claiming to represent any particular user's notes or queries. All notes have
//! deterministic ids, paths, timestamps, trust state and content.

use std::fs;
use std::hint::black_box;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use note_core::clock::FixedClock;
use note_core::index::open_current_cache;
use note_core::markdown::NewlineStyle;
use note_core::markdown::render_note;
use note_core::model::{
    Actor, NoteKind, NoteMetadata, NoteStatus, TrustState, body_digest, normalize_tags,
};
use note_core::search::{SearchInput, search_in_generation};
use note_core::service::NoteService;
use note_desktop::browse::{self, ListQuery};
use note_desktop::refresh::{self, BacklinksTarget, BaseRequest};
use serde::Serialize;
use tempfile::TempDir;
use ulid::Ulid;

pub const BENCHMARK_VERSION: &str = "m5-bench-v1";
pub const FIXED_NOW_RFC3339: &str = "2026-12-19T12:00:00Z";
pub const DEFAULT_NOTES: usize = 2_000;
pub const DEFAULT_REPEATS: usize = 7;
pub const DEFAULT_REBUILD_SAMPLES: usize = 3;
pub const SEARCH_LIMIT: usize = 8;

const TOPICS: [&str; 16] = [
    "索引", "并发", "检索", "配置", "网络", "备份", "测试", "监控", "事务", "存储", "解析", "调度",
    "加密", "部署", "性能", "同步",
];

/// A generated vault plus the temporary directory that owns it.
pub struct PreparedCorpus {
    _temp: TempDir,
    pub service: NoteService,
    pub bytes: u64,
}

impl PreparedCorpus {
    pub fn root(&self) -> &std::path::Path {
        self._temp.path()
    }
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("fixed benchmark date is valid")
}

fn created_at(i: usize) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0)
        .single()
        .expect("fixed benchmark timestamp is valid")
        + Duration::minutes(i as i64)
}

/// Vault-relative deterministic path of synthetic note `i`.
pub fn note_path(i: usize) -> String {
    format!("notes/topic-{:02}/note-{i:05}.md", i % 16)
}

fn note_title(i: usize) -> String {
    let topic = TOPICS[i % TOPICS.len()];
    match i {
        0 => "端口占用排查记录".to_string(),
        1 => "别名命中样本".to_string(),
        2 => "摘要命中样本".to_string(),
        3 => "缓存失效与一致性方案".to_string(),
        4 => "note_index_rebuild_v2 索引重建流程".to_string(),
        5 => "项目类检索目标".to_string(),
        6 => "未信任样本".to_string(),
        7 => "过期样本".to_string(),
        8 => "归档样本".to_string(),
        9 => "标签过滤目标".to_string(),
        10 => "分布式锁实现".to_string(),
        _ => format!("{topic} 工程笔记 {i:05}"),
    }
}

fn note_body(i: usize) -> String {
    let topic = TOPICS[i % TOPICS.len()];
    let adjacent = TOPICS[(i + 5) % TOPICS.len()];
    let mut body = String::new();
    body.push_str(&format!(
        "这是可复现性能基准的合成工程笔记，编号 {i:05}，主题为{topic}。\
This synthetic document belongs to a local system benchmark and does not describe any real user. \
文档只用于本项目的基准与回归，不描述任何真实用户资料。\n\n"
    ));
    body.push_str(
        "## 背景\n\n知识，应当保存在普通 Markdown 文件中，便于直接阅读、备份与迁移。\
系统会在本地维护文档、链接、标签与时间信息。索引是可删除、可重建的派生缓存，不应成为第二份真源。\
搜索前按需对账，写入后保留稳定的版本摘要，正文与派生数据之间出现差异时以 Markdown 为准。\n\n",
    );
    body.push_str("## 记录\n\n");
    for section in 0..5 {
        let other = TOPICS[(i + section + 3) % TOPICS.len()];
        body.push_str(&format!(
            "{}. 第 {section} 条合成记录 {i:05}-{section} 用于覆盖{topic}、{adjacent}与{other}等主题词。\
该条目由固定编号生成，包含中文、English words、链接和一小段代码示例，便于比较不同检索词、过滤条件与结果排序。\n",
            section + 1
        ));
    }
    body.push_str(&format!(
        "\n## 命令示例\n\n```text\nnote search --query \"{topic}-sample-{i:05}\"\nnote doctor --check\n```\n"
    ));
    match i {
        0 => body.push_str(
            "\n## 端口排障\n\n出现 EADDRINUSE 时先检查监听端口。\n\n```sh\ncargo test --workspace\nEADDRINUSE=1 note doctor --check\n```\n",
        ),
        3 => body.push_str(
            "\n补充说明：缓存失效与一致性需要结合版本校验与重新评审，避免把旧内容当作当前事实。\n",
        ),
        4 => body.push_str(
            "\n内部流程标识 note_index_rebuild_v2；重建只替换派生缓存，不改写 Markdown。\n",
        ),
        5 => body.push_str("\n项目标识：projectuniq5516。\n"),
        6 => body.push_str("\n未信任样本标记：untrusteduniq6612。\n"),
        7 => body.push_str("\n过期样本标记：expireduniq7713。\n"),
        8 => body.push_str("\n归档样本标记：archiveduniq8814。\n"),
        9 => body.push_str("\n标签样本标记：taggeduniq9915。\n"),
        _ => {}
    }
    if i > 0 {
        body.push_str(&format!("\n## 关联\n\n参见 [[note-{:05}]]。\n", i - 1));
    }
    body
}

fn generated_document(i: usize) -> (NoteMetadata, String) {
    let created = created_at(i);
    let id = Ulid::from_parts(1_700_000_000_000 + i as u64, i as u128 + 1).to_string();
    let topic = TOPICS[i % TOPICS.len()];
    let body = note_body(i);
    let mut metadata = NoteMetadata::new(id, note_title(i), created);
    metadata.updated_at = created + Duration::hours(1);
    metadata.summary = Some(format!("{topic} 主题摘要：合成样本 {i:05} 的核心记录。"));
    metadata.kind = match i {
        5 => NoteKind::Project,
        _ => match i % 3 {
            0 => NoteKind::Knowledge,
            1 => NoteKind::Project,
            _ => NoteKind::Log,
        },
    };
    metadata.verified_at = Some(date(2026, 12, 1));
    metadata.verified_by = Some(Actor::Human);
    metadata.verification_basis = Some("synthetic benchmark fixture".to_string());
    metadata.review_after = Some(date(2027, 12, 1));
    metadata.expires_at = Some(if i == 7 || i % 20 == 7 {
        date(2026, 11, 1)
    } else {
        date(2027, 12, 31)
    });
    if i == 8 || i % 25 == 8 {
        metadata.status = NoteStatus::Archived;
    }
    let mut tags = vec![topic.to_string()];
    if i.is_multiple_of(4) {
        tags.push("ops".to_string());
    } else if i % 4 == 1 {
        tags.push("rust".to_string());
    }
    if i == 9 {
        tags.push("benchmark-tag".to_string());
    }
    metadata.tags = normalize_tags(tags);
    if i == 1 {
        metadata.aliases = vec!["PhoenixAlias7741".to_string()];
    }
    if i == 2 {
        metadata.summary = Some("summarymarker5521 仅摘要出现的合成标记。".to_string());
    }
    // Indices 6/7/8 already exercise untrusted, expired and archived states.
    // Other notes in the same residue classes make the filters broad enough to
    // measure omitted-count paths without changing the deterministic anchors.
    let untrusted = i == 6 || i % 20 == 6;
    if !untrusted {
        metadata.trust = TrustState::Trusted;
        metadata.trust_reviewed_by = Some(Actor::Human);
        metadata.trust_reviewed_at = Some(created + Duration::minutes(30));
        metadata.trust_review_basis = Some("synthetic benchmark review".to_string());
        metadata.trust_body_digest = Some(body_digest(&body));
    }
    (metadata, body)
}

/// Create a deterministic vault with `note_count` notes (minimum 96) and open
/// a `NoteService` pinned to `FIXED_NOW_RFC3339`. The returned service has not
/// built its cache yet; callers normally call `reindex()` before measuring.
pub fn prepare_corpus(note_count: usize) -> PreparedCorpus {
    assert!(
        note_count >= 96,
        "benchmark corpus needs at least 96 notes to include all quality anchors"
    );
    let temp = tempfile::tempdir().expect("create benchmark temp dir");
    let vault = temp.path().join("vault");
    let cache_root = temp.path().join("cache");
    NoteService::init(&vault, Some("UTC".to_string()), Some(cache_root.clone()))
        .expect("initialize benchmark vault");
    let mut bytes = 0u64;
    for i in 0..note_count {
        let (metadata, body) = generated_document(i);
        let raw = render_note(&metadata, &Default::default(), &body, NewlineStyle::Lf)
            .expect("render synthetic note");
        let rel = note_path(i);
        let full = vault.join(&rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create synthetic note directory");
        }
        fs::write(&full, raw.as_bytes()).expect("write synthetic note");
        bytes += raw.len() as u64;
    }
    let clock = Arc::new(
        FixedClock::from_rfc3339(FIXED_NOW_RFC3339).expect("fixed benchmark clock is valid"),
    );
    let service = NoteService::open(&vault, Some(cache_root), clock).expect("open benchmark vault");
    PreparedCorpus {
        _temp: temp,
        service,
        bytes,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct QualityReport {
    pub cases: usize,
    pub passed: usize,
    pub top_cases: usize,
    pub top1: usize,
    pub mrr: f64,
    pub failures: Vec<String>,
}

fn input(query: &str) -> SearchInput {
    SearchInput {
        query: query.to_string(),
        ..SearchInput::default()
    }
}

struct QualityAccumulator {
    report: QualityReport,
    reciprocal_ranks: Vec<f64>,
}

impl QualityAccumulator {
    fn new() -> Self {
        Self {
            report: QualityReport {
                cases: 0,
                passed: 0,
                top_cases: 0,
                top1: 0,
                mrr: 0.0,
                failures: Vec::new(),
            },
            reciprocal_ranks: Vec::new(),
        }
    }

    fn check(&mut self, name: &str, ok: bool, detail: String) {
        self.report.cases += 1;
        if ok {
            self.report.passed += 1;
        } else {
            self.report.failures.push(format!("{name}: {detail}"));
        }
    }

    fn top(
        &mut self,
        service: &NoteService,
        name: &str,
        search_input: SearchInput,
        expected_index: usize,
    ) {
        let output = service
            .search(&search_input)
            .unwrap_or_else(|err| panic!("quality query `{name}` failed: {err:?}"));
        let expected_path = note_path(expected_index);
        let rank = output
            .results
            .iter()
            .position(|hit| hit.path == expected_path)
            .map(|position| position + 1);
        self.report.top_cases += 1;
        let reciprocal = rank.map(|r| 1.0 / r as f64).unwrap_or(0.0);
        self.reciprocal_ranks.push(reciprocal);
        if rank == Some(1) {
            self.report.top1 += 1;
        }
        let ok = rank == Some(1);
        self.check(
            name,
            ok,
            format!(
                "expected `{expected_path}` at rank 1, got rank {rank:?}; top={:?}",
                output
                    .results
                    .iter()
                    .take(3)
                    .map(|hit| hit.path.as_str())
                    .collect::<Vec<_>>()
            ),
        );
    }

    fn finish(mut self) -> QualityReport {
        self.report.mrr = if self.reciprocal_ranks.is_empty() {
            0.0
        } else {
            self.reciprocal_ranks.iter().sum::<f64>() / self.reciprocal_ranks.len() as f64
        };
        self.report
    }
}

fn evaluate_quality_detailed(service: &NoteService) -> QualityReport {
    let mut quality = QualityAccumulator::new();

    quality.top(service, "error-code-top1", input("EADDRINUSE"), 0);
    quality.top(service, "command-top1", input("cargo test --workspace"), 0);
    quality.top(service, "alias-top1", input("PhoenixAlias7741"), 1);
    quality.top(service, "summary-top1", input("summarymarker5521"), 2);
    quality.top(service, "cjk-title-top1", input("缓存失效 一致性"), 3);
    quality.top(
        service,
        "identifier-top1",
        input("note_index_rebuild_v2"),
        4,
    );
    quality.top(
        service,
        "kind-filter-top1",
        SearchInput {
            kind: Some(NoteKind::Project),
            ..input("projectuniq5516")
        },
        5,
    );
    quality.top(
        service,
        "untrusted-included-top1",
        SearchInput {
            include_untrusted: true,
            ..input("untrusteduniq6612")
        },
        6,
    );
    quality.top(
        service,
        "expired-included-top1",
        SearchInput {
            include_expired: true,
            ..input("expireduniq7713")
        },
        7,
    );
    quality.top(
        service,
        "inactive-included-top1",
        SearchInput {
            include_inactive: true,
            ..input("archiveduniq8814")
        },
        8,
    );
    quality.top(
        service,
        "tag-filter-top1",
        SearchInput {
            tags: vec!["benchmark-tag".to_string()],
            ..input("taggeduniq9915")
        },
        9,
    );
    quality.top(service, "cjk-unique-title-top1", input("分布式锁"), 10);

    for (name, query, expected_dimension) in [
        ("untrusted-omitted", "untrusteduniq6612", "untrusted"),
        ("expired-omitted", "expireduniq7713", "expired"),
        ("inactive-omitted", "archiveduniq8814", "inactive"),
    ] {
        let output = service
            .search(&input(query))
            .unwrap_or_else(|err| panic!("quality query `{name}` failed: {err:?}"));
        let (omitted, no_results) = match expected_dimension {
            "untrusted" => (output.omitted_untrusted, output.results.is_empty()),
            "expired" => (output.omitted_expired, output.results.is_empty()),
            _ => (output.omitted_inactive, output.results.is_empty()),
        };
        quality.check(
            name,
            no_results && omitted >= 1,
            format!(
                "expected no visible results and {expected_dimension} omitted >= 1; results={}, omitted_expired={}, omitted_inactive={}, omitted_untrusted={}, top={:?}",
                output.results.len(),
                output.omitted_expired,
                output.omitted_inactive,
                output.omitted_untrusted,
                output
                    .results
                    .iter()
                    .take(3)
                    .map(|hit| hit.path.as_str())
                    .collect::<Vec<_>>()
            ),
        );
    }

    let wrong_tag = service
        .search(&SearchInput {
            tags: vec!["missing-benchmark-tag".to_string()],
            ..input("taggeduniq9915")
        })
        .expect("wrong-tag query");
    quality.check(
        "tag-mismatch-empty",
        wrong_tag.results.is_empty() && wrong_tag.total_matches == 0,
        format!("expected zero matches, got {}", wrong_tag.results.len()),
    );

    for (name, query) in [
        ("broad-cjk-returns-limit", "知识"),
        ("broad-english-returns-limit", "system"),
    ] {
        let output = service.search(&input(query)).expect("broad query");
        quality.check(
            name,
            output.results.len() == SEARCH_LIMIT && output.total_matches >= SEARCH_LIMIT,
            format!(
                "expected {} results and total_matches >= {}; results={}, total_matches={}",
                SEARCH_LIMIT,
                SEARCH_LIMIT,
                output.results.len(),
                output.total_matches
            ),
        );
    }

    quality.finish()
}

/// Evaluate the fixed retrieval-quality suite against an indexed corpus.
pub fn evaluate_quality(service: &NoteService) -> QualityReport {
    evaluate_quality_detailed(service)
}

#[derive(Debug, Clone, Serialize)]
pub struct Metric {
    pub name: String,
    pub samples: usize,
    pub samples_ms: Vec<f64>,
    pub min_ms: f64,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

impl Metric {
    fn from_samples(name: &str, mut samples: Vec<f64>) -> Self {
        let raw = samples.clone();
        samples.sort_by(f64::total_cmp);
        let n = samples.len();
        let median = if n % 2 == 1 {
            samples[n / 2]
        } else {
            (samples[n / 2 - 1] + samples[n / 2]) / 2.0
        };
        let p95_index = ((n * 95).div_ceil(100)).saturating_sub(1).min(n - 1);
        Self {
            name: name.to_string(),
            samples: n,
            samples_ms: raw.into_iter().map(round_ms).collect(),
            min_ms: round_ms(samples[0]),
            median_ms: round_ms(median),
            p95_ms: round_ms(samples[p95_index]),
            max_ms: round_ms(samples[n - 1]),
        }
    }
}

fn round_ms(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn record_metric<T, F>(
    metrics: &mut Vec<Metric>,
    name: &str,
    repeats: usize,
    warmup: usize,
    mut f: F,
) where
    F: FnMut() -> T,
{
    assert!(repeats >= 1, "repeats must be at least 1");
    for _ in 0..warmup {
        black_box(f());
    }
    let mut samples = Vec::with_capacity(repeats);
    for _ in 0..repeats {
        let start = Instant::now();
        let output = f();
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
        black_box(output);
    }
    metrics.push(Metric::from_samples(name, samples));
}

fn append_sample(metrics: &mut Vec<Metric>, name: &str, sample_ms: f64) {
    match metrics.iter().position(|metric| metric.name == name) {
        Some(index) => {
            let mut samples = metrics[index].samples_ms.clone();
            samples.push(sample_ms);
            metrics[index] = Metric::from_samples(name, samples);
        }
        None => metrics.push(Metric::from_samples(name, vec![sample_ms])),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BenchmarkReport {
    pub benchmark: &'static str,
    pub notes: usize,
    pub repeats: usize,
    pub corpus_bytes: u64,
    pub index_documents: usize,
    pub quality: QualityReport,
    pub metrics: Vec<Metric>,
}

fn list_query(text: &str) -> ListQuery {
    ListQuery {
        text: text.to_string(),
        ..ListQuery::default()
    }
}

/// Build the corpus, run the retrieval-quality gate, then collect all timing
/// metrics. Destructive cache/rebuild steps only touch this corpus's temp dir.
pub fn run_benchmark(note_count: usize, repeats: usize, rebuild_samples: usize) -> BenchmarkReport {
    let prepared = prepare_corpus(note_count);
    let service = &prepared.service;
    let initial = service.reindex().expect("initial benchmark reindex");
    let quality = evaluate_quality_detailed(service);
    let mut metrics = Vec::new();

    record_metric(&mut metrics, "core.reconcile.noop", repeats, 1, || {
        service.reconcile().expect("noop reconcile")
    });
    record_metric(&mut metrics, "core.graph.warm", repeats, 1, || {
        service.graph().expect("warm graph")
    });
    record_metric(&mut metrics, "core.doctor.warm", repeats, 1, || {
        note_core::doctor::run_doctor(service, false).expect("warm doctor")
    });

    let generation_dir = open_current_cache(&service.cache_dir)
        .expect("current benchmark cache")
        .generation_dir;
    let today = service.today().expect("fixed benchmark today");
    record_metric(
        &mut metrics,
        "core.search_generation.cjk-broad.l8",
        repeats,
        1,
        || {
            search_in_generation(&service.vault_root, &generation_dir, &input("知识"), today)
                .expect("generation search")
        },
    );
    record_metric(
        &mut metrics,
        "core.search_generation.cjk-title.l8",
        repeats,
        1,
        || {
            search_in_generation(
                &service.vault_root,
                &generation_dir,
                &input("缓存失效 一致性"),
                today,
            )
            .expect("generation search")
        },
    );

    for (label, query) in [
        ("cjk-broad", "知识"),
        ("english-broad", "system"),
        ("cjk-title", "缓存失效 一致性"),
        ("code-error", "EADDRINUSE"),
        ("code-command", "cargo test --workspace"),
        ("code-identifier", "note_index_rebuild_v2"),
    ] {
        record_metric(
            &mut metrics,
            &format!("core.search.{label}.l8"),
            repeats,
            1,
            || {
                service
                    .search(&SearchInput {
                        limit: SEARCH_LIMIT,
                        ..input(query)
                    })
                    .expect("benchmark search")
            },
        );
    }

    record_metric(
        &mut metrics,
        "desktop.collect_all_items",
        repeats,
        1,
        || browse::collect_all_items(service),
    );
    record_metric(
        &mut metrics,
        "desktop.review_from_service",
        repeats,
        1,
        || browse::review_from_service(service),
    );
    let anchor_path = note_path(0);
    let anchor = service
        .read_by_path(&anchor_path)
        .expect("read benchmark anchor");
    let base_request = BaseRequest {
        generation: 1,
        vault_root: service.vault_root.clone(),
        backlinks_target: Some(BacklinksTarget {
            note_id: anchor.id.clone(),
            path: anchor_path.clone(),
        }),
        reindex: false,
    };
    record_metric(&mut metrics, "desktop.base_job", repeats, 1, || {
        refresh::run_base_job(service, &base_request)
    });
    record_metric(
        &mut metrics,
        "desktop.list.search_broad",
        repeats,
        1,
        || browse::list_notes(service, &list_query("知识")),
    );
    record_metric(
        &mut metrics,
        "desktop.list.search_phrase",
        repeats,
        1,
        || browse::list_notes(service, &list_query("缓存失效 一致性")),
    );

    // Destructive steps run last so earlier metrics see the pristine fixture.
    let edit_path: PathBuf = service.vault_root.join(note_path(11));
    let mut edit_serial = 0usize;
    record_metric(
        &mut metrics,
        "core.edit.incremental_reconcile",
        repeats,
        0,
        || {
            edit_serial += 1;
            let mut file = fs::OpenOptions::new()
                .append(true)
                .open(&edit_path)
                .expect("open edit target");
            writeln!(file, "\n- 基准增量编辑记录 {edit_serial:05}。").expect("append edit marker");
            drop(file);
            let outcome = service.reconcile().expect("incremental reconcile");
            assert!(outcome.changed && outcome.upserts == 1, "{outcome:?}");
            outcome
        },
    );

    for _ in 0..rebuild_samples {
        let start = Instant::now();
        let status = service.reindex().expect("benchmark reindex");
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        append_sample(&mut metrics, "core.reindex", elapsed);
        black_box(status);
    }

    for _ in 0..rebuild_samples {
        let start = Instant::now();
        fs::remove_dir_all(&service.cache_dir).expect("delete benchmark cache");
        let output = service
            .search(&input("知识"))
            .expect("search after cache delete");
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        black_box(output);
        append_sample(&mut metrics, "core.search.rebuild_cache", elapsed);
    }

    BenchmarkReport {
        benchmark: BENCHMARK_VERSION,
        notes: note_count,
        repeats,
        corpus_bytes: prepared.bytes,
        index_documents: initial.documents,
        quality,
        metrics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_fixture_quality_gate_passes() {
        let prepared = prepare_corpus(96);
        let status = prepared
            .service
            .reindex()
            .expect("build synthetic fixture index");
        assert_eq!(status.documents, 96);
        let quality = evaluate_quality(&prepared.service);
        assert_eq!(
            quality.passed, quality.cases,
            "quality failures: {:?}",
            quality.failures
        );
        assert_eq!(quality.top1, quality.top_cases);
        assert_eq!(quality.mrr, 1.0);
    }

    #[test]
    fn synthetic_fixture_is_deterministic() {
        let first = prepare_corpus(96);
        let second = prepare_corpus(96);
        assert_eq!(first.bytes, second.bytes);
        let a = first.service.read_by_path(&note_path(0)).unwrap();
        let again = second.service.read_by_path(&note_path(0)).unwrap();
        assert_eq!(a.revision, again.revision);
        assert_eq!(a.raw, again.raw);
    }
}
