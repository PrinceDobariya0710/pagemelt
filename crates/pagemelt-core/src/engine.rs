//! What core needs from engines. Engine types stay inside their adapters in
//! `pagemelt-engines`; core sees only these traits.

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
    /// Reads a page into blocks with boxes as page fractions.
    fn read(&self, page: &PageImage) -> Result<Vec<Block>, EngineError>;
}
