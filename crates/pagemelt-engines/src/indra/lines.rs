//! Recognized lines and the clean-up before reading order: cutting a line at wide
//! gaps and joining lone list markers (`indra_ocr/pipeline.py`, Apache-2.0).

use unicode_normalization::UnicodeNormalization;

use super::detect::Rect;
use super::text::{Vocab, flip, is_rtl};

/// Cut a detected line at a wider gap (in line heights).
pub(super) const SPLIT_GAP: f32 = 3.0;
/// Cut a table line into cells at a wider gap.
pub(super) const CELL_GAP: f32 = 1.8;
/// A smaller gap cuts when other lines' edges line up with it (a column gutter).
const GUTTER_GAP: f32 = 1.6;
const GUTTER_EDGES: usize = 3;
/// A list marker and its item are at most this many line heights apart.
const MARKER_GAP: f32 = 2.5;

const LEADERS: &str = ".·…‥_-–—=";
const DASHES: &str = "-–—";
const BULLETS: &str = "•◦▪▫●○■□‣⁃∙*";

/// One recognized token and where on the page it was seen.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tok {
    pub s: String,
    pub x: f32,
}

#[derive(Debug, Clone)]
pub(super) struct Line {
    pub bbox: Rect,
    pub text: String,
    pub conf: f32,
    pub toks: Vec<Tok>,
    /// Read by a script recognizer: its tokens are characters in visual order.
    pub chars: bool,
}

/// How tokens become text: the main recognizer's vocabulary and the page direction.
pub(super) struct Decoder<'a> {
    pub vocab: &'a Vocab,
    pub page_rtl: bool,
}

impl Decoder<'_> {
    pub fn decode(&self, toks: &[Tok], chars: bool) -> String {
        if !chars || toks.is_empty() {
            return self.vocab.decode(toks.iter().map(|t| t.s.as_str()));
        }
        let joined: String = toks.iter().map(|t| t.s.as_str()).collect();
        let words = joined.split_whitespace().collect::<Vec<_>>().join(" ");
        // Hangul jamo compose into syllables.
        let text: String = words.nfc().collect();
        if text.chars().any(is_rtl) {
            flip(&text, self.page_rtl.then_some(true))
        } else {
            text
        }
    }

    /// Cuts a line where neighbouring characters are more than `gap` line heights
    /// apart, or around a position in `at`.
    pub fn split(&self, line: &Line, gap: f32, at: &[f32]) -> Vec<Line> {
        let h = (line.bbox[3] - line.bbox[1]).max(1.0);
        let mut segments: Vec<Vec<Tok>> = vec![Vec::new()];
        let mut previous: Option<f32> = None;
        for tok in &line.toks {
            if tok.s != " " {
                if let Some(p) = previous
                    && (tok.x - p > gap * h || at.iter().any(|&c| p < c && c < tok.x))
                {
                    segments.push(Vec::new());
                }
                previous = Some(tok.x);
            }
            if let Some(segment) = segments.last_mut() {
                segment.push(tok.clone());
            }
        }
        if segments.len() == 1 {
            return vec![Line {
                text: self.decode(&line.toks, line.chars),
                ..line.clone()
            }];
        }
        segments
            .into_iter()
            .filter_map(|toks| {
                let text = self.decode(&toks, line.chars).trim().to_owned();
                let xs = toks.iter().filter(|t| t.s != " ").map(|t| t.x);
                let low = xs.clone().reduce(f32::min)?;
                let high = xs.reduce(f32::max)?;
                let b = line.bbox;
                (!text.is_empty()).then(|| Line {
                    bbox: [
                        b[0].max(low - 0.35 * h),
                        b[1],
                        b[2].min(high + 0.35 * h),
                        b[3],
                    ],
                    text,
                    conf: line.conf,
                    toks,
                    chars: line.chars,
                })
            })
            .collect()
    }
}

/// Per line, the gaps that sit on a column gutter: other lines end at their left
/// side or start at their right side.
pub(super) fn gutter_cuts(lines: &[Line]) -> Vec<Vec<f32>> {
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let h = (line.bbox[3] - line.bbox[1]).max(1.0);
            let xs: Vec<f32> = line
                .toks
                .iter()
                .filter(|t| t.s != " ")
                .map(|t| t.x)
                .collect();
            xs.windows(2)
                .filter(|w| w[1] - w[0] > GUTTER_GAP * h)
                .filter(|w| {
                    let (left, right) = (w[0] + 0.35 * h, w[1] - 0.35 * h);
                    let aligned = lines.iter().enumerate().filter(|(j, other)| {
                        *j != i
                            && ((other.bbox[2] - left).abs() < 0.5 * h
                                || (other.bbox[0] - right).abs() < 0.5 * h)
                    });
                    aligned.count() >= GUTTER_EDGES
                })
                .map(|w| (w[0] + w[1]) / 2.0)
                .collect()
        })
        .collect()
}

