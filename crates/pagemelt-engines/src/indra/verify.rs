//! The false-table verifier: a logistic model over features of each table block
//! (`table_verify.json`; `indra_ocr/table_verify.py`, Apache-2.0).

use std::collections::HashMap;

use serde_json::Value;

use super::crop::percentiles;
use super::detect::Rect;
use super::img::{Gray, median};
use super::layout::Grid;
use super::order::{CLASSES, class_of};

#[derive(Debug)]
pub(super) struct Verifier {
    features: Vec<String>,
    mean: Vec<f64>,
    scale: Vec<f64>,
    weights: Vec<f64>,
    bias: f64,
    threshold: f64,
}

/// A table block under test.
pub(super) struct Block<'a> {
    pub lines: &'a [usize],
    pub boxes: &'a [Rect],
    pub texts: &'a [&'a str],
    pub cls: &'a [f32],
    pub grid: Option<&'a Grid>,
    pub from_table_model: bool,
    pub tables_on_page: usize,
}

/// Share of rows of `ink` (`w` wide) that an opening with a `length` x 1 line keeps.
fn run_share(ink: &[bool], w: usize, length: usize) -> f64 {
    let a = length / 2;
    let b = length - 1 - a;
    let kept = ink
        .chunks(w)
        .filter(|row| {
            let all = |part: &[bool]| part.iter().all(|&v| v);
            all(row)
                || (b < w && all(&row[..b + 1]))
                || (a < w && all(&row[w - a - 1..]))
                || (length <= w && row.split(|&v| !v).any(|run| run.len() >= length))
        })
        .count();
    kept as f64 / (ink.len() / w) as f64
}

/// Share of the block's height and width covered by long dark strokes.
fn ruling(gray: &Gray, b: Rect) -> (f64, f64) {
    let x0 = (b[0] - 4.0).max(0.0) as usize;
    let y0 = (b[1] - 4.0).max(0.0) as usize;
    let x1 = ((b[2] + 4.0).max(0.0) as usize).min(gray.w);
    let y1 = ((b[3] + 4.0).max(0.0) as usize).min(gray.h);
    if x1 < x0 + 4 || y1 < y0 + 4 {
        return (0.0, 0.0);
    }
    let crop = gray.crop(x0, y0, x1, y1);
    let mut histogram = [0; 256];
    crop.d.iter().for_each(|&v| histogram[usize::from(v)] += 1);
    let [middle] = percentiles(&histogram, [0.5]);
    let limit = (middle as i64 - 30).clamp(0, 160) as u8;
    let ink: Vec<bool> = crop.d.iter().map(|&v| v < limit).collect();
    let turned: Vec<bool> = (0..crop.w)
        .flat_map(|x| (0..crop.h).map(move |y| (x, y)))
        .map(|(x, y)| ink[y * crop.w + x])
        .collect();
    (
        run_share(&ink, crop.w, (crop.w / 3).max(8)),
        run_share(&turned, crop.h, (crop.h / 3).max(8)),
    )
}

fn mean(values: impl IntoIterator<Item = f64>) -> f64 {
    let (sum, n) = values
        .into_iter()
        .fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
    if n == 0 { 0.0 } else { sum / n as f64 }
}

fn deviation(values: &[f64]) -> f64 {
    let m = mean(values.iter().copied());
    mean(values.iter().map(|v| (v - m) * (v - m))).sqrt()
}

fn share<T>(items: &[T], test: impl Fn(&T) -> bool) -> f64 {
    items.iter().filter(|i| test(i)).count() as f64 / items.len().max(1) as f64
}

/// Math symbols: `$`, a LaTeX command, or an operator.
fn math_tokens(text: &str) -> usize {
    let mut count = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let mut letters = 0;
            while chars.next_if(char::is_ascii_alphabetic).is_some() {
                letters += 1;
            }
            count += usize::from(letters > 0);
        } else if "$=+×÷±∑∫√∞≤≥≠≈^_{}".contains(c) {
            count += 1;
        }
    }
    count
}

fn is_number(cell: &str) -> bool {
    !cell.is_empty()
        && cell
            .chars()
            .all(|c| c.is_whitespace() || c.is_ascii_digit() || "$€£¥%()+-–.,:/".contains(c))
}

