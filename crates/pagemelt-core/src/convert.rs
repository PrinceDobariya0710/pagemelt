//! The page router: text layer when it is good, OCR otherwise.

use crate::checks;
use crate::document::{Page, PageNumber, PageSource};
use crate::engine::{EngineError, OcrEngine, PdfReader};
use crate::limits;

/// Fewer non-whitespace characters than this means the page is a scan or nearly empty.
const MIN_TEXT_LAYER_CHARS: usize = 20;
/// A higher share of unmappable glyphs means the font encoding is broken.
const MAX_REPLACEMENT_SHARE: f64 = 0.05;

/// Converts one page, choosing the text layer or OCR, and finds what needs checking.
///
/// # Errors
/// Returns the reader's or engine's error; the caller keeps earlier pages.
pub fn convert_page(
    reader: &dyn PdfReader,
    ocr: &dyn OcrEngine,
    page: PageNumber,
) -> Result<Page, EngineError> {
    let (width_pt, height_pt) = reader.page_size(page)?;
    let layer = reader.text_layer(page)?;

    let (source, blocks) = if text_layer_is_good(layer.chars, layer.replacement_chars) {
        (PageSource::TextLayer, layer.blocks)
    } else {
        let image = reader.render(page, limits::render_dpi(width_pt, height_pt))?;
        (PageSource::Ocr, ocr.read(&image)?)
    };

    let mut converted = Page {
        number: page,
        width_pt,
        height_pt,
        source,
        blocks,
        checks: vec![],
    };
    converted.checks = checks::find(&converted);
    Ok(converted)
}

fn text_layer_is_good(chars: usize, replacement_chars: usize) -> bool {
    chars >= MIN_TEXT_LAYER_CHARS
        && (replacement_chars as f64) <= (chars as f64) * MAX_REPLACEMENT_SHARE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Block, BlockKind, CheckReason, Engine};
    use crate::engine::{PageImage, TextLayer};
    use std::cell::Cell;

    struct FakeReader {
        layer: TextLayer,
        renders: Cell<u32>,
    }

    impl PdfReader for FakeReader {
        fn page_count(&self) -> u32 {
            1
        }
        fn page_size(&self, _: PageNumber) -> Result<(f32, f32), EngineError> {
            Ok((612.0, 792.0))
        }
        fn text_layer(&self, _: PageNumber) -> Result<TextLayer, EngineError> {
            Ok(self.layer.clone())
        }
        fn render(&self, _: PageNumber, _: f32) -> Result<PageImage, EngineError> {
            self.renders.set(self.renders.get() + 1);
            Ok(PageImage {
                width: 1,
                height: 1,
                rgb: vec![255; 3],
            })
        }
    }

    struct FakeOcr;

    impl OcrEngine for FakeOcr {
        fn name(&self) -> &str {
            "fake"
        }
        fn read(&self, _: &PageImage) -> Result<Vec<Block>, EngineError> {
            Ok(vec![Block {
                kind: BlockKind::Table,
                bbox: None,
                markdown: "| a | b |\n|---|---|\n| 1 | 2 |".into(),
                confidence: Some(0.99),
                engine: Engine::Ocr {
                    name: "fake".into(),
                },
            }])
        }
    }

    fn reader(text: &str, replacement_chars: usize) -> FakeReader {
        FakeReader {
            layer: TextLayer {
                blocks: vec![Block {
                    kind: BlockKind::Paragraph,
                    bbox: None,
                    markdown: text.into(),
                    confidence: None,
                    engine: Engine::TextLayer,
                }],
                chars: text.chars().filter(|c| !c.is_whitespace()).count(),
                replacement_chars,
            },
            renders: Cell::new(0),
        }
    }

    fn page_one() -> PageNumber {
        PageNumber::new(1).unwrap()
    }

    #[test]
    fn good_text_layer_skips_ocr() {
        let r = reader("A digital page with plenty of real text on it.", 0);
        let page = convert_page(&r, &FakeOcr, page_one()).unwrap();
        assert_eq!(page.source, PageSource::TextLayer);
        assert_eq!(r.renders.get(), 0);
    }

    #[test]
    fn empty_text_layer_goes_to_ocr_and_flags_the_scanned_table() {
        let r = reader("", 0);
        let page = convert_page(&r, &FakeOcr, page_one()).unwrap();
        assert_eq!(page.source, PageSource::Ocr);
        assert_eq!(r.renders.get(), 1);
        assert!(
            page.checks
                .iter()
                .any(|c| c.reason == CheckReason::ScannedTable)
        );
    }

    #[test]
    fn garbled_text_layer_goes_to_ocr() {
        let r = reader("Plenty of characters but a broken font encoding here.", 10);
        let page = convert_page(&r, &FakeOcr, page_one()).unwrap();
        assert_eq!(page.source, PageSource::Ocr);
    }
}