/// A numbered list marker: "1.", "12)", "a.", "(3)", "(iv)".
fn is_enumerator(t: &str) -> bool {
    let digits = |s: &str| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let letter = |s: &str| s.len() == 1 && s.bytes().all(|b| b.is_ascii_alphabetic());
    let simple = |s: &str| digits(s) || letter(s);
    if let Some(inner) = t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let roman =
            (1..=5).contains(&inner.len()) && inner.chars().all(|c| "ivxlcIVXLC".contains(c));
        return simple(inner) || roman;
    }
    t.strip_suffix(['.', ')']).is_some_and(simple)
}

/// Drops lines of leader characters only, and joins a lone list marker to the
/// item that starts right after it.
pub(super) fn tidy(mut lines: Vec<Line>, rtl: bool) -> Vec<Line> {
    let mut keep: Vec<bool> = lines
        .iter()
        .map(|l| {
            let core: Vec<char> = l.text.chars().filter(|&c| c != ' ').collect();
            if core.is_empty() || !core.iter().all(|&c| LEADERS.contains(c)) {
                return true;
            }
            let wide = l.bbox[2] - l.bbox[0] >= 3.0 * (l.bbox[3] - l.bbox[1]);
            !(core.len() >= 3 || wide || !core.iter().any(|&c| DASHES.contains(c)))
        })
        .collect();
    let heights: Vec<f32> = lines.iter().map(|l| l.bbox[3] - l.bbox[1]).collect();
    for i in 0..lines.len() {
        let t = lines[i].text.trim().to_owned();
        let bullet = t.chars().count() == 1 && t.chars().all(|c| BULLETS.contains(c));
        if !keep[i] || !(bullet || is_enumerator(&t)) {
            continue;
        }
        let mine = lines[i].bbox;
        let mut best: Option<(f32, usize)> = None;
        for (j, other) in lines.iter().enumerate() {
            if j == i || !keep[j] || other.text.trim().is_empty() {
                continue;
            }
            let b = other.bbox;
            let overlap = mine[3].min(b[3]) - mine[1].max(b[1]);
            if overlap < 0.5 * heights[i].min(heights[j]) {
                continue;
            }
            let gap = if rtl { mine[0] - b[2] } else { b[0] - mine[2] };
            if gap >= -0.3 * heights[i]
                && gap <= MARKER_GAP * heights[i].max(heights[j])
                && best.is_none_or(|(g, _)| gap < g)
            {
                best = Some((gap, j));
            }
        }
        let Some((_, j)) = best else {
            continue;
        };
        let marker = lines[i].clone();
        let item = &mut lines[j];
        if !rtl && !marker.toks.is_empty() && !item.toks.is_empty() && marker.chars == item.chars {
            let space = Tok {
                s: " ".into(),
                x: (marker.bbox[2] + item.bbox[0]) / 2.0,
            };
            let mut toks = marker.toks;
            toks.push(space);
            toks.append(&mut item.toks);
            item.toks = toks;
        }
        item.text = format!("{t} {}", item.text.trim());
        item.bbox = union(marker.bbox, item.bbox);
        keep[i] = false;
    }
    let mut keep = keep.into_iter();
    lines.retain(|_| keep.next().unwrap_or(true));
    lines
}

pub(super) fn union(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(bbox: Rect, text: &str) -> Line {
        let step = (bbox[2] - bbox[0]) / text.chars().count() as f32;
        let toks = text
            .chars()
            .enumerate()
            .map(|(i, c)| Tok {
                s: c.into(),
                x: bbox[0] + (i as f32 + 0.5) * step,
            })
            .collect();
        Line {
            bbox,
            text: text.into(),
            conf: 1.0,
            toks,
            chars: true,
        }
    }

    #[test]
    fn a_lone_marker_joins_its_item_and_leaders_go() {
        let lines = vec![
            line([0.0, 0.0, 10.0, 10.0], "•"),
            line([15.0, 0.0, 60.0, 10.0], "item"),
            line([0.0, 20.0, 90.0, 30.0], "......."),
        ];
        let out = tidy(lines, false);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].text.as_str(), out[0].bbox[0]), ("• item", 0.0));
        assert!(is_enumerator("(iv)") && is_enumerator("12)") && !is_enumerator("1.5"));
    }

    #[test]
    fn a_wide_gap_cuts_a_line() {
        let vocab = Vocab::new(vec![]);
        let decoder = Decoder {
            vocab: &vocab,
            page_rtl: false,
        };
        let mut l = line([0.0, 0.0, 30.0, 10.0], "abc");
        l.toks[2].x = 80.0;
        l.bbox[2] = 90.0;
        let parts = decoder.split(&l, SPLIT_GAP, &[]);
        let texts: Vec<&str> = parts.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["ab", "c"]);
    }
}
