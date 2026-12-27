//! Finds the blocks a person should look at. OCR confidence alone cannot find a
//! broken table (the text can be right and the structure wrong), so tables get
//! their own structural checks.

use std::ops::Range;

use crate::document::{BlockId, BlockKind, Check, CheckReason, Engine, Page};

/// OCR lines below this confidence are flagged.
const LOW_CONFIDENCE: f32 = 0.80;

/// What fonts without a real rupee sign put in its place.
const CURRENCY_STAND_INS: [char; 3] = ['`', 'C', 'H'];
/// This many odd characters, making up this share of the block, mean a broken font
/// mapping. Both, so a lone symbol-font bullet stays clean.
const MIN_ODD_CHARS: usize = 3;
const MIN_ODD_SHARE: f64 = 0.10;
/// UTF-8 read as Latin-1 is unmistakable, so two sequences are enough.
const MIN_MOJIBAKE: usize = 2;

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
        if block.engine == Engine::TextLayer {
            if has_currency_glyph(&block.markdown) {
                flag(CheckReason::CurrencyGlyph);
            }
            if is_garbled(&block.markdown) {
                flag(CheckReason::GarbledText);
            }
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

/// A stand-in glyph where only a currency sign makes sense: `(C in crore)`,
/// `H in lakh`, `` ` 12,345 `` or `C 500 crore`. The letter alone proves nothing, so
/// an amount has to follow it.
fn has_currency_glyph(text: &str) -> bool {
    currency_stand_ins(text).next().is_some()
}

/// `markdown` with every stand-in [`has_currency_glyph`] finds replaced by `₹`.
pub(crate) fn replace_currency_glyphs(markdown: &str) -> String {
    let mut fixed = String::with_capacity(markdown.len());
    let mut copied = 0;
    for found in currency_stand_ins(markdown) {
        fixed.push_str(&markdown[copied..found.start]);
        fixed.push('₹');
        copied = found.end;
    }
    fixed.push_str(&markdown[copied..]);
    fixed
}

/// Byte ranges of the stand-ins in `text`, in order. A backtick's Markdown escape is
/// part of its range.
fn currency_stand_ins(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    text.char_indices()
        .filter(|(_, c)| CURRENCY_STAND_INS.contains(c))
        .filter(|&(at, glyph)| stands_for_currency(text, at, glyph))
        .map(|(at, glyph)| {
            let escaped = glyph == '`' && text[..at].ends_with('\\');
            at - usize::from(escaped)..at + glyph.len_utf8()
        })
}

fn stands_for_currency(text: &str, at: usize, glyph: char) -> bool {
    let before = &text[..at];
    // Part of a word or code ("ABC", "B.C"), not a sign of its own.
    if before
        .chars()
        .next_back()
        .is_some_and(|c| !c.is_whitespace() && !"(|>*_\\".contains(c))
    {
        return false;
    }
    let after = &text[at + glyph.len_utf8()..];
    let rest = after.trim_start();
    if let Some(unit) = rest.strip_prefix("in ").filter(|_| rest != after) {
        // "Class C in thousands" is a sentence, so Western units need "(" or a backtick.
        return starts_with_word(unit, &["crore", "lakh", "lac"])
            || ((glyph == '`' || before.trim_end().ends_with('('))
                && starts_with_word(unit, &["million", "billion", "thousand"]));
    }
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .unwrap_or(rest.len());
    let (number, tail) = rest.split_at(end);
    number.starts_with(|c: char| c.is_ascii_digit())
        && (is_grouped(number)
            || starts_with_word(
                tail.trim_start(),
                &["crore", "lakh", "lac", "million", "billion"],
            ))
}

/// Whether `text` starts with one of `words`, or its plural, in any case.
fn starts_with_word(text: &str, words: &[&str]) -> bool {
    let first = text
        .split(|c: char| !c.is_alphabetic())
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    words.contains(&first.strip_suffix('s').unwrap_or(&first))
}

/// Indian (`1,23,456`) or Western (`123,456`) digit grouping.
fn is_grouped(number: &str) -> bool {
    let whole = number.split('.').next().unwrap_or_default();
    let mut groups: Vec<&str> = whole.trim_end_matches(',').split(',').collect();
    let (Some(last), false) = (groups.pop(), groups.is_empty()) else {
        return false;
    };
    last.len() == 3
        && groups.remove(0).len() <= 3
        && groups.iter().all(|g| matches!(g.len(), 2 | 3))
}

/// Replacement, private-use and control characters, or UTF-8 read as Latin-1
/// (`Ã©`, `â€™`). Other scripts are never counted: they may be the document's own.
// shortcut: letters mapped to the wrong ordinary letters pass; catching them needs a
// dictionary per language.
fn is_garbled(text: &str) -> bool {
    let (mut visible, mut odd, mut mojibake) = (0usize, 0usize, 0);
    let mut previous = ' ';
    for c in text.chars() {
        let continuation = ('\u{80}'..='\u{bf}').contains(&c);
        if (matches!(previous, 'Ã' | 'Â') && continuation) || (previous == 'â' && c == '€') {
            mojibake += 1;
        }
        previous = c;
        if c.is_whitespace() {
            continue;
        }
        visible += 1;
        if c == '\u{fffd}' || c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c) {
            odd += 1;
        }
    }
    mojibake >= MIN_MOJIBAKE
        || (odd >= MIN_ODD_CHARS && odd as f64 >= visible as f64 * MIN_ODD_SHARE)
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

    const NOT_CURRENCY: &[&str] = &[
        "Vitamin C in the diet",
        "Vitamin C in thousands of foods",
        "Class C in 2,500 homes",
        "See section C 3 of the report",
        "Plan C 2024 and H 1 results",
        "ABC 1,234 and H2O",
        "Appendix B.C 1,000",
        "Run `make` then `5` times",
        "(₹ in crore)",
        "C, 1,000 units",
    ];

    #[test]
    fn rupee_stored_as_another_glyph_is_flagged() {
        for text in [
            "(C in crore)",
            "**( H in Lakhs)**",
            "Amounts are H in lakh unless stated",
            "(C in million)",
            "Revenue of ` 12,345",
            "| Total | C 1,234.56 |",
            "| Total | H1,23,456 |",
            "Dividend of \\` 9 crore",
            "` in thousands",
        ] {
            assert!(has_currency_glyph(text), "{text}");
        }
        for text in NOT_CURRENCY {
            assert!(!has_currency_glyph(text), "{text}");
            assert_eq!(replace_currency_glyphs(text), *text);
        }
    }

    #[test]
    fn stand_ins_are_replaced_with_the_rupee_sign() {
        for (text, fixed) in [
            ("(C in crore)", "(₹ in crore)"),
            ("| Total | C 1,234.56 |", "| Total | ₹ 1,234.56 |"),
            ("\\` 9 crore", "₹ 9 crore"),
            ("` in thousands", "₹ in thousands"),
            (
                "**( H in Lakhs)** Vitamin C, H1,23,456",
                "**( ₹ in Lakhs)** Vitamin C, ₹1,23,456",
            ),
        ] {
            assert_eq!(replace_currency_glyphs(text), fixed);
        }
    }

    #[test]
    fn broken_font_mappings_are_flagged() {
        for text in [
            "The companyâ€™s â€œnet worth",
            "RÃ©sumÃ© of results",
            "\u{f041}\u{f042}\u{f043}\u{f044} 2024",
            "Ann\u{1}\u{2}\u{3}al report",
            "\u{fffd}\u{fffd}\u{fffd} Limited",
        ] {
            assert!(is_garbled(text), "{text:?}");
        }
        for text in [
            "\u{f0b7} Revenue grew in every segment this year",
            "SÃO PAULO, Âge, château, naïve café, 25 °C ± 2 µm",
            "रिलायंस इंडस्ट्रीज़ लिमिटेड का वार्षिक विवरण",
            "年度報告 Ελληνικά Отчёт العربية",
            "one stray â€™ only",
            "a\tb\nc",
            "",
        ] {
            assert!(!is_garbled(text), "{text:?}");
        }
    }

    #[test]
    fn extraction_issues_are_only_raised_on_the_text_layer() {
        let text = "(C in crore) â€™â€™";
        let p = page_with(BlockKind::Paragraph, text, Engine::TextLayer, None);
        assert_eq!(
            reasons(&p),
            vec![CheckReason::CurrencyGlyph, CheckReason::GarbledText]
        );
        let ocr = Engine::Ocr { name: "x".into() };
        let p = page_with(BlockKind::Paragraph, text, ocr, Some(0.99));
        assert!(reasons(&p).is_empty());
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
