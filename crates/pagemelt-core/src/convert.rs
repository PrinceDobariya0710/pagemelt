//! The page router: text layer when it is good, OCR otherwise.

use crate::checks;
use crate::document::{
    Block, BlockId, BlockKind, Check, CheckReason, Engine, Page, PageNumber, PageSource,
};
use crate::engine::{EngineError, OcrEngine, PdfReader};
use crate::limits;
use crate::options::EngineChoice;

/// Fewer non-whitespace characters than this means the page is a scan or nearly empty.
const MIN_TEXT_LAYER_CHARS: usize = 20;
/// A higher share of unmappable glyphs means the font encoding is broken.
const MAX_REPLACEMENT_SHARE: f64 = 0.05;

/// Converts one page with the chosen engine and finds what needs checking.
///
/// # Errors
/// Returns the reader's or engine's error; the caller keeps earlier pages.
pub fn convert_page(
    reader: &dyn PdfReader,
    ocr: &dyn OcrEngine,
    page: PageNumber,
    choice: EngineChoice,
) -> Result<Page, EngineError> {
    let (width_pt, height_pt) = reader.page_size(page)?;
    // OCR of every page never looks at the text layer, so a broken one cannot fail it.
    let layer = match choice {
        EngineChoice::OcrEveryPage | EngineChoice::Chandra => None,
        // Indra replaces the OCR engine; good text layers are still used as they are.
        EngineChoice::Auto
        | EngineChoice::TextLayerOnly
        | EngineChoice::Indra
        | EngineChoice::IndraTiny => Some(reader.text_layer(page)?),
    };
    let poor = layer
        .as_ref()
        .is_some_and(|l| !text_layer_is_good(l.chars, l.replacement_chars));

    let (source, blocks) = match layer {
        Some(layer) if !poor || choice == EngineChoice::TextLayerOnly => {
            (PageSource::TextLayer, layer.blocks)
        }
        _ => {
            let dpi = limits::render_dpi(width_pt, height_pt, ocr.dpi());
            let image = reader.render(page, dpi)?;
            (PageSource::Ocr, ocr.read(&image)?)
        }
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
    if poor && choice == EngineChoice::TextLayerOnly {
        flag_poor_text_layer(&mut converted);
    }
    Ok(converted)
}

/// A check points at a block, so an empty page gets an empty one to point at.
fn flag_poor_text_layer(page: &mut Page) {
    if page.blocks.is_empty() {
        page.blocks.push(Block {
            kind: BlockKind::Paragraph,
            bbox: None,
            markdown: String::new(),
            confidence: None,
            engine: Engine::TextLayer,
        });
    }
    page.checks.push(Check {
        block: BlockId {
            page: page.number,
            index: 0,
        },
        reason: CheckReason::PoorTextLayer,
    });
}

fn text_layer_is_good(chars: usize, replacement_chars: usize) -> bool {
    chars >= MIN_TEXT_LAYER_CHARS
        && (replacement_chars as f64) <= (chars as f64) * MAX_REPLACEMENT_SHARE
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let page = convert_page(&r, &FakeOcr, page_one(), EngineChoice::Auto).unwrap();
        assert_eq!(page.source, PageSource::TextLayer);
        assert_eq!(r.renders.get(), 0);
    }

    #[test]
    fn empty_text_layer_goes_to_ocr_and_flags_the_scanned_table() {
        let r = reader("", 0);
        let page = convert_page(&r, &FakeOcr, page_one(), EngineChoice::Auto).unwrap();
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
        let page = convert_page(&r, &FakeOcr, page_one(), EngineChoice::Auto).unwrap();
        assert_eq!(page.source, PageSource::Ocr);
    }

    fn run(text: &str, choice: EngineChoice) -> (Page, u32) {
        let r = reader(text, 0);
        let page = convert_page(&r, &FakeOcr, page_one(), choice).unwrap();
        (page, r.renders.get())
    }

    const DIGITAL: &str = "A digital page with plenty of real text on it.";

    #[test]
    fn text_layer_only_never_ocrs_and_flags_an_empty_page() {
        let (page, renders) = run("", EngineChoice::TextLayerOnly);
        assert_eq!((page.source, renders), (PageSource::TextLayer, 0));
        assert_eq!(page.checks[0].reason, CheckReason::PoorTextLayer);
        let (good, _) = run(DIGITAL, EngineChoice::TextLayerOnly);
        assert!(good.checks.is_empty());

        let mut blank = page;
        blank.blocks.clear();
        flag_poor_text_layer(&mut blank);
        assert_eq!(blank.blocks.len(), 1);
    }

    #[test]
    fn ocr_every_page_ignores_a_good_text_layer() {
        let (page, renders) = run(DIGITAL, EngineChoice::OcrEveryPage);
        assert_eq!((page.source, renders), (PageSource::Ocr, 1));
        let (page, renders) = run(DIGITAL, EngineChoice::Chandra);
        assert_eq!((page.source, renders), (PageSource::Ocr, 1));
    }
}
