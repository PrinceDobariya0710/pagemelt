#![allow(clippy::expect_used)] // integration tests may unwrap
//! Runs the adapters on real PDFs and models that are not committed (`bench/data/`
//! and `models/` at the workspace root). Each test skips when its inputs are absent.
//! `PAGEMELT_TEST_DATA` and `PAGEMELT_TEST_MODELS` override the two directories,
//! for example from a git worktree. The Indra test needs `PAGEMELT_TEST_INDRA`,
//! a folder of downloaded Indra models (default or tiny).

use std::path::PathBuf;

use pagemelt_core::document::{BlockKind, INDRA_NAME, PageNumber};
use pagemelt_core::indra::Variant;
use pagemelt_engines::{load_indra, load_ocr, open_pdf};

fn dir(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(default),
        PathBuf::from,
    )
}

fn table_pdfs() -> Vec<PathBuf> {
    let Ok(dir) =
        std::fs::read_dir(dir("PAGEMELT_TEST_DATA", "bench/data").join("olmocr/pdfs/tables"))
    else {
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
    let dir = dir("PAGEMELT_TEST_MODELS", "models");
    dir.join("slanet_plus.onnx").is_file().then_some(dir)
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

#[test]
fn indra_reads_table_pages() {
    let pdfs = table_pdfs();
    let Some(models) = std::env::var_os("PAGEMELT_TEST_INDRA").map(PathBuf::from) else {
        eprintln!("skipped: PAGEMELT_TEST_INDRA is not set");
        return;
    };
    assert!(!pdfs.is_empty(), "no test PDFs");
    let variant = if models.join("rec_cjk.onnx").is_file() {
        Variant::Default
    } else {
        Variant::Tiny
    };
    let ocr = load_indra(&models, variant).expect("models load");
    assert_eq!(ocr.name(), INDRA_NAME);
    let mut table = false;
    for pdf in pdfs.iter().take(10) {
        let reader = open_pdf(pdf).expect("opens");
        let img = reader.render(page1(), ocr.dpi()).expect("renders");
        let blocks = ocr.read(&img).expect("ocr");
        assert!(!blocks.is_empty(), "{}", pdf.display());
        for b in &blocks {
            let bb = b.bbox.expect("every Indra block has a box");
            for v in [bb.x0, bb.y0, bb.x1, bb.y1] {
                assert!((0.0..=1.0).contains(&v), "{}: {bb:?}", pdf.display());
            }
        }
        table |= blocks.iter().any(|b| b.kind == BlockKind::Table);
    }
    assert!(table, "no table on page 1 of the first 10 table PDFs");
}
