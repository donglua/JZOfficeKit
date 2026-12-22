//! 解析耗时基准：完整解析 + JSON 序列化（不走 parse_cache）。
//!
//! 用法：`cargo run --release -p jz-office-core --example bench_parse -- [--iterations N] <文件...>`

use std::{
    env,
    hint::black_box,
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

fn percentile(sorted: &[Duration], pct: usize) -> Duration {
    let index = (sorted.len() * pct).div_ceil(100).saturating_sub(1);
    sorted[index.min(sorted.len() - 1)]
}

fn main() -> ExitCode {
    let mut iterations = 30_usize;
    let mut files: Vec<PathBuf> = Vec::new();
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--iterations" {
            let Some(value) = args.next() else {
                eprintln!("--iterations 需要一个正整数");
                return ExitCode::FAILURE;
            };
            match value.to_string_lossy().parse::<usize>() {
                Ok(n) if n > 0 => iterations = n,
                _ => {
                    eprintln!("--iterations 需要一个正整数");
                    return ExitCode::FAILURE;
                }
            }
        } else if arg == "--help" || arg == "-h" {
            println!(
                "Usage: bench_parse [--iterations N] <文件...>\n\
                 测完整解析 + JSON 序列化耗时（预热 3 次后取中位数与 p95）。"
            );
            return ExitCode::SUCCESS;
        } else {
            files.push(PathBuf::from(arg));
        }
    }
    if files.is_empty() {
        eprintln!("Usage: bench_parse [--iterations N] <文件...>");
        return ExitCode::FAILURE;
    }

    let mut failed = false;
    for path in &files {
        let size = std::fs::metadata(path).map_or(0, |meta| meta.len());
        // 预热：页缓存与分配器进入稳态，首轮冷读不计入。
        let mut json_len = 0_usize;
        for _ in 0..3 {
            match jz_office_core::parse_path_to_json(path) {
                Ok(json) => json_len = black_box(json.len()),
                Err(error) => {
                    eprintln!("{}: {error}", path.display());
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            continue;
        }
        let mut samples = Vec::with_capacity(iterations);
        for _ in 0..iterations {
            let start = Instant::now();
            match jz_office_core::parse_path_to_json(path) {
                Ok(json) => {
                    black_box(json.len());
                    samples.push(start.elapsed());
                }
                Err(error) => {
                    eprintln!("{}: {error}", path.display());
                    failed = true;
                    break;
                }
            }
        }
        if samples.is_empty() {
            continue;
        }
        samples.sort_unstable();
        println!(
            "{}\t{} B\tjson {} B\tn={}\tmin {:.2} ms\tmedian {:.2} ms\tp95 {:.2} ms",
            path.display(),
            size,
            json_len,
            samples.len(),
            samples[0].as_secs_f64() * 1_000.0,
            percentile(&samples, 50).as_secs_f64() * 1_000.0,
            percentile(&samples, 95).as_secs_f64() * 1_000.0,
        );
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
