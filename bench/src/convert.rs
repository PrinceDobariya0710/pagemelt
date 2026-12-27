//! Phase-1 spike converters: digital text layer, page rendering, scan simulation,
//! and the two scanned-page paths (plain OCR baseline vs layout + tables).
//!
//! Throwaway experiment code. It answers one question: do scanned tables keep
//! their rows and columns? The product engine adapters live in `pagemelt-engines`.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, GrayImage, ImageFormat, Luma, RgbImage};
use imageproc::filter::gaussian_blur_f32;
use imageproc::geometric_transformations::{Border, Interpolation, rotate_about_center};
use liteparse::{LiteParse, LiteParseConfig, OutputFormat};
use oar_ocr::oarocr::{OAROCR, OAROCRBuilder, OARStructure, OARStructureBuilder};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rand_distr::{Distribution, Normal};

/// Failure while converting a page. Engine errors are flattened to text: this
/// is a spike, and callers only print them.
#[derive(Debug, thiserror::Error)]
pub enum ConvertError {
    #[error("PDF parse failed: {0}")]
    Parse(String),
    #[error("page {0} not found in the PDF")]
    NoSuchPage(u32),
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("model file missing: {0} (run bench/models.sh)")]
    MissingModel(PathBuf),
    #[error("OCR engine error: {0}")]
    Engine(String),
}

fn engine(e: impl std::fmt::Display) -> ConvertError {
    ConvertError::Engine(e.to_string())
}

fn page_config(page: u32) -> LiteParseConfig {
    LiteParseConfig {
        ocr_enabled: false,
        target_pages: Some(page.to_string()),
        output_format: OutputFormat::Markdown,
        quiet: true,
        ..LiteParseConfig::default()
    }
}

fn path_str(pdf: &Path) -> Result<&str, ConvertError> {
    pdf.to_str()
        .ok_or_else(|| ConvertError::Parse("path is not UTF-8".into()))
}

/// Markdown of one page from the PDF text layer alone (no OCR). `page` is 1-based.
pub async fn digital_markdown(pdf: &Path, page: u32) -> Result<String, ConvertError> {
    let parser = LiteParse::new(page_config(page));
    let result = parser
        .parse(path_str(pdf)?)
        .await
        .map_err(|e| ConvertError::Parse(e.to_string()))?;
    result
        .pages
        .into_iter()
        .next()
        .map(|p| p.markdown)
        .ok_or(ConvertError::NoSuchPage(page))
}

/// Render one page (1-based) to RGB at `dpi`.
pub async fn render_page(pdf: &Path, page: u32, dpi: f32) -> Result<RgbImage, ConvertError> {
    let parser = LiteParse::new(LiteParseConfig {
        dpi: Some(dpi),
        ..page_config(page)
    });
    let shots = parser
        .screenshot(path_str(pdf)?, Some(vec![page]))
        .await
        .map_err(|e| ConvertError::Parse(e.to_string()))?;
    let shot = shots
        .into_iter()
        .next()
        .ok_or(ConvertError::NoSuchPage(page))?;
    Ok(image::load_from_memory_with_format(&shot.image_bytes, ImageFormat::Png)?.to_rgb8())
}

/// Deterministic mild scan damage: grayscale, rotation within +-0.6 degrees,
/// light gaussian noise, slight blur, JPEG quality 70 round-trip.
pub fn simulate_scan(img: &RgbImage, seed: u64) -> RgbImage {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let gray = DynamicImage::ImageRgb8(img.clone()).to_luma8();

    let degrees: f32 = rng.random_range(-0.6..=0.6);
    let mut out = rotate_about_center(
        &gray,
        degrees.to_radians(),
        Interpolation::Bilinear,
        Border::Constant(Luma([255])),
    );

    // Constant sigma is a valid distribution, so `new` cannot fail here.
    if let Ok(noise) = Normal::new(0.0_f32, 6.0) {
        for p in out.pixels_mut() {
            p.0[0] = (f32::from(p.0[0]) + noise.sample(&mut rng)).clamp(0.0, 255.0) as u8;
        }
    }
    let out: GrayImage = gaussian_blur_f32(&out, 0.7);

    jpeg_roundtrip(&out, 70).unwrap_or_else(|| DynamicImage::ImageLuma8(out).to_rgb8())
}

