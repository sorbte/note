use std::env;
use std::process::ExitCode;

use note_bench::{
    BENCHMARK_VERSION, BenchmarkReport, DEFAULT_NOTES, DEFAULT_REBUILD_SAMPLES, DEFAULT_REPEATS,
    evaluate_quality, prepare_corpus,
};

fn print_help() {
    println!(
        "note-bench {BENCHMARK_VERSION}\n\
\n\
Reproducible synthetic M5 benchmark for note-core and note-desktop.\n\
Every note is generated in a temporary directory from fixed ids, timestamps,\n\
paths and text; the workload is not a sample of any real user's vault.\n\
\n\
USAGE:\n\
  cargo run --release -p note-bench -- [OPTIONS]\n\
\n\
OPTIONS:\n\
  --notes <N>             Synthetic note count, at least 96 (default {DEFAULT_NOTES})\n\
  --repeats <N>           Timed samples per metric, at least 1 (default {DEFAULT_REPEATS})\n\
  --rebuild-samples <N>   Full reindex/cold-cache samples (default {DEFAULT_REBUILD_SAMPLES})\n\
  --quality-only          Build the fixture and run only retrieval-quality checks\n\
  --json                  Print the complete JSON report\n\
  -h, --help              Show this help\n\
\n\
The process exits nonzero when a retrieval-quality case fails."
    );
}

fn parse_usize(flag: &str, value: Option<String>) -> Result<usize, String> {
    let value = value.ok_or_else(|| format!("{flag} requires a value"))?;
    value
        .parse::<usize>()
        .map_err(|_| format!("{flag} expects a non-negative integer, got `{value}`"))
}

fn print_human(report: &BenchmarkReport) {
    println!(
        "note-bench {} | notes={} | corpus={:.2} MiB | index_docs={} | repeats={}",
        report.benchmark,
        report.notes,
        report.corpus_bytes as f64 / (1024.0 * 1024.0),
        report.index_documents,
        report.repeats
    );
    println!(
        "quality: {}/{} cases passed | top1={}/{} | mrr={:.4}",
        report.quality.passed,
        report.quality.cases,
        report.quality.top1,
        report.quality.top_cases,
        report.quality.mrr
    );
    for failure in &report.quality.failures {
        println!("  FAIL {failure}");
    }
    if !report.metrics.is_empty() {
        println!();
        println!(
            "{:<40} {:>8} {:>12} {:>12} {:>12} {:>12}",
            "metric", "samples", "min_ms", "median_ms", "p95_ms", "max_ms"
        );
        for metric in &report.metrics {
            println!(
                "{:<40} {:>8} {:>12.3} {:>12.3} {:>12.3} {:>12.3}",
                metric.name,
                metric.samples,
                metric.min_ms,
                metric.median_ms,
                metric.p95_ms,
                metric.max_ms
            );
        }
    }
}

fn quality_only_report(notes: usize, repeats: usize) -> Result<BenchmarkReport, String> {
    let prepared = prepare_corpus(notes);
    let status = prepared
        .service
        .reindex()
        .map_err(|err| format!("initial benchmark reindex failed: {err:?}"))?;
    let quality = evaluate_quality(&prepared.service);
    Ok(BenchmarkReport {
        benchmark: BENCHMARK_VERSION,
        notes,
        repeats,
        corpus_bytes: prepared.bytes,
        index_documents: status.documents,
        quality,
        metrics: Vec::new(),
    })
}

fn run() -> Result<BenchmarkReport, String> {
    let mut notes = DEFAULT_NOTES;
    let mut repeats = DEFAULT_REPEATS;
    let mut rebuild_samples = DEFAULT_REBUILD_SAMPLES;
    let mut json = false;
    let mut quality_only = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--notes" => notes = parse_usize("--notes", args.next())?,
            "--repeats" => repeats = parse_usize("--repeats", args.next())?,
            "--rebuild-samples" => rebuild_samples = parse_usize("--rebuild-samples", args.next())?,
            "--json" => json = true,
            "--quality-only" => quality_only = true,
            "-h" | "--help" => {
                print_help();
                return Err(String::new());
            }
            other => return Err(format!("unknown argument `{other}`; use --help")),
        }
    }
    if notes < 96 {
        return Err("--notes must be at least 96 to keep all fixed quality anchors".to_string());
    }
    if repeats == 0 {
        return Err("--repeats must be at least 1".to_string());
    }
    if rebuild_samples == 0 {
        return Err("--rebuild-samples must be at least 1".to_string());
    }
    let report = if quality_only {
        quality_only_report(notes, repeats)?
    } else {
        note_bench::run_benchmark(notes, repeats, rebuild_samples)
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report)
                .map_err(|err| format!("failed to encode JSON report: {err}"))?
        );
    } else {
        print_human(&report);
    }
    Ok(report)
}

fn main() -> ExitCode {
    match run() {
        Ok(report) if report.quality.passed == report.quality.cases => ExitCode::SUCCESS,
        Ok(_) => ExitCode::from(1),
        Err(message) => {
            if !message.is_empty() {
                eprintln!("error: {message}");
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            }
        }
    }
}