/// How the block's lines sit in rows and columns.
fn alignment(b: &[Rect], f: &mut HashMap<String, f64>) {
    let h = match median(b.iter().map(|b| b[3] - b[1]).collect()) {
        0.0 => 1.0,
        h => f64::from(h),
    };
    let centre = |i: usize| f64::from(b[i][1] + b[i][3]) / 2.0;
    let mut by_centre: Vec<usize> = (0..b.len()).collect();
    by_centre.sort_by(|&x, &y| centre(x).total_cmp(&centre(y)));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in by_centre {
        match rows.last_mut() {
            Some(r) if (centre(i) - mean(r.iter().map(|&j| centre(j)))).abs() < 0.5 * h => {
                r.push(i)
            }
            _ => rows.push(vec![i]),
        }
    }
    let mut gaps = Vec::new();
    for row in &rows {
        let mut xs = row.clone();
        xs.sort_by(|&x, &y| b[x][0].total_cmp(&b[y][0]));
        gaps.extend(
            xs.windows(2)
                .map(|w| f64::from(b[w[1]][0] - b[w[0]][2]) / h),
        );
    }
    let edges = |side: usize| {
        let mut v: Vec<f64> = b.iter().map(|b| f64::from(b[side])).collect();
        v.sort_by(f64::total_cmp);
        (1 + v.windows(2).filter(|w| w[1] - w[0] > 0.5 * h).count()) as f64
    };
    let n = b.len() as f64;
    let widths: Vec<f64> = b.iter().map(|b| f64::from(b[2] - b[0])).collect();
    let low = b.iter().map(|b| b[0]).fold(f32::INFINITY, f32::min);
    let high = b.iter().map(|b| b[2]).fold(f32::NEG_INFINITY, f32::max);
    let gap_median = median(gaps.iter().map(|&g| g as f32).collect());
    let gap_cv = if gaps.len() > 1 {
        deviation(&gaps) / mean(gaps.iter().map(|g| g.abs())).max(1e-6)
    } else {
        0.0
    };
    let set = [
        ("g_rows", (rows.len() as f64).ln_1p()),
        ("g_lines_row", n / rows.len().max(1) as f64),
        ("g_multi_rows", share(&rows, |r| r.len() >= 2)),
        ("g_gap", f64::from(gap_median).max(0.0).ln_1p()),
        ("g_gap_cv", gap_cv),
        ("g_left_edges", edges(0) / n),
        ("g_right_edges", edges(2) / n),
        (
            "g_width_cv",
            deviation(&widths) / mean(widths.iter().copied()).max(1e-6),
        ),
        (
            "g_wide_lines",
            share(&widths, |&w| w > 0.6 * f64::from(high - low)),
        ),
    ];
    f.extend(set.map(|(k, v)| (k.to_owned(), v)));
}

fn features(block: &Block<'_>, gray: &Gray) -> HashMap<String, f64> {
    let b: Vec<Rect> = block.lines.iter().map(|&i| block.boxes[i]).collect();
    let low = |k: usize| b.iter().map(|b| b[k]).fold(f32::INFINITY, f32::min);
    let high = |k: usize| b.iter().map(|b| b[k]).fold(f32::NEG_INFINITY, f32::max);
    let around = [low(0), low(1), high(2), high(3)];
    let heights: Vec<f64> = b.iter().map(|b| f64::from(b[3] - b[1])).collect();
    let page_h = match median(block.boxes.iter().map(|b| b[3] - b[1]).collect()) {
        0.0 => 1.0,
        h => f64::from(h),
    };
    // Each row's cells, a spanning cell followed by empty ones.
    let rows: Vec<Vec<&str>> = block.grid.map_or_else(Vec::new, |g| {
        g.rows
            .iter()
            .map(|row| {
                row.iter()
                    .flat_map(|c| {
                        std::iter::once(c.text.trim())
                            .chain(std::iter::repeat_n("", c.cols.saturating_sub(1)))
                    })
                    .collect()
            })
            .collect()
    });
    let columns: Vec<f32> = rows.iter().map(|r| r.len() as f32).collect();
    let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
    let cells: usize = rows.iter().map(Vec::len).sum();
    let full: Vec<&str> = rows
        .iter()
        .flatten()
        .copied()
        .filter(|c| !c.is_empty())
        .collect();
    let texts: Vec<&str> = block.lines.iter().map(|&i| block.texts[i].trim()).collect();
    let all = texts.join(" ");
    let kv = if widest == 2 && !rows.is_empty() {
        share(&rows, |r| {
            r.len() == 2
                && !r[0].is_empty()
                && !r[1].is_empty()
                && (r[0].ends_with(':') || (r[0].chars().count() <= 40 && !is_number(r[0])))
        })
    } else {
        0.0
    };
    let (rule_h, rule_v) = ruling(gray, around);
    let width = f64::from(around[2] - around[0]);
    let area = width * f64::from(around[3] - around[1]);
    let set = [
        ("lines", (block.lines.len() as f64).ln_1p()),
        ("rows", (rows.len() as f64).ln_1p()),
        ("cols", f64::from(median(columns)).ln_1p()),
        ("maxcols", (widest as f64).ln_1p()),
        ("cells", (cells as f64).ln_1p()),
        ("rows_le3", f64::from(u8::from(rows.len() <= 3))),
        ("cols_2", f64::from(u8::from(widest == 2))),
        (
            "fill",
            full.len() as f64 / (rows.len() * widest).max(1) as f64,
        ),
        (
            "words_cell",
            mean(full.iter().map(|c| c.split_whitespace().count() as f64)).ln_1p(),
        ),
        ("num_cells", share(&full, |c| is_number(c))),
        ("kv2", kv),
        (
            "math_tok",
            math_tokens(&all) as f64 / all.split_whitespace().count().max(1) as f64,
        ),
        (
            "whole_math",
            share(&texts, |t| {
                t.len() > 2 && t.starts_with('$') && t.ends_with('$') && t.matches('$').count() == 2
            }),
        ),
        (
            "sent_end",
            share(&texts, |t| t.ends_with(['.', '!', '?', '。', '！', '？'])),
        ),
        (
            "chars_line",
            mean(texts.iter().map(|t| t.chars().count() as f64)).ln_1p(),
        ),
        (
            "lh_cv",
            deviation(&heights) / mean(heights.iter().copied()).max(1e-6),
        ),
        (
            "lh_rel",
            f64::from(median(heights.iter().map(|&h| h as f32).collect())) / page_h,
        ),
        ("area", area / (gray.w * gray.h).max(1) as f64),
        ("width", width / gray.w.max(1) as f64),
        ("tables_page", (block.tables_on_page as f64).ln_1p()),
        ("rule_h", rule_h),
        ("rule_v", rule_v),
        ("heads_ok", 0.0),
        ("tsr", f64::from(u8::from(block.from_table_model))),
    ];
    let mut f: HashMap<String, f64> = set.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    // Softmax of the block's summed class logits.
    let sums: Vec<f64> = (0..CLASSES)
        .map(|c| {
            block
                .lines
                .iter()
                .map(|&i| f64::from(block.cls[i * CLASSES + c]))
                .sum()
        })
        .collect();
    let top = sums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let total: f64 = sums.iter().map(|s| (s - top).exp()).sum();
    for (c, s) in sums.iter().enumerate() {
        f.insert(format!("cls_{c}"), (s - top).exp() / total);
    }
    alignment(&b, &mut f);
    f
}

