//! Engine timings on the synthetic corpus: import, paging and search.
//! Prints a table and writes bench/results/engine-<platform>.csv.
//!
//! cargo run --release -p inlook-bench --bin engine -- [count=50000]

use std::io::Write as _;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use inlook_bench::message;
use inlook_engine::Engine;

const RUNS: usize = 200;
const SEED: u64 = 1;

struct Row {
    name: &'static str,
    samples: Vec<Duration>,
}

impl Row {
    fn quantile(&self, q: f64) -> f64 {
        let mut s: Vec<f64> = self.samples.iter().map(|d| d.as_secs_f64() * 1e3).collect();
        s.sort_by(f64::total_cmp);
        let idx = ((s.len() as f64 - 1.0) * q).round() as usize;
        s.get(idx).copied().unwrap_or(f64::NAN)
    }
}

fn time<T>(runs: usize, mut f: impl FnMut() -> T) -> Vec<Duration> {
    (0..runs)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(f());
            t.elapsed()
        })
        .collect()
}

fn run() -> Result<(), String> {
    let count: u64 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(50_000);
    let dir = std::env::temp_dir().join(format!("inlook-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let engine = Engine::open(&dir.join("inlook.sqlite3")).map_err(|e| e.to_string())?;

    let raw: Vec<Vec<u8>> = (0..count).map(|n| message(SEED, n)).collect();
    let started = Instant::now();
    for (n, bytes) in raw.iter().enumerate() {
        engine
            .import_raw("INBOX", n as u32 + 1, bytes)
            .map_err(|e| e.to_string())?;
    }
    let import = started.elapsed();

    let mut rows = Vec::new();
    rows.push(Row {
        name: "first page (200 rows)",
        samples: time(RUNS, || engine.list("INBOX", None, 200)),
    });

    let mut cursor = None;
    for _ in 0..50 {
        cursor = engine.list("INBOX", cursor, 200).map_err(|e| e.to_string())?.next;
    }
    rows.push(Row {
        name: "page 50 (200 rows)",
        samples: time(RUNS, || engine.list("INBOX", cursor, 200)),
    });

    for (name, q) in [
        ("search: one word", "invoice"),
        ("search: two words", "flight boarding"),
        ("search: prefix", "rep"),
        ("search: Persian", "جلسه"),
    ] {
        rows.push(Row {
            name,
            samples: time(RUNS, || engine.search(q, 200)),
        });
    }

    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    println!("InLook engine, {count} messages, {RUNS} runs each, {platform}");
    println!(
        "import: {:.2}s total, {:.0} msg/s",
        import.as_secs_f64(),
        count as f64 / import.as_secs_f64()
    );
    println!(
        "{:<24} {:>9} {:>9} {:>9}",
        "operation", "p50 ms", "p95 ms", "max ms"
    );
    for r in &rows {
        println!(
            "{:<24} {:>9.3} {:>9.3} {:>9.3}",
            r.name,
            r.quantile(0.5),
            r.quantile(0.95),
            r.quantile(1.0)
        );
    }

    let out_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/results");
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let path = format!("{out_dir}/engine-{platform}.csv");
    let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    writeln!(file, "operation,messages,runs,p50_ms,p95_ms,max_ms").map_err(|e| e.to_string())?;
    writeln!(
        file,
        "import (msg/s),{count},1,{:.0},,",
        count as f64 / import.as_secs_f64()
    )
    .map_err(|e| e.to_string())?;
    for r in &rows {
        writeln!(
            file,
            "{},{count},{RUNS},{:.3},{:.3},{:.3}",
            r.name,
            r.quantile(0.5),
            r.quantile(0.95),
            r.quantile(1.0)
        )
        .map_err(|e| e.to_string())?;
    }
    println!("wrote {path}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("engine bench failed: {err}");
            ExitCode::FAILURE
        }
    }
}
