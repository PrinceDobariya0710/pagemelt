//! Scores a converter's Markdown against olmOCR-bench unit tests.
//!
//! Semantics follow allenai/olmocr `olmocr/bench/tests.py` (last changed
//! 2025-11-19, commit ab294c6), `table_parsing.py` (2025-10-28, commit
//! f9e0afc) and `repeatdetect.py`, read from `main` on 2026-12-27.
//! `benchmark.py` reports, per JSONL file, the share of tests that pass and then
//! averages those shares across files; callers do that aggregation over
//! [`Outcome::passed`].
//!
//! Deviations from the official code:
//! - `fuzz.ratio` / `fuzz.partial_ratio` are reimplemented (`fuzzy` module) as
//!   normalised Indel similarity, as rapidfuzz does, not Levenshtein.
//! - fuzzysearch `find_near_matches` becomes Sellers' algorithm; ties between
//!   equally good starts keep the earliest start.
//! - Markdown emphasis stripping scans `*`/`_` pairs by hand instead of the
//!   `(\*|_)(.*?)\1` regex, which the `regex` crate cannot express; the result
//!   is identical.
//! - HTML is read by a small tag scanner, not BeautifulSoup; nested tables are
//!   merged into the outer table and malformed HTML may differ.
//! - Only the test types in this benchmark subset are supported (table, present,
//!   absent, order, baseline); math, format and footnote lines are a load error.
//! - Official validation errors (empty text, `max_diffs` too large, duplicate
//!   ids) are not enforced.

mod fuzzy;
mod table;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

use table::{parse_html_tables, parse_markdown_tables};

/// Why a test file could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("cannot read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("line {line}: {source}")]
    Json {
        line: usize,
        source: serde_json::Error,
    },
    #[error("line {line}: unsupported test type {kind:?}")]
    UnknownType { line: usize, kind: String },
}

