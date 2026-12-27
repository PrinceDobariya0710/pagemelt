//! `PdfReader` over LiteParse: the whole text layer is parsed once at open;
//! rendering reopens the file per call (PDFium handles are not kept).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use image::{ImageFormat, imageops::FilterType};
use liteparse::{LiteParse, LiteParseConfig, OutputFormat};
use pagemelt_core::document::PageNumber;
use pagemelt_core::engine::{EngineError, PageImage, PdfReader, TextLayer};
use pagemelt_core::limits::{MAX_PAGES, MAX_RENDER_SIDE_PX};
use tokio::runtime::Runtime;

use crate::text_blocks::page_text_layer;

struct PageData {
    size_pt: (f32, f32),
    layer: TextLayer,
}

pub(crate) struct LiteParseReader {
    path: String,
    // LiteParse is async; the trait is not. One current-thread runtime, blocked on per call.
    runtime: Runtime,
    total_pages: u32,
    /// Only the first `MAX_PAGES` pages are parsed; later ones are refused.
    pages: Vec<PageData>,
}

impl std::fmt::Debug for LiteParseReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiteParseReader")
            .field("path", &self.path)
            .field("total_pages", &self.total_pages)
            .finish_non_exhaustive()
    }
}

fn pdf_err(e: impl std::fmt::Display) -> EngineError {
    EngineError::Pdf(e.to_string())
}

fn config() -> LiteParseConfig {
    // NEVER set `table_model`: its weights are OCRia's (restricted licence).
    LiteParseConfig {
        ocr_enabled: false,
        output_format: OutputFormat::Markdown,
        extract_blocks: true,
        // Link targets come from the PDF and can be `javascript:`; text stays, links go.
        extract_links: false,
        quiet: true,
        max_pages: MAX_PAGES as usize,
        ..LiteParseConfig::default()
    }
}

/// PDF readers accept up to 1024 bytes of junk before the header.
fn has_pdf_header(start: &[u8]) -> bool {
    start
        .windows(5)
        .take(1025)
        .any(|w| w == b"%PDF-".as_slice())
}

/// LiteParse picks a converter by extension and can spawn LibreOffice, so it only
/// gets files that have both a PDF header and a `.pdf` name.
fn require_pdf(path: &Path) -> Result<(), EngineError> {
    let mut start = Vec::new();
    File::open(path)
        .and_then(|f| f.take(1024 + 5).read_to_end(&mut start))
        .map_err(pdf_err)?;
    let named_pdf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if named_pdf && has_pdf_header(&start) {
        Ok(())
    } else {
        Err(EngineError::Pdf("not a PDF file".into()))
    }
}

impl LiteParseReader {
    pub(crate) fn open(path: &Path) -> Result<Self, EngineError> {
        require_pdf(path)?;
        let path = path
            .to_str()
            .ok_or_else(|| EngineError::Pdf("path is not UTF-8".into()))?
            .to_owned();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(pdf_err)?;
        let parsed = runtime
            .block_on(LiteParse::new(config()).parse(&path))
            .map_err(pdf_err)?;
        let pages = parsed
            .pages
            .iter()
            .map(|p| PageData {
                size_pt: (p.page_width, p.page_height),
                layer: page_text_layer(p),
            })
            .collect();
        Ok(Self {
            path,
            runtime,
            total_pages: parsed.total_pages,
            pages,
        })
    }

    fn data(&self, page: PageNumber) -> Result<&PageData, EngineError> {
        let n = page.get();
        // Beyond MAX_PAGES (or the real count) there is nothing parsed to return.
        usize::try_from(n - 1)
            .ok()
            .and_then(|i| self.pages.get(i))
            .ok_or(EngineError::NoSuchPage(n))
    }
}

impl PdfReader for LiteParseReader {
    fn page_count(&self) -> u32 {
        self.total_pages
    }

    fn page_size(&self, page: PageNumber) -> Result<(f32, f32), EngineError> {
        Ok(self.data(page)?.size_pt)
    }

    fn text_layer(&self, page: PageNumber) -> Result<TextLayer, EngineError> {
        Ok(self.data(page)?.layer.clone())
    }

    fn render(&self, page: PageNumber, dpi: f32) -> Result<PageImage, EngineError> {
        let (w, h) = self.data(page)?.size_pt;
        // Lower the DPI so the longest side fits; the resize below is a safety net.
        let longest_in = w.max(h) / 72.0;
        let dpi = if longest_in > 0.0 {
            dpi.min(MAX_RENDER_SIDE_PX as f32 / longest_in)
        } else {
            dpi
        };
        let parser = LiteParse::new(LiteParseConfig {
            dpi: Some(dpi),
            ..config()
        });
        let shot = self
            .runtime
            .block_on(parser.screenshot(&self.path, Some(vec![page.get()])))
            .map_err(pdf_err)?
            .into_iter()
            .next()
            .ok_or(EngineError::NoSuchPage(page.get()))?;
        let mut img = image::load_from_memory_with_format(&shot.image_bytes, ImageFormat::Png)
            .map_err(pdf_err)?
            .to_rgb8();
        let longest = img.width().max(img.height());
        if longest > MAX_RENDER_SIDE_PX {
            let s = MAX_RENDER_SIDE_PX as f32 / longest as f32;
            let nw = ((img.width() as f32 * s) as u32).max(1);
            let nh = ((img.height() as f32 * s) as u32).max(1);
            img = image::imageops::resize(&img, nw, nh, FilterType::Triangle);
        }
        let (width, height) = img.dimensions();
        Ok(PageImage {
            width,
            height,
            rgb: img.into_raw(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pdf_files_reach_liteparse() {
        let dir = std::env::temp_dir().join(format!("pagemelt-header-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        for (name, bytes) in [
            ("x.pdf", b"PK\x03\x04\x14\x00zip".as_slice()),
            ("x.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            // liteparse converts by extension, so a PDF header is not enough.
            ("x.docx", b"%PDF-1.7\n"),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, bytes).expect("write");
            let err = LiteParseReader::open(&path).expect_err(name);
            assert!(err.to_string().contains("not a PDF file"), "{name}: {err}");
        }
        let late = [vec![b' '; 1024], b"%PDF-1.7".to_vec()].concat();
        assert!(has_pdf_header(b"%PDF-1.7\n"));
        assert!(has_pdf_header(&late));
        assert!(!has_pdf_header(&[b" ".to_vec(), late].concat()));
        std::fs::remove_dir_all(&dir).expect("clean up");
    }
}
