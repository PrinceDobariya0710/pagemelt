//! Exit test 1: score any converter's Markdown on the pages `bench/fetch.sh` downloads.
//!
//! `score scans <dir>` writes the table PDFs as image-only "scanned" PDFs.
//! `score check <markdown-dir> <tables|old_scans>` scores `<markdown-dir>/<pdf name>.md`.
//! A missing file fails all its tests. `bench/run.sh` runs both around Pagemelt.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use pagemelt_bench::convert::{render_page, simulate_scan};
use pagemelt_bench::olmocr::{Test, check, load_tests};

/// A common office scanner setting.
const SCAN_DPI: f32 = 200.0;
const SCAN_SEED: u64 = 7;

fn data() -> PathBuf {
    std::env::var_os("PAGEMELT_TEST_DATA")
        .map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("data"),
            PathBuf::from,
        )
        .join("olmocr")
}

/// The tests of one set, for the downloaded PDFs only.
fn tests(set: &str) -> Result<Vec<Test>, Box<dyn Error>> {
    let file = match set {
        "tables" => "table_tests.jsonl",
        "old_scans" => "old_scans.jsonl",
        _ => return Err(format!("unknown set {set}: use tables or old_scans").into()),
    };
    let subset = fs::read_to_string(data().join("subset.txt"))?;
    let subset: BTreeSet<&str> = subset.lines().collect();
    let mut tests = load_tests(&data().join(file))?;
    tests.retain(|t| subset.contains(t.pdf()));
    if tests.is_empty() {
        return Err("no tests: run bench/fetch.sh first".into());
    }
    if let Some(t) = tests.iter().find(|t| t.page() != 1) {
        return Err(format!("{}: only one-page PDFs are supported", t.pdf()).into());
    }
    Ok(tests)
}

/// A PDF holding only `image`, so a converter has no text layer to read.
fn image_pdf(image: &RgbImage, dpi: f32) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 85).encode_image(image)?;
    let (w, h) = image.dimensions();
    let (pw, ph) = (w as f32 * 72.0 / dpi, h as f32 * 72.0 / dpi);
    let draw = format!("q {pw} 0 0 {ph} 0 0 cm /I Do Q");
    let image_head = format!(
        "<</Type/XObject/Subtype/Image/Width {w}/Height {h}/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode/Length {}>>stream\n",
        jpeg.len()
    );
    let objects: [Vec<u8>; 5] = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {pw} {ph}]/Contents 4 0 R/Resources<</XObject<</I 5 0 R>>>>>>").into_bytes(),
        format!("<</Length {}>>stream\n{draw}\nendstream", draw.len()).into_bytes(),
        [image_head.as_bytes(), &jpeg, b"\nendstream"].concat(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut xref = String::from("xref\n0 6\n0000000000 65535 f \n");
    for (i, body) in objects.iter().enumerate() {
        xref += &format!("{:010} 00000 n \n", pdf.len());
        writeln!(pdf, "{} 0 obj", i + 1)?;
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let start = pdf.len();
    writeln!(
        pdf,
        "{xref}trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF"
    )?;
    Ok(pdf)
}

async fn scans(out: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(out)?;
    let tests = tests("tables")?;
    for pdf in tests.iter().map(Test::pdf).collect::<BTreeSet<_>>() {
        let source = data().join("pdfs").join(pdf);
        let page = render_page(&source, 1, SCAN_DPI).await?;
        let name = Path::new(pdf).file_name().ok_or("PDF without a name")?;
        fs::write(
            out.join(name),
            image_pdf(&simulate_scan(&page, SCAN_SEED), SCAN_DPI)?,
        )?;
    }
    Ok(())
}

fn percent(part: usize, whole: usize) -> f64 {
    100.0 * part as f64 / whole as f64
}

fn score(markdown: &Path, set: &str) -> Result<(), Box<dyn Error>> {
    // PDF -> (passed, all)
    let mut files: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let tests = tests(set)?;
    for test in &tests {
        let stem = Path::new(test.pdf())
            .file_stem()
            .ok_or("PDF without a name")?;
        let stem = stem.to_string_lossy().into_owned();
        // A converter that wrote nothing fails the test, `absent` tests included.
        let text = fs::read_to_string(markdown.join(format!("{stem}.md"))).ok();
        let outcome = text.map(|t| check(test, &t));
        let entry = files.entry(stem).or_default();
        entry.1 += 1;
        match outcome {
            Some(o) if o.passed => entry.0 += 1,
            Some(o) => println!("  fail {}: {}", test.id(), o.explanation.replace('\n', " ")),
            None => println!("  fail {}: no Markdown", test.id()),
        }
    }
    let passed: usize = files.values().map(|f| f.0).sum();
    let whole = files.values().filter(|f| f.0 == f.1).count();
    for (name, (ok, all)) in &files {
        println!("{ok:>3}/{all:<3} {name}");
    }
    println!(
        "{set}: {passed}/{} checks passed ({:.1}%); {whole}/{} pages fully right ({:.1}%)",
        tests.len(),
        percent(passed, tests.len()),
        files.len(),
        percent(whole, files.len()),
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["scans", out] => scans(Path::new(out)).await,
        ["check", markdown, set] => score(Path::new(markdown), set),
        _ => Err("usage: score scans <dir> | score check <markdown-dir> <tables|old_scans>".into()),
    }
}
