//! `spike <pdf> <page> <out-dir>`: run every converter on one page and print timings.
//! Throwaway experiment; models come from `bench/data/models/` (see `bench/models.sh`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pagemelt_bench::convert::{
    ConvertError, ModelSet, ScanEngines, digital_markdown, render_page, simulate_scan,
};

fn rss_bytes() -> u64 {
    memory_stats::memory_stats().map_or(0, |m| m.physical_mem as u64)
}

/// Samples resident memory every 20 ms until dropped; the thread exits with it.
struct PeakRss {
    peak: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl PeakRss {
    fn start() -> Self {
        let peak = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (peak.clone(), stop.clone());
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                p.fetch_max(rss_bytes(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        Self { peak, stop }
    }

    fn mb(&self) -> f64 {
        self.peak.load(Ordering::Relaxed) as f64 / 1_048_576.0
    }
}

impl Drop for PeakRss {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn step<T>(label: &str, f: impl FnOnce() -> Result<T, ConvertError>) -> Result<T, String> {
    let t = Instant::now();
    let v = f().map_err(|e| format!("{label}: {e}"))?;
    println!("{label:<24} {:>8.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    Ok(v)
}

fn write(dir: &Path, name: &str, text: &str) -> Result<(), String> {
    std::fs::write(dir.join(name), text).map_err(|e| format!("write {name}: {e}"))
}

async fn run(pdf: PathBuf, page: u32, out: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/models");
    let rss = PeakRss::start();

    let t = Instant::now();
    let md = digital_markdown(&pdf, page)
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "{:<24} {:>8.0} ms",
        "digital text layer",
        t.elapsed().as_secs_f64() * 1000.0
    );
    write(&out, "digital.md", &md)?;

    let t = Instant::now();
    let img = render_page(&pdf, page, 150.0)
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "{:<24} {:>8.0} ms  ({}x{})",
        "render 150 dpi",
        t.elapsed().as_secs_f64() * 1000.0,
        img.width(),
        img.height()
    );
    let scan = step("simulate scan", || Ok(simulate_scan(&img, 7)))?;
    scan.save(out.join("scan.png")).map_err(|e| e.to_string())?;

    for (set, name) in [(ModelSet::Light, "light.md"), (ModelSet::Full, "full.md")] {
        let engines = match step(&format!("load {set:?}"), || ScanEngines::load(&models, set)) {
            Ok(e) => e,
            Err(e) => {
                println!("skip {set:?}: {e}");
                continue;
            }
        };
        if set == ModelSet::Light {
            let plain = step("plain OCR", || engines.plain_ocr_markdown(&scan))?;
            write(&out, "plain.md", &plain)?;
        }
        let md = step(&format!("structure {set:?}"), || {
            engines.structure_markdown(&scan)
        })?;
        write(&out, name, &md)?;
    }
    println!("peak RSS: {:.0} MB", rss.mb());
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, pdf, page, out] = args.as_slice() else {
        eprintln!("usage: spike <pdf> <page> <out-dir>");
        std::process::exit(2);
    };
    let Ok(page) = page.parse::<u32>() else {
        eprintln!("page must be a 1-based number");
        std::process::exit(2);
    };
    if let Err(e) = run(PathBuf::from(pdf), page, PathBuf::from(out)).await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
