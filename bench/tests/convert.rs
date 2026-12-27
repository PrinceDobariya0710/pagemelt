//! Spike converter tests. The model test skips itself when `bench/models.sh` has not been run.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use image::{Rgb, RgbImage};
use pagemelt_bench::convert::{ModelSet, ScanEngines, simulate_scan};

fn white(w: u32, h: u32) -> RgbImage {
    RgbImage::from_pixel(w, h, Rgb([255, 255, 255]))
}

#[test]
fn simulate_scan_is_deterministic_and_keeps_size() {
    let mut img = white(200, 120);
    for x in 20..180 {
        img.put_pixel(x, 60, Rgb([0, 0, 0]));
    }
    let a = simulate_scan(&img, 7);
    assert_eq!(a, simulate_scan(&img, 7));
    assert_ne!(a, simulate_scan(&img, 8));
    assert_eq!(a.dimensions(), img.dimensions());
}

#[test]
fn light_engines_run_on_a_blank_page() {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/models");
    if !models.join("pp-doclayout-s.onnx").is_file() {
        eprintln!("skipped: run bench/models.sh light");
        return;
    }
    let engines = ScanEngines::load(&models, ModelSet::Light).unwrap();
    let page = white(800, 1000);
    assert!(engines.plain_ocr_markdown(&page).unwrap().trim().is_empty());
    assert!(engines.structure_markdown(&page).is_ok());
}