impl Verifier {
    /// The weight set for OCR-read pages; `None` when the JSON is not one.
    pub fn parse(json: &[u8]) -> Option<Self> {
        let v: Value = serde_json::from_slice(json).ok()?;
        let numbers = |key: &str| -> Option<Vec<f64>> {
            v[key].as_array()?.iter().map(Value::as_f64).collect()
        };
        let features: Vec<String> = v["features"]
            .as_array()?
            .iter()
            .map(|f| f.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        let out = Self {
            mean: numbers("mean")?,
            scale: numbers("scale")?,
            weights: numbers("weights")?,
            bias: v["bias"].as_f64()?,
            threshold: v["threshold"].as_f64()?,
            features,
        };
        let n = out.features.len();
        (out.mean.len() == n && out.scale.len() == n && out.weights.len() == n).then_some(out)
    }

    /// Whether this Table block is not a table.
    pub fn is_false(&self, block: &Block<'_>, gray: &Gray) -> bool {
        debug_assert_eq!(class_of(block.cls, block.lines), super::order::TABLE);
        let f = features(block, gray);
        let z: f64 = self
            .features
            .iter()
            .enumerate()
            .map(|(k, name)| {
                let x = f.get(name).copied().unwrap_or(0.0);
                let x = if x.is_finite() { x } else { 0.0 };
                (x - self.mean[k]) / self.scale[k] * self.weights[k]
            })
            .sum::<f64>()
            + self.bias;
        1.0 / (1.0 + (-z.clamp(-50.0, 50.0)).exp()) >= self.threshold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_long_unbroken_runs() {
        let mut ink = vec![false; 20 * 4];
        ink[20..40].fill(true);
        ink[45..50].fill(true);
        assert_eq!(run_share(&ink, 20, 8), 0.25);
        assert_eq!(math_tokens(r"a = \frac{1}{2}"), 6);
        assert!(is_number("($1,200.50)") && !is_number("12a"));
    }

    #[test]
    fn a_weight_set_needs_matching_lengths() {
        assert!(Verifier::parse(br#"{"features":["lines"],"mean":[0],"scale":[1],"weights":[1],"bias":0,"threshold":0.5}"#).is_some());
        assert!(Verifier::parse(br#"{"features":["lines"],"mean":[],"scale":[1],"weights":[1],"bias":0,"threshold":0.5}"#).is_none());
    }
}