/// Fields every test carries.
#[derive(Debug, Clone, Deserialize)]
pub struct Head {
    pub pdf: String,
    pub page: u32,
    pub id: String,
    /// Edit budget for fuzzy matching.
    #[serde(default)]
    pub max_diffs: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TableTest {
    #[serde(flatten)]
    pub head: Head,
    pub cell: String,
    pub up: Option<String>,
    pub down: Option<String>,
    pub left: Option<String>,
    pub right: Option<String>,
    pub top_heading: Option<String>,
    pub left_heading: Option<String>,
    #[serde(default)]
    pub ignore_markdown_tables: bool,
}

/// Used by both `present` and `absent` tests.
#[derive(Debug, Clone, Deserialize)]
pub struct TextTest {
    #[serde(flatten)]
    pub head: Head,
    pub text: String,
    #[serde(default = "yes")]
    pub case_sensitive: bool,
    pub first_n: Option<usize>,
    pub last_n: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrderTest {
    #[serde(flatten)]
    pub head: Head,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BaselineTest {
    #[serde(flatten)]
    pub head: Head,
    /// Blank-page check: at most this many alphanumeric characters.
    pub max_length: Option<usize>,
    #[serde(default)]
    pub max_length_skips_image_alt_tags: bool,
    #[serde(default = "default_max_repeats")]
    pub max_repeats: usize,
    #[serde(default = "yes")]
    pub check_disallowed_characters: bool,
}

fn yes() -> bool {
    true
}
fn default_max_repeats() -> usize {
    30
}

/// One olmOCR-bench unit test.
#[derive(Debug, Clone)]
pub enum Test {
    Table(TableTest),
    Present(TextTest),
    Absent(TextTest),
    Order(OrderTest),
    Baseline(BaselineTest),
}

impl Test {
    fn head(&self) -> &Head {
        match self {
            Test::Table(t) => &t.head,
            Test::Present(t) | Test::Absent(t) => &t.head,
            Test::Order(t) => &t.head,
            Test::Baseline(t) => &t.head,
        }
    }

    pub fn pdf(&self) -> &str {
        &self.head().pdf
    }
    pub fn page(&self) -> u32 {
        self.head().page
    }
    pub fn id(&self) -> &str {
        &self.head().id
    }
}

/// Result of one test; `explanation` is empty when it passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub passed: bool,
    pub explanation: String,
}

impl Outcome {
    fn pass() -> Self {
        Self {
            passed: true,
            explanation: String::new(),
        }
    }
    fn fail(explanation: String) -> Self {
        Self {
            passed: false,
            explanation,
        }
    }
    fn when(passed: bool, explanation: impl FnOnce() -> String) -> Self {
        if passed {
            Self::pass()
        } else {
            Self::fail(explanation())
        }
    }
}

/// Load a JSONL test file. Blank lines are skipped.
///
/// Errors: unreadable file, malformed JSON or fields, or a test type outside
/// the supported subset; the error names the 1-based line.
pub fn load_tests(path: &Path) -> Result<Vec<Test>, LoadError> {
    let text = std::fs::read_to_string(path).map_err(|source| LoadError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| parse_test(i + 1, line))
        .collect()
}

fn parse_test(line: usize, text: &str) -> Result<Test, LoadError> {
    let json = |source| LoadError::Json { line, source };
    let value: serde_json::Value = serde_json::from_str(text).map_err(json)?;
    let kind = value.get("type").and_then(|t| t.as_str()).unwrap_or("");
    Ok(match kind {
        "table" => Test::Table(serde_json::from_value(value).map_err(json)?),
        "present" => Test::Present(serde_json::from_value(value).map_err(json)?),
        "absent" => Test::Absent(serde_json::from_value(value).map_err(json)?),
        "order" => Test::Order(serde_json::from_value(value).map_err(json)?),
        "baseline" => Test::Baseline(serde_json::from_value(value).map_err(json)?),
        other => {
            return Err(LoadError::UnknownType {
                line,
                kind: other.to_string(),
            });
        }
    })
}

/// Run one test against the Markdown a converter produced for its page.
pub fn check(test: &Test, markdown: &str) -> Outcome {
    match test {
        Test::Table(t) => check_table(t, markdown),
        Test::Present(t) => check_text(t, markdown, true),
        Test::Absent(t) => check_text(t, markdown, false),
        Test::Order(t) => check_order(t, markdown),
        Test::Baseline(t) => check_baseline(t, markdown),
    }
}

/// Compile a pattern written in this file; a bad literal is a programming error.
#[allow(clippy::expect_used)]
fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("pattern literal is valid")
}

static BR: LazyLock<Regex> = LazyLock::new(|| regex(r"<br/?>"));
static BOLD_STAR: LazyLock<Regex> = LazyLock::new(|| regex(r"\*\*(.*?)\*\*"));
static BOLD_UNDER: LazyLock<Regex> = LazyLock::new(|| regex(r"__(.*?)__"));
static B_TAG: LazyLock<Regex> = LazyLock::new(|| regex(r"</?[bi]>"));
static SPACE: LazyLock<Regex> = LazyLock::new(|| regex(r"\s+"));

/// Official `normalize_text`: strip emphasis, collapse whitespace, NFC, ASCII quotes and dashes.
fn normalize_text(text: &str) -> String {
    let text = BR.replace_all(text, " ");
    let text = BOLD_STAR.replace_all(&text, "$1");
    let text = BOLD_UNDER.replace_all(&text, "$1");
    let text = B_TAG.replace_all(&text, "");
    let text = strip_italics(&text);
    let text = SPACE.replace_all(&text, " ");
    text.nfc()
        .map(|c| match c {
            '‘' | '’' | '‚' => '\'',
            '“' | '”' | '„' => '"',
            '＿' => '_',
            '–' | '—' | '‑' | '‒' | '−' => '-',
            '\u{b5}' => '\u{3bc}',
            other => other,
        })
        .collect()
}

/// Remove `*x*` and `_x_` pairs on one line (regex `(\*|_)(.*?)\1`, left to right).
fn strip_italics(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let close = (c == '*' || c == '_')
            .then(|| {
                chars[i + 1..]
                    .iter()
                    .take_while(|&&x| x != '\n')
                    .position(|&x| x == c)
            })
            .flatten();
        match close {
            Some(offset) => {
                out.extend(&chars[i + 1..i + 1 + offset]);
                i += offset + 2;
            }
            None => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Similarity a fuzzy match must reach for an edit budget over `len` chars.
fn threshold(max_diffs: usize, len: usize) -> f64 {
    1.0 - max_diffs as f64 / len.max(1) as f64
}

/// Float slack so a score exactly on the threshold passes whichever way it rounds.
const EPS: f64 = 1e-9;

fn truncate(text: &str) -> String {
    text.chars().take(40).collect()
}

fn check_text(test: &TextTest, markdown: &str, expect_present: bool) -> Outcome {
    let mut query = normalize_text(&test.text);
    let mut content = normalize_text(markdown);
    if !test.case_sensitive {
        query = query.to_lowercase();
        content = content.to_lowercase();
    }
    let chars: Vec<char> = content.chars().collect();
    let head = |n: usize| chars[..n.min(chars.len())].iter().collect::<String>();
    let tail = |n: usize| {
        chars[chars.len().saturating_sub(n)..]
            .iter()
            .collect::<String>()
    };
    // Zero counts as unset, as in Python's truthiness checks.
    content = match (
        test.first_n.filter(|&n| n > 0),
        test.last_n.filter(|&n| n > 0),
    ) {
        (Some(f), Some(l)) => head(f) + &tail(l),
        (Some(f), None) => head(f),
        (None, Some(l)) => tail(l),
        (None, None) => content,
    };
    let needed = threshold(test.head.max_diffs, query.chars().count());
    let best = fuzzy::partial_ratio(&query, &content);
    let matched = best + EPS >= needed;
    let verb = if expect_present {
        "Expected"
    } else {
        "Expected absence of"
    };
    Outcome::when(matched == expect_present, || {
        format!(
            "{verb} '{}...' with threshold {needed} but best match ratio was {best:.3}",
            truncate(&query)
        )
    })
}

fn check_order(test: &OrderTest, markdown: &str) -> Outcome {
    let content = normalize_text(markdown);
    let (before, after) = (normalize_text(&test.before), normalize_text(&test.after));
    let budget = test.head.max_diffs;
    let before_starts = fuzzy::near_match_starts(&before, &content, budget);
    let after_starts = fuzzy::near_match_starts(&after, &content, budget);
    if before_starts.is_empty() {
        return Outcome::fail(format!(
            "'before' text '{}...' not found with max_l_dist {budget}",
            truncate(&before)
        ));
    }
    if after_starts.is_empty() {
        return Outcome::fail(format!(
            "'after' text '{}...' not found with max_l_dist {budget}",
            truncate(&after)
        ));
    }
    let ordered = before_starts.iter().min() < after_starts.iter().max();
    Outcome::when(ordered, || {
        format!(
            "Could not find a location where '{}...' appears before '{}...'.",
            truncate(&before),
            truncate(&after)
        )
    })
}

type Neighbours<'a> = Box<dyn Iterator<Item = usize> + 'a>;

fn check_table(test: &TableTest, markdown: &str) -> Outcome {
    let mut tables = Vec::new();
    if !test.ignore_markdown_tables {
        tables.extend(parse_markdown_tables(markdown));
    }
    tables.extend(parse_html_tables(markdown));
    if tables.is_empty() {
        return Outcome::fail("No tables found in the content".into());
    }
    let budget = test.head.max_diffs;
    let cell = normalize_text(&test.cell);
    let needed = threshold(budget, cell.chars().count()).max(0.5);
    let wanted = |text: &Option<String>| {
        text.as_deref()
            .map(normalize_text)
            .filter(|t| !t.is_empty())
    };
    let (up, down, left, right) = (
        wanted(&test.up),
        wanted(&test.down),
        wanted(&test.left),
        wanted(&test.right),
    );
    let (top_heading, left_heading) = (wanted(&test.top_heading), wanted(&test.left_heading));

    let mut failures = Vec::new();
    for table in &tables {
        let normalized: Vec<String> = table.cells.iter().map(|c| normalize_text(c)).collect();
        let relation_holds = |expected: &str, neighbours: &mut dyn Iterator<Item = usize>| {
            let needed = threshold(budget, expected.chars().count()).max(0.5);
            let best = neighbours
                .map(|n| fuzzy::ratio(expected, &normalized[n]))
                .fold(0.0, f64::max);
            (best + EPS >= needed).then_some(()).ok_or(format!(
                "No neighbour matches '{expected}' (best similarity: {best:.2})"
            ))
        };
        for (index, text) in normalized.iter().enumerate() {
            if fuzzy::ratio(&cell, text) + EPS < needed {
                continue;
            }
            let checks: [(&Option<String>, Neighbours<'_>); 6] = [
                (&up, Box::new(table.up(index).iter().copied())),
                (&down, Box::new(table.down(index).iter().copied())),
                (&left, Box::new(table.left(index).iter().copied())),
                (&right, Box::new(table.right(index).iter().copied())),
                (
                    &left_heading,
                    Box::new(table.left_heading(index).into_iter()),
                ),
                (&top_heading, Box::new(table.top_heading(index).into_iter())),
            ];
            let mut broken = Vec::new();
            for (expected, mut neighbours) in checks {
                if let Some(expected) = expected {
                    broken.extend(relation_holds(expected, &mut neighbours).err());
                }
            }
            if broken.is_empty() {
                return Outcome::pass();
            }
            failures.extend(broken);
        }
    }
    if failures.is_empty() {
        Outcome::fail(format!(
            "No cell matching '{cell}' found in any table with threshold {needed}"
        ))
    } else {
        Outcome::fail(format!(
            "Found cells matching '{cell}' but relationships were not satisfied: {}",
            failures.join("; ")
        ))
    }
}

static IMAGE: LazyLock<Regex> = LazyLock::new(|| regex(r"!\[.*?\]\(.*?\)"));

fn alphanumeric_len(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

fn check_baseline(test: &BaselineTest, markdown: &str) -> Outcome {
    if let Some(max) = test.max_length {
        let counted = if test.max_length_skips_image_alt_tags {
            alphanumeric_len(&IMAGE.replace_all(markdown, ""))
        } else {
            alphanumeric_len(markdown)
        };
        return Outcome::when(counted <= max, || {
            format!("{counted} characters were output for a page we expected to be blank")
        });
    }
    if alphanumeric_len(markdown) == 0 {
        return Outcome::fail("The text contains no alpha numeric characters".into());
    }
    let squashed = SPACE.replace_all(markdown, " ");
    let chars: Vec<char> = squashed.chars().collect();
    for size in 1..=5 {
        let count = trailing_repeats(&chars, size);
        if count > test.max_repeats {
            return Outcome::fail(format!(
                "Text ends with {count} repeating {size}-grams, invalid"
            ));
        }
    }
    let disallowed: BTreeSet<char> = markdown.chars().filter(|c| is_cjk_or_emoji(*c)).collect();
    if test.check_disallowed_characters && !disallowed.is_empty() {
        return Outcome::fail(format!(
            "Text contains disallowed characters {disallowed:?}"
        ));
    }
    Outcome::pass()
}

/// How many times the last `size` chars repeat back to back at the end of `text`.
fn trailing_repeats(text: &[char], size: usize) -> usize {
    if text.len() < size {
        return 0;
    }
    let target = &text[text.len() - size..];
    text.rchunks_exact(size)
        .take_while(|chunk| *chunk == target)
        .count()
}

fn is_cjk_or_emoji(c: char) -> bool {
    matches!(c,
        '\u{4e00}'..='\u{9fff}' | '\u{3040}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}'
        | '\u{1f600}'..='\u{1f64f}' | '\u{1f300}'..='\u{1f5ff}' | '\u{1f680}'..='\u{1f6ff}'
        | '\u{1f1e0}'..='\u{1f1ff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(max_diffs: usize) -> Head {
        Head {
            pdf: "x.pdf".into(),
            page: 1,
            id: "t".into(),
            max_diffs,
        }
    }

    fn table_test(cell: &str) -> TableTest {
        TableTest {
            head: head(0),
            cell: cell.into(),
            up: None,
            down: None,
            left: None,
            right: None,
            top_heading: None,
            left_heading: None,
            ignore_markdown_tables: false,
        }
    }

    #[test]
    fn huge_spans_from_model_output_do_not_exhaust_memory() {
        // Table models sometimes emit absurd spans; the grid must stay bounded.
        let html = r#"<table><tr><td rowspan="4000000000" colspan="4000000000">A</td><td>0.569</td></tr></table>"#;
        let outcome = check(&Test::Table(table_test("0.569")), html);
        assert!(outcome.passed, "{}", outcome.explanation);
    }

    fn text_test(text: &str, max_diffs: usize) -> TextTest {
        TextTest {
            head: head(max_diffs),
            text: text.into(),
            case_sensitive: true,
            first_n: None,
            last_n: None,
        }
    }

    const PIPE: &str =
        "| Name | A | B |\n|---|---|---|\n| BO | 0.569 | 0.2 |\n| BP | 0.7 | 0.9 |\n";

    #[test]
    fn pipe_table_passes_with_every_relation() {
        let mut t = table_test("0.569");
        t.left = Some("BO".into());
        t.right = Some("0.2".into());
        t.up = Some("A".into());
        t.down = Some("0.7".into());
        t.top_heading = Some("A".into());
        t.left_heading = Some("BO".into());
        assert!(check(&Test::Table(t), PIPE).passed);
    }

    #[test]
    fn wrong_label_fails() {
        let mut t = table_test("0.569");
        t.left_heading = Some("BP".into());
        assert!(!check(&Test::Table(t), PIPE).passed);
    }

    #[test]
    fn html_table_with_spans_passes() {
        let html = "<table><thead><tr><th rowspan=\"2\">Item</th><th colspan=\"2\">Year</th></tr>\
            <tr><th>2020</th><th>2021</th></tr></thead>\
            <tbody><tr><td>BO</td><td>1</td><td>2</td></tr></tbody></table>";
        let mut t = table_test("2");
        t.top_heading = Some("Year".into());
        t.up = Some("2021".into());
        t.left_heading = Some("BO".into());
        assert!(check(&Test::Table(t), html).passed);

        // The spanning header sits above both year columns.
        let mut t = table_test("1");
        t.top_heading = Some("2020".into());
        assert!(check(&Test::Table(t), html).passed);
    }

    #[test]
    fn labels_split_from_numbers_fail_left_heading() {
        let mut t = table_test("0.569");
        t.left_heading = Some("BO".into());
        let test = Test::Table(t);

        let two_tables = "| BO |\n| BP |\n\n| 0.569 |\n| 0.7 |\n";
        assert!(!check(&test, two_tables).passed);

        let labels_above = "BO\nBP\n\n| 0.569 |\n| 0.7 |\n";
        assert!(!check(&test, labels_above).passed);
    }

    #[test]
    fn no_table_fails_with_reason() {
        let out = check(&Test::Table(table_test("x")), "plain text");
        assert!(!out.passed);
        assert!(out.explanation.contains("No tables"));
    }

    #[test]
    fn table_cell_fuzzy_budget() {
        let mut strict = table_test("0.569");
        let md = "| h | v |\n|---|---|\n| BO | 0.568 |\n";
        strict.left = Some("BO".into());
        assert!(!check(&Test::Table(strict.clone()), md).passed);
        strict.head.max_diffs = 1;
        assert!(check(&Test::Table(strict), md).passed);
    }

    #[test]
    fn present_and_absent() {
        let md = "The **quick** brown fox\njumps over the lazy dog";
        assert!(check(&Test::Present(text_test("quick brown fox jumps", 0)), md).passed);
        assert!(!check(&Test::Present(text_test("quick brown cat", 0)), md).passed);
        assert!(check(&Test::Present(text_test("quick brown cat", 3)), md).passed);
        assert!(check(&Test::Absent(text_test("purple elephant", 0)), md).passed);
        assert!(!check(&Test::Absent(text_test("lazy dog", 0)), md).passed);
    }

    #[test]
    fn case_and_window_options() {
        let md = "Alpha beta gamma delta";
        let mut t = text_test("ALPHA", 0);
        assert!(!check(&Test::Present(t.clone()), md).passed);
        t.case_sensitive = false;
        assert!(check(&Test::Present(t.clone()), md).passed);
        t.text = "delta".into();
        t.first_n = Some(10);
        assert!(!check(&Test::Present(t.clone()), md).passed);
        t.first_n = None;
        t.last_n = Some(10);
        assert!(check(&Test::Present(t), md).passed);
    }

    #[test]
    fn normalisation_unifies_quotes_dashes_and_emphasis() {
        let md = "It\u{2019}s a \u{201c}test\u{201d} \u{2013} *really*";
        assert!(check(&Test::Present(text_test("It's a \"test\" - really", 0)), md).passed);
    }

    #[test]
    fn order_tests() {
        let order = |before: &str, after: &str, d| {
            Test::Order(OrderTest {
                head: head(d),
                before: before.into(),
                after: after.into(),
            })
        };
        let md = "first part here\n\nsecond part there";
        assert!(check(&order("first part", "second part", 0), md).passed);
        assert!(!check(&order("second part", "first part", 0), md).passed);
        assert!(!check(&order("first part", "missing words", 0), md).passed);
        assert!(check(&order("frist part", "second part", 2), md).passed);
    }

    #[test]
    fn baseline_checks() {
        let base = |max_length| {
            Test::Baseline(BaselineTest {
                head: head(0),
                max_length,
                max_length_skips_image_alt_tags: false,
                max_repeats: 30,
                check_disallowed_characters: true,
            })
        };
        assert!(check(&base(None), "some text").passed);
        assert!(!check(&base(None), "  \n ").passed);
        assert!(!check(&base(None), &"ab ".repeat(40)).passed);
        assert!(!check(&base(None), "text \u{4e2d}").passed);
        assert!(check(&base(Some(5)), "abc").passed);
        assert!(!check(&base(Some(5)), "abcdefgh").passed);
    }

    #[test]
    fn unknown_type_names_the_line() {
        let err = parse_test(7, r#"{"pdf":"a","page":1,"id":"i","type":"math"}"#).unwrap_err();
        assert!(err.to_string().contains("line 7"));
    }

    #[test]
    fn real_files_load_with_expected_counts() {
        let dir = Path::new("/Users/princekumar/Desktop/code/repo/pagemelt/bench/data/olmocr");
        let (tables, scans) = (dir.join("table_tests.jsonl"), dir.join("old_scans.jsonl"));
        if !tables.exists() || !scans.exists() {
            eprintln!("skipping: olmOCR data not downloaded");
            return;
        }
        let tables = load_tests(&tables).unwrap();
        assert_eq!(tables.len(), 1022);
        let table_count = tables
            .iter()
            .filter(|t| matches!(t, Test::Table(_)))
            .count();
        assert_eq!(table_count, 1020);
        assert_eq!(load_tests(&scans).unwrap().len(), 526);
    }
}
