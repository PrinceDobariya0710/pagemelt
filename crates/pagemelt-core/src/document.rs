//! The document model. Markdown and every export derive from it.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Identifies a document within one library session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocumentId(pub u64);

/// A 1-based page number. Zero is unrepresentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PageNumber(pub NonZeroU32);

impl PageNumber {
    /// Returns `None` for zero.
    pub fn new(n: u32) -> Option<Self> {
        NonZeroU32::new(n).map(Self)
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }
}

/// A block's position: its page and its index in that page's block list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BlockId {
    pub page: PageNumber,
    pub index: u32,
}

/// A box as fractions of the page (0 to 1, origin top left), so any zoom can scale it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BBox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl BBox {
    /// Converts a box in pixels of a `width` x `height` image to page fractions,
    /// clamped to the page. Returns `None` for an empty image or an empty box.
    pub fn from_pixels(px: [f32; 4], width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let (w, h) = (width as f32, height as f32);
        let b = Self {
            x0: (px[0] / w).clamp(0.0, 1.0),
            y0: (px[1] / h).clamp(0.0, 1.0),
            x1: (px[2] / w).clamp(0.0, 1.0),
            y1: (px[3] / h).clamp(0.0, 1.0),
        };
        (b.x1 > b.x0 && b.y1 > b.y0).then_some(b)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockKind {
    Heading { level: u8 },
    Paragraph,
    ListItem,
    Table,
    Figure,
    Caption,
    Formula,
    PageHeader,
    PageFooter,
}

/// The engine name on blocks read by Indra OCR.
pub const INDRA_NAME: &str = "Indra";

/// Which engine produced a block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    TextLayer,
    Ocr { name: String },
}

/// One piece of a page: a heading, paragraph, table and so on.
///
/// `markdown` is the block's own Markdown; tables are GitHub pipe tables or HTML
/// when they have merged cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Block {
    pub kind: BlockKind,
    pub bbox: Option<BBox>,
    pub markdown: String,
    /// 0 to 1 when the engine reports it. Low confidence shows where to look;
    /// high confidence is not proof.
    pub confidence: Option<f32>,
    pub engine: Engine,
}

/// Why a block needs a person to look at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CheckReason {
    LowConfidence,
    ScannedTable,
    UnevenTableRows,
    EmptyLabelColumn,
    PoorTextLayer,
    /// The text layer stores a currency sign (usually the rupee) as a letter or backtick.
    CurrencyGlyph,
    /// The text layer holds characters a wrong font mapping leaves behind.
    GarbledText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Check {
    pub block: BlockId,
    pub reason: CheckReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum PageSource {
    TextLayer,
    Ocr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Page {
    pub number: PageNumber,
    pub width_pt: f32,
    pub height_pt: f32,
    pub source: PageSource,
    pub blocks: Vec<Block>,
    pub checks: Vec<Check>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Document {
    pub id: DocumentId,
    pub path: PathBuf,
    pub pages: Vec<Page>,
}

/// User fixes, kept apart from engine output so a page retry never loses them.
/// Converting the whole document again drops them.
pub type Fixes = BTreeMap<BlockId, String>;

/// Where a document is in its life. Finished pages are kept on failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Waiting,
    Converting { done: u32, total: u32 },
    Check { count: u32 },
    Ready,
    Failed { page: Option<u32>, reason: String },
}

impl JobState {
    /// The state a finished document lands in: Check if anything is left to check.
    pub fn finished(open_checks: usize) -> Self {
        match u32::try_from(open_checks) {
            Ok(0) => Self::Ready,
            Ok(count) => Self::Check { count },
            Err(_) => Self::Check { count: u32::MAX },
        }
    }
}

/// The document as one Markdown string, with user fixes applied. Each page sits
/// between `*Page N of T*` and `*End of page N of T*` lines, and pages are split by
/// `---`, so a model reading the whole text knows where every page starts and
/// ends. The desktop's `documentMarkdown` writes the same format.
pub fn to_markdown(doc: &Document, fixes: &Fixes) -> String {
    // shortcut: T is the last converted page, so it is one short when the PDF's last
    // page failed; store the PDF's page count on `Document` if that matters.
    let total = doc.pages.iter().map(|p| p.number.get()).max().unwrap_or(0);
    let pages: Vec<String> = doc
        .pages
        .iter()
        .map(|page| {
            let n = page.number.get();
            let mut parts = vec![format!("*Page {n} of {total}*")];
            for (index, block) in page.blocks.iter().enumerate() {
                let id = BlockId {
                    page: page.number,
                    index: index as u32,
                };
                let text = fixes.get(&id).unwrap_or(&block.markdown);
                if !text.trim().is_empty() {
                    parts.push(text.trim_end().to_owned());
                }
            }
            parts.push(format!("*End of page {n} of {total}*"));
            parts.join("\n\n")
        })
        .collect();
    let mut out = pages.join("\n\n---\n\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(markdown: &str) -> Block {
        Block {
            kind: BlockKind::Paragraph,
            bbox: None,
            markdown: markdown.into(),
            confidence: None,
            engine: Engine::TextLayer,
        }
    }

    fn page(n: u32, blocks: Vec<Block>) -> Page {
        Page {
            number: PageNumber::new(n).unwrap(),
            width_pt: 612.0,
            height_pt: 792.0,
            source: PageSource::TextLayer,
            blocks,
            checks: vec![],
        }
    }

    #[test]
    fn markdown_joins_blocks_and_applies_fixes() {
        let doc = Document {
            id: DocumentId(1),
            path: "a.pdf".into(),
            pages: vec![
                page(1, vec![block("# Title"), block("   "), block("3,500")]),
                page(2, vec![block("End.\n")]),
            ],
        };
        let mut fixes = Fixes::new();
        let fixed = BlockId {
            page: PageNumber::new(1).unwrap(),
            index: 2,
        };
        fixes.insert(fixed, "13,500".into());
        assert_eq!(
            to_markdown(&doc, &fixes),
            "*Page 1 of 2*\n\n# Title\n\n13,500\n\n*End of page 1 of 2*\n\n---\n\n\
             *Page 2 of 2*\n\nEnd.\n\n*End of page 2 of 2*\n"
        );
    }

    #[test]
    fn empty_document_gives_empty_markdown() {
        let doc = Document {
            id: DocumentId(1),
            path: "a.pdf".into(),
            pages: vec![],
        };
        assert_eq!(to_markdown(&doc, &Fixes::new()), "");
    }

    #[test]
    fn page_zero_is_unrepresentable() {
        assert!(PageNumber::new(0).is_none());
    }

    #[test]
    fn bbox_from_pixels_clamps_and_rejects_empty() {
        let b = BBox::from_pixels([-10.0, 50.0, 300.0, 100.0], 200, 100).unwrap();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (0.0, 0.5, 1.0, 1.0));
        assert!(BBox::from_pixels([10.0, 10.0, 10.0, 20.0], 200, 100).is_none());
        assert!(BBox::from_pixels([0.0, 0.0, 1.0, 1.0], 0, 100).is_none());
    }

    #[test]
    fn finished_state_depends_on_open_checks() {
        assert_eq!(JobState::finished(0), JobState::Ready);
        assert_eq!(JobState::finished(2), JobState::Check { count: 2 });
    }
}
