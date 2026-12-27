#![allow(clippy::expect_used)] // integration tests may unwrap
//! Runs the adapters on real PDFs and models that live only in the main checkout
//! (they are not committed). Each test skips when its inputs are absent.
//! `PAGEMELT_TEST_MODELS` overrides the model directory.

use std::path::PathBuf;

use pagemelt_core::document::{BlockKind, PageNumber};
use pagemelt_engines::{load_ocr, open_pdf};

const MAIN: &str = "/Users/princekumar/Desktop/code/repo/pagemelt/bench/data";

fn table_pdfs() -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(format!("{MAIN}/olmocr/pdfs/tables")) else {
        return Vec::new();
    };
    let mut pdfs: Vec<PathBuf> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pdf"))
        .collect();
    pdfs.sort();
    pdfs
}

fn models() -> Option<PathBuf> {
    let dir = std::env::var_os("PAGEMELT_TEST_MODELS").map_or_else(default_models, PathBuf::from);
    dir.join("slanet_plus.onnx").is_file().then_some(dir)
}

/// `models/` at the workspace root; a git worktree has none, so fall back to the main checkout.
fn default_models() -> PathBuf {
    let local = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models"));
    if local.is_dir() {
        local
    } else {
        PathBuf::from("/Users/princekumar/Desktop/code/repo/pagemelt/models")
    }
}

fn page1() -> PageNumber {
    PageNumber::new(1).expect("1 is a page number")
}

#[test]
fn digital_text_layer_has_blocks_with_boxes_inside_the_page() {
    let pdfs = table_pdfs();
    if pdfs.is_empty() {
        eprintln!("skipped: no test PDFs");
        return;
    }
    let mut good = 0;
    for pdf in pdfs.iter().take(8) {
        let reader = open_pdf(pdf).expect("opens");
        assert!(reader.page_count() >= 1);
        let layer = reader.text_layer(page1()).expect("page 1");
        let (w, h) = reader.page_size(page1()).expect("size");
        assert!(w > 0.0 && h > 0.0);
        if layer.chars < 20 {
            continue; // a scanned PDF in the set
        }
        good += 1;
        assert!(!layer.blocks.is_empty(), "{}", pdf.display());
        for b in &layer.blocks {
            if let Some(bb) = b.bbox {
                for v in [bb.x0, bb.y0, bb.x1, bb.y1] {
                    assert!((0.0..=1.0).contains(&v), "{}: {bb:?}", pdf.display());
                }
                assert!(bb.x1 > bb.x0 && bb.y1 > bb.y0);
            }
        }
    }
    assert!(good > 0, "no digital PDF among the first 8");
}

#[test]
fn page_beyond_the_end_is_a_typed_error() {
    let Some(pdf) = table_pdfs().into_iter().next() else {
        return;
    };
    let reader = open_pdf(&pdf).expect("opens");
    let past = PageNumber::new(reader.page_count() + 1).expect("nonzero");
    assert!(reader.text_layer(past).is_err());
    assert!(open_pdf(&pdf.with_extension("missing")).is_err());
}

#[test]
fn render_then_ocr_finds_a_table() {
    let (pdfs, Some(models)) = (table_pdfs(), models()) else {
        eprintln!("skipped: no PDFs or models");
        return;
    };
    let ocr = load_ocr(&models).expect("models load");
    assert_eq!(ocr.name(), "PP-OCRv6");
    for pdf in pdfs.iter().take(10) {
        let t = std::time::Instant::now();
        let reader = open_pdf(pdf).expect("opens");
        let opened = t.elapsed();
        let img = reader.render(page1(), 150.0).expect("renders");
        let rendered = t.elapsed();
        assert!(img.width.max(img.height) <= pagemelt_core::limits::MAX_RENDER_SIDE_PX);
        assert_eq!(img.rgb.len(), (img.width * img.height * 3) as usize);
        let blocks = ocr.read(&img).expect("ocr");
        eprintln!(
            "open {opened:?}, render {:?}, ocr {:?}",
            rendered - opened,
            t.elapsed() - rendered
        );
        if let Some(t) = blocks.iter().find(|b| b.kind == BlockKind::Table) {
            assert!(t.markdown.contains("<table") || t.markdown.contains('|'));
            assert!(t.bbox.is_some());
            return;
        }
    }
    panic!("no table block found on page 1 of the first 10 table PDFs");
}
