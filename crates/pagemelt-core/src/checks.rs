//! Finds the blocks a person should look at. OCR confidence alone cannot find a
//! broken table (the text can be right and the structure wrong), so tables get
//! their own structural checks.

use crate::document::{BlockId, BlockKind, CHANDRA_NAME, Check, CheckReason, Engine, Page};

/// OCR lines below this confidence are flagged.
const LOW_CONFIDENCE: f32 = 0.80;

/// All checks for one page, in block order.
pub fn find(page: &Page) -> Vec<Check> {
    let mut found = Vec::new();
    for (index, block) in page.blocks.iter().enumerate() {
        let id = BlockId {
            page: page.number,
            index: index as u32,
        };
        let mut flag = |reason| found.push(Check { block: id, reason });
        let from_ocr = matches!(block.engine, Engine::Ocr { .. });

        if from_ocr && block.confidence.is_some_and(|c| c < LOW_CONFIDENCE) {
            flag(CheckReason::LowConfidence);
        }
        if matches!(&block.engine, Engine::Ocr { name } if name == CHANDRA_NAME) {
            flag(CheckReason::ModelOutput);
        }
        if block.kind != BlockKind::Table {
            continue;
        }
        if from_ocr {
            flag(CheckReason::ScannedTable);
        }
        let rows = pipe_rows(&block.markdown);
        if rows_are_uneven(&rows) {
            flag(CheckReason::UnevenTableRows);
        }
        if label_column_is_empty(&rows) {
            flag(CheckReason::EmptyLabelColumn);
        }
    }
    found
}

/// Cells of each pipe-table row, skipping the `|---|` divider. HTML tables yield
/// no rows; they are covered by the ScannedTable flag instead.
fn pipe_rows(markdown: &str) -> Vec<Vec<&str>> {
    markdown
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('|'))
        .filter(|l| !l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')))
        .map(|l| {
            l.trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn rows_are_uneven(rows: &[Vec<&str>]) -> bool {
    rows.windows(2).any(|w| w[0].len() != w[1].len())
}

/// Body rows with numbers but no label: the "labels split from numbers" failure.
fn label_column_is_empty(rows: &[Vec<&str>]) -> bool {
    let body = rows.get(1..).unwrap_or_default();
    let missing = body
        .iter()
        .filter(|r| {
            r.first().is_some_and(|c| c.is_empty()) && r.iter().skip(1).any(|c| !c.is_empty())
        })
        .count();
    !body.is_empty() && missing * 2 >= body.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Block, PageNumber, PageSource};

    fn page_with(kind: BlockKind, markdown: &str, engine: Engine, confidence: Option<f32>) -> Page {
        Page {
            number: PageNumber::new(1).unwrap(),
            width_pt: 612.0,
            height_pt: 792.0,
            source: PageSource::TextLayer,
            blocks: vec![Block {
                kind,
                bbox: None,
                markdown: markdown.into(),
                confidence,
                engine,
            }],
            checks: vec![],
        }
    }

    fn reasons(page: &Page) -> Vec<CheckReason> {
        find(page).into_iter().map(|c| c.reason).collect()
    }

    const GOOD: &str = "| Item | Qty |\n|---|---|\n| Room | 3 |\n| Meals | 2 |";

    #[test]
    fn clean_digital_table_needs_no_check() {
        let p = page_with(BlockKind::Table, GOOD, Engine::TextLayer, None);
        assert!(reasons(&p).is_empty());
    }

    #[test]
    fn scanned_tables_are_always_flagged() {
        let ocr = Engine::Ocr { name: "x".into() };
        let p = page_with(BlockKind::Table, GOOD, ocr, Some(0.99));
        assert_eq!(reasons(&p), vec![CheckReason::ScannedTable]);
    }

    #[test]
    fn labels_split_from_numbers_are_flagged() {
        let split = "| Item | Qty |\n|---|---|\n| | 3 |\n| | 2 |";
        let p = page_with(BlockKind::Table, split, Engine::TextLayer, None);
        assert_eq!(reasons(&p), vec![CheckReason::EmptyLabelColumn]);
    }

    #[test]
    fn uneven_rows_are_flagged() {
        let uneven = "| Item | Qty |\n|---|---|\n| Room | 3 | 13,500 |";
        let p = page_with(BlockKind::Table, uneven, Engine::TextLayer, None);
        assert_eq!(reasons(&p), vec![CheckReason::UnevenTableRows]);
    }

    #[test]
    fn chandra_output_is_always_flagged() {
        let chandra = Engine::Ocr {
            name: CHANDRA_NAME.into(),
        };
        let p = page_with(BlockKind::Paragraph, "text", chandra, None);
        assert_eq!(reasons(&p), vec![CheckReason::ModelOutput]);
    }

    #[test]
    fn low_confidence_ocr_text_is_flagged_but_text_layer_is_not() {
        let ocr = Engine::Ocr { name: "x".into() };
        let p = page_with(BlockKind::Paragraph, "3,500", ocr, Some(0.4));
        assert_eq!(reasons(&p), vec![CheckReason::LowConfidence]);
        let p = page_with(BlockKind::Paragraph, "3,500", Engine::TextLayer, Some(0.4));
        assert!(reasons(&p).is_empty());
    }
}
