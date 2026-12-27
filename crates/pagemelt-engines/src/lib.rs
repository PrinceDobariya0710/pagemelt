//! Pagemelt engines: one adapter per PDF or OCR engine, behind the traits in
//! `pagemelt_core::engine`. Engine types stay inside this crate.
//!
//! This is the only crate allowed `unsafe`, and every use needs a `// SAFETY:` comment.

mod chandra;
mod escape;
mod html;
mod indra;
mod liteparse_reader;
mod structure_ocr;
mod text_blocks;

use std::path::Path;

use pagemelt_core::engine::{EngineError, OcrEngine, PageImage, PdfReader};
use pagemelt_core::indra::Variant;

/// The resolution Indra OCR reads pages at.
pub const INDRA_DPI: f32 = indra::DPI;

/// Opens a PDF for reading (text layer and rendering). The text layer of the
/// whole document is parsed once here.
///
/// # Errors
/// [`EngineError::Pdf`] when the file is missing, damaged or encrypted.
pub fn open_pdf(path: &Path) -> Result<Box<dyn PdfReader>, EngineError> {
    // LiteParse panics when PDFium is missing; loading it first makes that an error.
    liteparse_pdfium_sys::dynamic::load_default()
        .map_err(|e| EngineError::Pdf(format!("the PDF engine could not be loaded: {e}")))?;
    Ok(Box::new(liteparse_reader::LiteParseReader::open(path)?))
}

/// Loads the default OCR engine (PP-OCRv6 with layout and table models) from `models`,
/// a flat directory made by `scripts/fetch-models.sh`.
/// Load it once per worker and reuse it for every page.
///
/// # Errors
/// [`EngineError::Ocr`] when a model file is missing or fails to load.
pub fn load_ocr(models: &Path) -> Result<Box<dyn OcrEngine>, EngineError> {
    Ok(Box::new(structure_ocr::StructureOcr::load(models)?))
}

/// Connects the opt-in Chandra engine to a server the user runs on this computer.
/// Nothing is contacted until the first page is read.
///
/// # Errors
/// [`EngineError::Ocr`] when `endpoint` is not a loopback HTTP address.
pub fn connect_chandra(endpoint: &str) -> Result<Box<dyn OcrEngine>, EngineError> {
    Ok(Box::new(chandra::ChandraOcr::new(endpoint)?))
}

/// Loads Indra OCR from a downloaded model folder (`pagemelt_core::indra`).
///
/// # Errors
/// [`EngineError::Ocr`] when the models are not downloaded or fail to load.
pub fn load_indra(models: &Path, variant: Variant) -> Result<Box<dyn OcrEngine>, EngineError> {
    Ok(Box::new(indra::IndraOcr::load(models, variant)?))
}

/// Writes `page` as a PNG, through a temporary file so no one reads half an image.
///
/// # Errors
/// [`EngineError::Image`].
pub fn save_png(page: &PageImage, out: &Path) -> Result<(), EngineError> {
    let temp = out.with_extension(format!("{}.tmp", std::process::id()));
    image::save_buffer_with_format(
        &temp,
        &page.rgb,
        page.width,
        page.height,
        image::ExtendedColorType::Rgb8,
        image::ImageFormat::Png,
    )
    .map_err(|e| EngineError::Image(e.to_string()))?;
    std::fs::rename(&temp, out).map_err(|e| EngineError::Image(e.to_string()))
}
