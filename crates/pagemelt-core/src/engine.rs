//! What core needs from engines. Engine types stay inside their adapters in
//! `pagemelt-engines`; core sees only these traits.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::document::{Block, PageNumber};

/// Errors an engine reports. Adapters flatten their own error types into text
/// because core only shows them to the user and decides whether to retry.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("the PDF could not be read: {0}")]
    Pdf(String),
    #[error("page {0} does not exist")]
    NoSuchPage(u32),
    #[error("OCR failed: {0}")]
    Ocr(String),
    #[error("the page image could not be written: {0}")]
    Image(String),
}

/// PDF readers accept up to 1024 bytes of junk before the header.
fn has_pdf_header(start: &[u8]) -> bool {
    start
        .windows(5)
        .take(1025)
        .any(|w| w == b"%PDF-".as_slice())
}

/// Checks that `path` is a readable file with a `.pdf` name and a PDF header,
/// without parsing it. LiteParse picks a converter by extension and can spawn
/// LibreOffice, so engines must only get files that pass both.
///
/// # Errors
/// [`EngineError::Pdf`].
pub fn require_pdf(path: &Path) -> Result<(), EngineError> {
    let err = |e: std::io::Error| EngineError::Pdf(e.to_string());
    let named_pdf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    // Opening a pipe would block, so look before reading.
    if !named_pdf || !std::fs::metadata(path).map_err(err)?.is_file() {
        return Err(EngineError::Pdf("not a PDF file".into()));
    }
    let mut start = Vec::new();
    File::open(path)
        .and_then(|f| f.take(1024 + 5).read_to_end(&mut start))
        .map_err(err)?;
    if has_pdf_header(&start) {
        Ok(())
    } else {
        Err(EngineError::Pdf("not a PDF file".into()))
    }
}

/// A rendered page as 8-bit RGB, row-major, `width * height * 3` bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct PageImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl std::fmt::Debug for PageImage {
    // The pixels would flood any log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PageImage({}x{})", self.width, self.height)
    }
}

/// The text layer of one page, as blocks, plus raw counts for the router.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLayer {
    pub blocks: Vec<Block>,
    /// Non-whitespace characters in the layer.
    pub chars: usize,
    /// U+FFFD and other unmappable glyphs: a sign of a broken font encoding.
    pub replacement_chars: usize,
}

/// One open PDF. Implementations hold the file and must be cheap to call per page.
pub trait PdfReader {
    fn page_count(&self) -> u32;
    /// Page size in PDF points (1/72 inch).
    fn page_size(&self, page: PageNumber) -> Result<(f32, f32), EngineError>;
    fn text_layer(&self, page: PageNumber) -> Result<TextLayer, EngineError>;
    /// Renders the page; implementations must respect `crate::limits::MAX_RENDER_SIDE_PX`.
    fn render(&self, page: PageNumber, dpi: f32) -> Result<PageImage, EngineError>;
}

/// An OCR engine. Load its models once and reuse it for every page.
pub trait OcrEngine {
    fn name(&self) -> &str;
    /// The resolution pages should be rendered at for this engine.
    fn dpi(&self) -> f32 {
        crate::limits::OCR_DPI
    }
    /// Reads a page into blocks with boxes as page fractions.
    fn read(&self, page: &PageImage) -> Result<Vec<Block>, EngineError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_header_may_follow_up_to_1024_bytes_of_junk() {
        let late = [vec![b' '; 1024], b"%PDF-1.7".to_vec()].concat();
        assert!(has_pdf_header(b"%PDF-1.7\n"));
        assert!(has_pdf_header(&late));
        assert!(!has_pdf_header(&[b" ".to_vec(), late].concat()));
    }
}