fn jpeg_roundtrip(gray: &GrayImage, quality: u8) -> Option<RgbImage> {
    let mut buf = Cursor::new(Vec::new());
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
    gray.write_with_encoder(encoder).ok()?;
    let decoded = image::load_from_memory_with_format(buf.get_ref(), ImageFormat::Jpeg).ok()?;
    Some(decoded.to_rgb8())
}

/// Which model files `ScanEngines::load` wires in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelSet {
    /// PP-OCRv6 small, PP-DocLayout-S, table classifier, SLANet+ (wireless).
    Light,
    /// Light's OCR plus PP-DocLayoutV4, SLANeXt wired, RT-DETR-L cell detectors.
    Full,
}

/// OCR engines, built once and reused for every page.
///
/// shortcut: both engines load their own copy of the OCR models, so peak RSS is
/// overstated for every variant; phase 2 replaces this with the real adapter.
pub struct ScanEngines {
    ocr: OAROCR,
    structure: OARStructure,
}

impl std::fmt::Debug for ScanEngines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScanEngines").finish_non_exhaustive()
    }
}

fn model(dir: &Path, name: &str) -> Result<PathBuf, ConvertError> {
    let p = dir.join(name);
    if p.is_file() {
        Ok(p)
    } else {
        Err(ConvertError::MissingModel(p))
    }
}

impl ScanEngines {
    /// Load every model of `set` from `models` (a flat directory made by `bench/models.sh`).
    pub fn load(models: &Path, set: ModelSet) -> Result<Self, ConvertError> {
        let det = model(models, "pp-ocrv6_small_det.onnx")?;
        let rec = model(models, "pp-ocrv6_small_rec.onnx")?;
        let dict = model(models, "ppocrv6_dict.txt")?;

        let ocr = OAROCRBuilder::new(&det, &rec, &dict)
            .build()
            .map_err(engine)?;

        let cls = model(models, "pp-lcnet_x1_0_table_cls.onnx")?;
        let slanet = model(models, "slanet_plus.onnx")?;
        let table_dict = model(models, "table_structure_dict_ch.txt")?;

        let builder = match set {
            // Ruled (wired) tables need a structure model too, or Light drops them.
            ModelSet::Light => OARStructureBuilder::new(model(models, "pp-doclayout-s.onnx")?)
                .layout_model_name("PP-DocLayout-S")
                .with_wired_table_structure(slanet.clone())
                .wired_table_structure_model_name("SLANet_plus"),
            ModelSet::Full => {
                let wired = model(models, "slanext_wired.onnx")?;
                let wired_cells = model(models, "rt-detr-l_wired_table_cell_det.onnx")?;
                let wireless_cells = model(models, "rt-detr-l_wireless_table_cell_det.onnx")?;
                OARStructureBuilder::new(model(models, "pp-doclayoutv4.onnx")?)
                    .layout_model_name("PP-DocLayoutV4")
                    .with_wired_table_structure(wired)
                    .wired_table_structure_model_name("SLANeXt_wired")
                    .with_wired_table_cell_detection(wired_cells)
                    .wired_table_cell_model_name("RT-DETR-L_wired_table_cell_det")
                    .with_wireless_table_cell_detection(wireless_cells)
                    .wireless_table_cell_model_name("RT-DETR-L_wireless_table_cell_det")
            }
        };
        let structure = builder
            .with_table_classification(cls)
            .with_wireless_table_structure(slanet)
            .wireless_table_structure_model_name("SLANet_plus")
            .table_structure_dict_path(table_dict)
            .with_ocr(det, rec, dict)
            .text_recognition_model_name("PP-OCRv6_small_rec")
            .build()
            .map_err(engine)?;

        Ok(Self { ocr, structure })
    }

    /// PP-OCRv6 text lines joined in reading order, no structure. Reproduces the
    /// old baseline where table cells collapse into running text.
    pub fn plain_ocr_markdown(&self, img: &RgbImage) -> Result<String, ConvertError> {
        let pages = self
            .ocr
            .predict_with_rows(std::slice::from_ref(img))
            .map_err(engine)?;
        let page = pages
            .into_iter()
            .next()
            .ok_or_else(|| ConvertError::Engine("no OCR result".into()))?;
        page.page.text_by_rows(&page.row_ids).map_err(engine)
    }

    /// Layout detection + table recognition + OCR; tables come out as HTML `<table>`.
    pub fn structure_markdown(&self, img: &RgbImage) -> Result<String, ConvertError> {
        let result = self.structure.predict_image(img).map_err(engine)?;
        Ok(result.to_markdown())
    }
}
