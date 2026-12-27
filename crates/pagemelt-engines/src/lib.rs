//! Pagemelt engines: one adapter per PDF or OCR engine, behind the traits in
//! `pagemelt_core::engine`. Engine types stay inside this crate.
//!
//! This is the only crate allowed `unsafe`, and every use needs a `// SAFETY:` comment.

use std::path::Path;

use pagemelt_core::engine::{EngineError, OcrEngine, PdfReader};

/// Opens a PDF for reading (text layer and rendering).
///
/// # Errors
/// [`EngineError::Pdf`] when the file is missing, damaged or encrypted.
pub fn open_pdf(path: &Path) -> Result<Box<dyn PdfReader>, EngineError> {
    Err(EngineError::Pdf(format!(
        "{}: PDF adapter not built yet",
        path.display()
    )))
}

/// Loads the default OCR engine (PP-OCRv6 with layout and table models) from `models`.
/// Load it once per worker and reuse it for every page.
///
/// # Errors
/// [`EngineError::Ocr`] when a model file is missing or fails to load.
pub fn load_ocr(models: &Path) -> Result<Box<dyn OcrEngine>, EngineError> {
    Err(EngineError::Ocr(format!(
        "{}: OCR adapter not built yet",
        models.display()
    )))
}
