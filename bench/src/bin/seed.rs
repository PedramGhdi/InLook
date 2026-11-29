//! Fills an InLook data folder with the synthetic corpus.
//!
//! cargo run --release -p inlook-bench --bin seed -- <data-dir> [count] [seed]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use inlook_bench::message;
use inlook_engine::Engine;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("usage: seed <data-dir> [count=50000] [seed=1]");
        return ExitCode::from(2);
    };
    let count: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(50_000);
    let seed: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(1);

    if let Err(err) = std::fs::create_dir_all(&dir) {
        eprintln!("cannot create {}: {err}", dir.display());
        return ExitCode::FAILURE;
    }
    let engine = match Engine::open(&dir.join("inlook.sqlite3")) {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("cannot open store: {err}");
            return ExitCode::FAILURE;
        }
    };

    let started = Instant::now();
    for n in 0..count {
        let uid = u32::try_from(n + 1).unwrap_or(u32::MAX);
        if let Err(err) = engine.import_raw("INBOX", uid, &message(seed, n)) {
            eprintln!("message {n}: {err}");
            return ExitCode::FAILURE;
        }
    }
    let secs = started.elapsed().as_secs_f64();
    println!(
        "seeded {count} messages into {} in {secs:.2}s ({:.0} msg/s)",
        dir.display(),
        count as f64 / secs
    );
    ExitCode::SUCCESS
}
