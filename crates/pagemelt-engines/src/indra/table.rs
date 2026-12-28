//! Table structure from word relations (`tsr_split.onnx`, `tsr_rel.onnx` and
//! `tsr_refine.onnx`; `indra_ocr/table_rel.py`, Apache-2.0).

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};
use unicode_script::{Script, UnicodeScript};

use super::detect::{Rect, size};
use super::img::{FImg, Gray, Interp, median};
use super::layout::{Cell, Grid};
use super::lines::{Decoder, Line};
use super::order::{Square, cluster};
use super::session::{Model, Result, err, floats, input};

const BASE_FEATURES: usize = 33;
const SPLIT_FEATURES: usize = 8;
const REFINE_FEATURES: usize = 13;
const SPLIT_TEXT_PX: f32 = 12.0;
const SPLIT_MAX_SIDE: f32 = 1024.0;
/// Words the relation model is asked to read: its outputs grow with their square.
const MAX_WORDS: usize = 1_500;

struct Word {
    bbox: Rect,
    text: String,
    line: usize,
    pos: usize,
    n: usize,
}

/// Lines cut into words at the recognizer's spaces.
fn words_of(lines: &[&Line], decoder: &Decoder<'_>) -> Vec<Word> {
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let b = line.bbox;
        let h = (b[3] - b[1]).max(1.0);
        let mut words: Vec<Word> = line
            .toks
            .split(|t| t.s == " ")
            .filter_map(|toks| {
                let low = toks.iter().map(|t| t.x).reduce(f32::min)?;
                let high = toks.iter().map(|t| t.x).reduce(f32::max)?;
                let text = decoder.decode(toks, line.chars).trim().to_owned();
                if text.is_empty() {
                    return None;
                }
                let (mut x0, mut x1) = (b[0].max(low - 0.35 * h), b[2].min(high + 0.35 * h));
                if x1 <= x0 {
                    (x0, x1) = (low - 0.3 * h, high + 0.3 * h);
                }
                Some(Word {
                    bbox: [x0, b[1], x1, b[3]],
                    text,
                    line: index,
                    pos: 0,
                    n: 0,
                })
            })
            .collect();
        let n = words.len();
        for (pos, w) in words.iter_mut().enumerate() {
            (w.pos, w.n) = (pos, n);
        }
        out.append(&mut words);
    }
    out
}

/// Counts of dark pixels in any rectangle of a page region.
struct Integral {
    sums: Vec<u32>,
    ink: Vec<bool>,
    w: usize,
    h: usize,
    origin: (usize, usize),
}

impl Integral {
    fn new(gray: &Gray, x0: usize, y0: usize, x1: usize, y1: usize) -> Self {
        let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let mut sums = vec![0; (w + 1) * (h + 1)];
        let mut ink = Vec::with_capacity(w * h);
        for y in 0..h {
            let mut run = 0;
            for x in 0..w {
                let dark = gray.d[(y + y0) * gray.w + x + x0] < 128;
                ink.push(dark);
                run += u32::from(dark);
                sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + run;
            }
        }
        Self {
            sums,
            ink,
            w,
            h,
            origin: (x0, y0),
        }
    }

    /// Share of ink in the page rectangle, clipped to the region.
    fn strip(&self, a0: f32, b0: f32, a1: f32, b1: f32) -> f32 {
        let clamp = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
        let c0 = clamp((a0 - self.origin.0 as f32).floor(), self.w);
        let c1 = clamp((a1 - self.origin.0 as f32).ceil(), self.w);
        let r0 = clamp((b0 - self.origin.1 as f32).floor(), self.h);
        let r1 = clamp((b1 - self.origin.1 as f32).ceil(), self.h);
        if c1 <= c0 || r1 <= r0 {
            return 0.0;
        }
        let at = |r: usize, c: usize| i64::from(self.sums[r * (self.w + 1) + c]);
        let total = at(r1, c1) - at(r0, c1) - at(r1, c0) + at(r0, c0);
        total as f32 / ((c1 - c0) * (r1 - r0)) as f32
    }

    /// The horizontal rule in page rows `[y0, y1)` that covers 70% of `[x0, x1)`.
    fn rule(&self, x0: f32, x1: f32, y0: f32, y1: f32) -> Option<(f32, f32)> {
        let (ox, oy) = (self.origin.0 as isize, self.origin.1 as isize);
        let r0 = (y0 as isize - oy).max(0) as usize;
        let r1 = (y1.ceil() as isize - oy).clamp(0, self.h as isize) as usize;
        let c0 = (x0 as isize - ox).max(0) as usize;
        let c1 = (x1.ceil() as isize - ox).clamp(0, self.w as isize) as usize;
        if r1 <= r0 || c1 < c0 + 2 {
            return None;
        }
        let row = |r: usize| &self.ink[r * self.w..(r + 1) * self.w];
        let mut best = (0, 0);
        for r in r0..r1 {
            let count = row(r)[c0..c1].iter().filter(|&&v| v).count();
            if r == r0 || count > best.0 {
                best = (count, r);
            }
        }
        if (best.0 as f32) / ((c1 - c0) as f32) < 0.7 {
            return None;
        }
        // A 3-row band: rules can be thick or slanted.
        let from = best.1.saturating_sub(1);
        let to = (best.1 + 2).min(self.h);
        let inked = |c: usize| (from..to).any(|r| row(r)[c]);
        let mid = (c0 + c1) / 2;
        if !inked(mid) {
            return None;
        }
        let left = (0..mid).rev().find(|&c| !inked(c)).map_or(0, |c| c + 1);
        let right = (mid + 1..self.w).find(|&c| !inked(c)).unwrap_or(self.w);
        Some((left as f32 + ox as f32, right as f32 + ox as f32))
    }
}

/// `[N, BASE_FEATURES]` features of one table's words.
fn word_features(words: &[Word], gray: &Gray, table: Rect) -> Vec<f32> {
    let n = words.len();
    let mut f = vec![0.0f32; n * BASE_FEATURES];
    let typical = median(words.iter().map(|w| w.bbox[3] - w.bbox[1]).collect());
    let [tx0, ty0, tx1, ty1] = table;
    let (tw, th) = ((tx1 - tx0).max(1.0), (ty1 - ty0).max(1.0));
    let height = |w: &Word| (w.bbox[3] - w.bbox[1]).max(1.0);
    // Ink around the table's region: ruling lines and cell borders.
    let reach = words.iter().map(height).fold(0.0, f32::max);
    let ox = (tx0 - reach).max(0.0) as usize;
    let oy = (ty0 - reach).max(0.0) as usize;
    let ex = ((tx1 + reach).ceil() as usize).min(gray.w);
    let ey = ((ty1 + reach).ceil() as usize).min(gray.h);
    let ink = (ex > ox && ey > oy).then(|| Integral::new(gray, ox, oy, ex, ey));
    for (i, word) in words.iter().enumerate() {
        let row = &mut f[i * BASE_FEATURES..(i + 1) * BASE_FEATURES];
        let [x0, y0, x1, y1] = word.bbox;
        let hs = height(word);
        row[..8].copy_from_slice(&[
            (x0 - tx0) / tw,
            (y0 - ty0) / th,
            (x1 - tx0) / tw,
            (y1 - ty0) / th,
            (x0 - tx0) / typical / 50.0,
            (y0 - ty0) / typical / 50.0,
            (x1 - x0) / typical / 20.0,
            hs / typical,
        ]);
        let chars = word.text.chars();
        let length = chars.clone().count().max(1) as f32;
        let share =
            |test: fn(char) -> bool| chars.clone().filter(|&c| test(c)).count() as f32 / length;
        row[8] = (word.text.chars().count() as f32).ln_1p() / 4.0;
        row[9] = share(char::is_numeric);
        row[10] = share(char::is_alphabetic);
        row[11] = share(char::is_uppercase);
        row[12] = share(|c| c.general_category_group() == GeneralCategoryGroup::Punctuation);
        row[13] = share(|c| c.general_category_group() == GeneralCategoryGroup::Symbol);
        row[14] = f32::from(word.text.starts_with(char::is_numeric));
        row[15] = f32::from(word.text.ends_with(':'));
        row[16] = word.pos as f32 / (word.n.max(2) - 1) as f32;
        row[17] = f32::from(word.pos == 0);
        row[18] = f32::from(word.pos + 1 == word.n);
        row[25] = f32::from(word.text.chars().any(|c| u32::from(c) > 0x2E7F));
        // Gaps to the neighbours on the same line.
        row[19] = match i.checked_sub(1).filter(|_| word.pos > 0) {
            Some(p) => ((x0 - words[p].bbox[2]) / hs).min(10.0) / 10.0,
            None => 1.0,
        };
        row[20] = match words.get(i + 1).filter(|w| w.line == word.line) {
            Some(next) => ((next.bbox[0] - x1) / hs).min(10.0) / 10.0,
            None => 1.0,
        };
        let Some(ink) = &ink else {
            continue;
        };
        row[21] = ink.strip(x0, y0 - 0.45 * hs, x1, y0 - 0.1 * hs);
        row[22] = ink.strip(x0, y1 + 0.1 * hs, x1, y1 + 0.45 * hs);
        row[23] = ink.strip(x0 - 0.5 * hs, y0, x0 - 0.1 * hs, y1);
        row[24] = ink.strip(x1 + 0.1 * hs, y0, x1 + 0.5 * hs, y1);
        // A rule right under (26) or over (29) the word, and how far it reaches past it.
        row[32] = 1.0;
        for (k, (low, high)) in [
            (y1 + 0.05 * hs, y1 + 0.8 * hs),
            (y0 - 0.8 * hs, y0 - 0.05 * hs),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some((left, right)) = ink.rule(x0, x1, low, high) {
                row[26 + 3 * k] = 1.0;
                row[27 + 3 * k] = ((x0 - left) / tw).min(1.0);
                row[28 + 3 * k] = ((right - x1) / tw).min(1.0);
            }
        }
    }
    f
}

/// The separator model's maps over one table crop.
struct Maps {
    prob: [FImg; 3],
    scale: f32,
    origin: (f32, f32),
}

fn split_maps(model: &Model, gray: &Gray, table: Rect, line_h: f32) -> Result<Option<Maps>> {
    let margin = 1.5 * line_h;
    let x0 = (table[0] - margin).max(0.0) as usize;
    let y0 = (table[1] - margin).max(0.0) as usize;
    let x1 = ((table[2] + margin).ceil() as usize).min(gray.w);
    let y1 = ((table[3] + margin).ceil() as usize).min(gray.h);
    if x1 <= x0 || y1 <= y0 {
        return Ok(None);
    }
    let crop = gray.crop(x0, y0, x1, y1);
    let mut s = f64::from(SPLIT_TEXT_PX) / f64::from(line_h.max(1.0));
    let longest = crop.w.max(crop.h) as f64;
    if longest * s > f64::from(SPLIT_MAX_SIDE) {
        s = f64::from(SPLIT_MAX_SIDE) / longest;
    }
    let (nh, nw) = (size(crop.h as f64 * s), size(crop.w as f64 * s));
    if nh.min(nw) < 16 {
        return Ok(None);
    }
    let small = crop.resize(
        nw,
        nh,
        if s < 1.0 {
            Interp::Area
        } else {
            Interp::Linear
        },
    );
    let (ph, pw) = (nh.next_multiple_of(32), nw.next_multiple_of(32));
    let mut x = vec![0.0f32; ph * pw];
    for y in 0..nh {
        for (c, &v) in small.row(y).iter().enumerate() {
            x[y * pw + c] = 1.0 - f32::from(v) / 255.0;
        }
    }
    model.run(vec![input("x", vec![1, 1, ph, pw], x)?], |out| {
        let (shape, logits) = floats(out, 0)?;
        let &[_, 3, h, w] = shape.as_slice() else {
            return Err(err("unexpected separator output"));
        };
        let (vh, vw) = (nh.div_ceil(2).min(h), nw.div_ceil(2).min(w));
        let prob = [0, 1, 2].map(|c| {
            let mut map = FImg::new(vw, vh);
            for y in 0..vh {
                for x in 0..vw {
                    let v = logits[(c * h + y) * w + x];
                    map.d[y * vw + x] = 1.0 / (1.0 + (-v).exp());
                }
            }
            map
        });
        Ok(Some(Maps {
            prob,
            scale: (s / 2.0) as f32,
            origin: (x0 as f32, y0 as f32),
        }))
    })
}

impl FImg {
    fn transposed(&self) -> FImg {
        let mut out = FImg::new(self.h, self.w);
        for y in 0..self.h {
            for x in 0..self.w {
                out.d[x * self.h + y] = self.d[y * self.w + x];
            }
        }
        out
    }

    /// The highest mean over columns `[low, high)` on any of 8 rows spread over `[a, b]`.
    fn band(&self, a: f32, b: f32, low: f32, high: f32) -> f32 {
        let c0 = (low.floor().max(0.0) as usize).min(self.w);
        let mut c1 = (high.ceil().max(0.0) as usize).min(self.w);
        c1 = c1.max((c0 + 1).min(self.w));
        let mut best = 0.0f32;
        for k in 0..8 {
            let r = (a + (b - a) * ((k as f32 + 0.5) / 8.0)).floor();
            if r >= 0.0 && r < self.h as f32 && c1 > c0 {
                let row = &self.d[r as usize * self.w..];
                best = best.max(row[c0..c1].iter().sum::<f32>() / (c1 - c0) as f32);
            }
        }
        best
    }
}

/// Appends the separator features of each word; zeros when there are no maps.
fn split_features(words: &[Word], maps: Option<&Maps>) -> Vec<[f32; SPLIT_FEATURES]> {
    let Some(maps) = maps else {
        return vec![[0.0; SPLIT_FEATURES]; words.len()];
    };
    let [rows, cols, head] = &maps.prob;
    let cols = cols.transposed();
    words
        .iter()
        .map(|word| {
            let x0 = (word.bbox[0] - maps.origin.0) * maps.scale;
            let y0 = (word.bbox[1] - maps.origin.1) * maps.scale;
            let x1 = (word.bbox[2] - maps.origin.0) * maps.scale;
            let y1 = (word.bbox[3] - maps.origin.1) * maps.scale;
            let h = (y1 - y0).max(1.0);
            [
                rows.band(y1 - 0.1 * h, y1 + 0.8 * h, x0, x1),
                rows.band(y0 - 0.8 * h, y0 + 0.1 * h, x0, x1),
                cols.band(x0 - 2.0 * h, x0 + 0.1 * h, y0, y1),
                cols.band(x1 - 0.1 * h, x1 + 2.0 * h, y0, y1),
                rows.band(y0 + 0.3 * h, y1 - 0.3 * h, x0, x1),
                cols.band(x0 + 0.2 * h, x1 - 0.2 * h, y0, y1),
                head.band(y0, y1, x0, x1),
                1.0,
            ]
        })
        .collect()
}

/// Hashed word ids the model expects; 0 (no embedding) for non-Latin words.
fn word_id(text: &str, vocab: u32) -> i64 {
    let s: String = text
        .nfkc()
        .collect::<String>()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_numeric() { '0' } else { c })
        .collect();
    if s.chars()
        .any(|c| c.is_alphabetic() && c.script() != Script::Latin)
    {
        return 0;
    }
    i64::from(crc32fast::hash(s.as_bytes()) % (vocab - 1) + 1)
}

/// `^[(\[]?[-+−–]?[$€£¥]?[(\[]?\d[\d,.\s]*[%)\]]*\*{0,3}$`
fn is_number_form(s: &str) -> bool {
    let strip = |s: &'_ str, set: &str| -> String {
        let mut chars = s.chars();
        match chars.next() {
            Some(c) if set.contains(c) => chars.as_str().to_owned(),
            _ => s.to_owned(),
        }
    };
    let s = strip(&strip(&strip(&strip(s, "(["), "-+−–"), "$€£¥"), "([");
    let stars = s.len() - s.trim_end_matches('*').len();
    let body = s.trim_end_matches('*').trim_end_matches(['%', ')', ']']);
    stars <= 3
        && body.starts_with(char::is_numeric)
        && body
            .chars()
            .all(|c| c.is_numeric() || c.is_whitespace() || c == ',' || c == '.')
}

/// `[N, REFINE_FEATURES]` content features for the tag refiner.
fn refine_features(words: &[Word]) -> Vec<f32> {
    let mut out = vec![0.0f32; words.len() * REFINE_FEATURES];
    for (word, row) in words.iter().zip(out.chunks_mut(REFINE_FEATURES)) {
        let s: String = word.text.nfkc().collect::<String>().trim().to_owned();
        let n = s.chars().count();
        if n == 0 {
            continue;
        }
        let digits = s.chars().filter(|c| c.is_numeric()).count();
        let letters: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
        let dash = [
            "-", "–", "—", "−", "n/a", "na", "nd", "n.a.", "nr", "…", "...", "·",
        ];
        let mark = ["*", "**", "***", "†", "‡", "§", "¶", "#"];
        row.copy_from_slice(&[
            f32::from(digits > 0),
            digits as f32 / n as f32,
            letters.len() as f32 / n as f32,
            f32::from(is_number_form(&s)),
            f32::from(letters.first().is_some_and(|c| c.is_uppercase())),
            f32::from(letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase())),
            (n as f32).ln_1p() / 3.0,
            f32::from(s.ends_with(':')),
            f32::from(s.contains('%')),
            f32::from(s.chars().any(|c| "$€£¥".contains(c))),
            f32::from(s.chars().any(|c| "()[]".contains(c))),
            f32::from(dash.contains(&s.to_lowercase().as_str())),
            f32::from(
                mark.contains(&s.as_str())
                    || (n == 1 && s.chars().all(|c| c.is_alphabetic() && c.is_lowercase())),
            ),
        ]);
    }
    out
}

/// `cluster` run on each connected component of the positive pairs: the same
/// groups, far cheaper when positives are sparse.
fn cluster_sparse(l: &Square) -> Vec<Vec<usize>> {
    let n = l.n;
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for start in 0..n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut members = vec![start];
        let mut next = 0;
        while let Some(&i) = members.get(next) {
            next += 1;
            for (j, seen) in seen.iter_mut().enumerate().take(n) {
                if !*seen && (l.at(i.min(j), i.max(j)) > 0.0) {
                    *seen = true;
                    members.push(j);
                }
            }
        }
        members.sort_unstable();
        if members.len() <= 2 {
            out.push(members);
        } else {
            out.extend(
                cluster(&l.sub(&members))
                    .into_iter()
                    .map(|g| g.into_iter().map(|k| members[k]).collect()),
            );
        }
    }
    out
}

/// Mean logit between every two groups of items.
fn mean_between(l: &Square, groups: &[Vec<usize>]) -> Square {
    let m = groups.len();
    let mut out = Square::filled(m, 0.0);
    for p in 0..m {
        for q in 0..m {
            if p == q {
                continue;
            }
            let sum: f64 = groups[p]
                .iter()
                .flat_map(|&i| groups[q].iter().map(move |&j| f64::from(l.at(i, j))))
                .sum();
            out.d[p * m + q] = (sum / (groups[p].len() * groups[q].len()) as f64) as f32;
        }
    }
    out
}

/// A cell's rows or columns and the words in it.
struct Placed {
    r: (usize, usize),
    c: (usize, usize),
    words: Vec<usize>,
}

struct Structure {
    cells: Vec<Placed>,
    head_rows: usize,
    outside: Vec<usize>,
    rows: usize,
    cols: usize,
}

/// The run of groups around `own` with a positive mean logit with cell `c`.
fn run_of(logits: &Square, groups: &[Vec<usize>], c: usize, own: usize) -> (usize, usize) {
    let positive = |g: usize| {
        g == own
            || groups[g]
                .iter()
                .map(|&k| f64::from(logits.at(c, k)))
                .sum::<f64>()
                > 0.0
    };
    let (mut low, mut high) = (own, own);
    while low > 0 && positive(low - 1) {
        low -= 1;
    }
    while high + 1 < groups.len() && positive(high + 1) {
        high += 1;
    }
    (low, high)
}

/// The bands `[low, high]` covers by over half, always including `own`.
fn covered(low: f32, high: f32, bands: &[(f32, f32)], own: usize) -> (usize, usize) {
    let hits = bands
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| high.min(*b) - low.max(*a) > 0.5 * (b - a))
        .map(|(k, _)| k);
    hits.fold((own, own), |(lo, hi), k| (lo.min(k), hi.max(k)))
}

/// Cells, rows and columns from the pair logits (same cell, row, column) and the
/// word tags (header, outside the table). `spans` is meta.json `tsr_rel_span`.
fn structure(pair: [&Square; 3], tags: &[f32], words: &[Word], spans: &str) -> Option<Structure> {
    let n = words.len();
    let outside: Vec<usize> = (0..n).filter(|&i| tags[i * 2 + 1] > 0.0).collect();
    let keep: Vec<usize> = (0..n).filter(|&i| tags[i * 2 + 1] <= 0.0).collect();
    if keep.len() < 2 {
        return None;
    }
    let cells: Vec<Vec<usize>> = cluster_sparse(&pair[0].sub(&keep))
        .into_iter()
        .map(|c| c.into_iter().map(|k| keep[k]).collect())
        .collect();
    let boxes: Vec<Rect> = cells
        .iter()
        .filter_map(|c| c.iter().map(|&i| words[i].bbox).reduce(super::lines::union))
        .collect();
    // Rows (axis 1) or columns (axis 0), ordered by position.
    let group = |logits: &Square, axis: usize| {
        let between = mean_between(logits, &cells);
        let mut groups = cluster_sparse(&between);
        let centre = |g: &Vec<usize>| {
            median(
                g.iter()
                    .map(|&k| (boxes[k][axis] + boxes[k][axis + 2]) / 2.0)
                    .collect(),
            )
        };
        groups.sort_by(|a, b| centre(a).total_cmp(&centre(b)));
        let bands: Vec<(f32, f32)> = groups
            .iter()
            .map(|g| {
                (
                    median(g.iter().map(|&k| boxes[k][axis]).collect()),
                    median(g.iter().map(|&k| boxes[k][axis + 2]).collect()),
                )
            })
            .collect();
        let mut of = vec![0; cells.len()];
        for (index, g) in groups.iter().enumerate() {
            for &k in g {
                of[k] = index;
            }
        }
        (between, groups, bands, of)
    };
    let (row_logits, rows, row_bands, row_of) = group(pair[1], 1);
    let (col_logits, cols, col_bands, col_of) = group(pair[2], 0);
    let mut placed: Vec<Placed> = cells
        .iter()
        .enumerate()
        .map(|(c, words)| {
            let r = if spans == "rel2" {
                run_of(&row_logits, &rows, c, row_of[c])
            } else {
                covered(boxes[c][1], boxes[c][3], &row_bands, row_of[c])
            };
            let col = if spans == "rel" || spans == "rel2" {
                run_of(&col_logits, &cols, c, col_of[c])
            } else {
                covered(boxes[c][0], boxes[c][2], &col_bands, col_of[c])
            };
            Placed {
                r,
                c: col,
                words: words.clone(),
            }
        })
        .collect();
    let mut head = vec![0.0f32; rows.len()];
    for p in &placed {
        let mean = p.words.iter().map(|&i| tags[i * 2]).sum::<f32>() / p.words.len() as f32;
        head[p.r.0] = head[p.r.0].max(mean);
    }
    let mut head_rows = 0;
    while head_rows + 1 < rows.len() && head[head_rows] > 0.0 {
        head_rows += 1;
    }
    // A body row holding one cell with words, away from the first column (a unit
    // row or centred section title), spans the table.
    let mut in_row: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut row_order = Vec::new();
    for (k, p) in placed.iter().enumerate() {
        for r in p.r.0..=p.r.1 {
            let list = in_row.entry(r).or_default();
            if list.is_empty() {
                row_order.push(r);
            }
            list.push(k);
        }
    }
    let n_cols = cols.len();
    for r in row_order {
        let [k] = in_row[&r].as_slice() else {
            continue;
        };
        let p = &mut placed[*k];
        if r >= head_rows
            && n_cols >= 3
            && p.r.0 == p.r.1
            && p.c.0 > 0
            && p.words
                .iter()
                .any(|&i| words[i].text.chars().any(char::is_alphabetic))
        {
            p.c = (0, n_cols - 1);
        }
    }
    Some(Structure {
        cells: placed,
        head_rows,
        outside,
        rows: rows.len(),
        cols: n_cols,
    })
}

/// The words of a cell, without leader dots before the end.
fn cell_text(ids: &[usize], words: &[Word]) -> String {
    let mut ids = ids.to_vec();
    ids.sort_by(|&a, &b| {
        (words[a].line, words[a].bbox[0])
            .partial_cmp(&(words[b].line, words[b].bbox[0]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let joined = ids
        .iter()
        .map(|&i| words[i].text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut parts: Vec<&str> = joined.split(' ').collect();
    while parts.len() > 1
        && parts
            .last()
            .is_some_and(|p| p.chars().all(|c| ".·…".contains(c)))
    {
        parts.pop();
    }
    parts.join(" ")
}

fn to_grid(s: Structure, words: &[Word]) -> Option<Grid> {
    let (n_rows, n_cols) = (s.rows, s.cols);
    if n_rows < 2 && n_cols < 2 {
        return None;
    }
    let mut taken: Vec<Option<usize>> = vec![None; n_rows * n_cols];
    let mut anchors: Vec<Placed> = Vec::new();
    for mut p in s.cells {
        let overlaps =
            (p.r.0..=p.r.1).any(|r| (p.c.0..=p.c.1).any(|c| taken[r * n_cols + c].is_some()));
        if overlaps {
            // Overlapping spans: the cell keeps only its own slot.
            (p.r.1, p.c.1) = (p.r.0, p.c.0);
            if let Some(other) = taken[p.r.0 * n_cols + p.c.0] {
                anchors[other].words.extend(p.words);
                continue;
            }
        }
        for r in p.r.0..=p.r.1 {
            for c in p.c.0..=p.c.1 {
                taken[r * n_cols + c] = Some(anchors.len());
            }
        }
        anchors.push(p);
    }
    let mut rows = Vec::with_capacity(n_rows);
    for r in 0..n_rows {
        let header = r < s.head_rows;
        let mut row = Vec::new();
        for c in 0..n_cols {
            match taken[r * n_cols + c] {
                Some(k) if (anchors[k].r.0, anchors[k].c.0) == (r, c) => {
                    let p = &anchors[k];
                    row.push(Cell {
                        text: cell_text(&p.words, words),
                        cols: p.c.1 - p.c.0 + 1,
                        rows: p.r.1 - p.r.0 + 1,
                        header,
                    });
                }
                Some(_) => {}
                None => row.push(Cell {
                    text: String::new(),
                    cols: 1,
                    rows: 1,
                    header,
                }),
            }
        }
        rows.push(row);
    }
    let before = if s.outside.is_empty() {
        String::new()
    } else {
        cell_text(&s.outside, words)
    };
    Some(Grid { before, rows })
}

/// The table models.
#[derive(Debug)]
pub(super) struct TableModel {
    pub rel: Model,
    pub split: Option<Model>,
    pub refine: Option<Model>,
    /// meta.json `tsr_rel_span`.
    pub spans: String,
}

impl TableModel {
    /// Reads one table block; `None` when the model finds no table in it, so the
    /// geometric table is used.
    pub fn read(
        &self,
        gray: &Gray,
        lines: &[&Line],
        decoder: &Decoder<'_>,
    ) -> Result<Option<Grid>> {
        let mut words = words_of(lines, decoder);
        if words.len() < 2 || words.len() > MAX_WORDS {
            return Ok(None);
        }
        // A right-to-left table is read mirrored, as a left-to-right one.
        let mirrored;
        let gray = if decoder.page_rtl {
            let w = gray.w as f32;
            let mut d = gray.d.clone();
            d.chunks_mut(gray.w).for_each(<[u8]>::reverse);
            mirrored = Gray {
                w: gray.w,
                h: gray.h,
                d,
            };
            for word in &mut words {
                word.bbox = [
                    w - word.bbox[2],
                    word.bbox[1],
                    w - word.bbox[0],
                    word.bbox[3],
                ];
            }
            words.sort_by(|a, b| a.line.cmp(&b.line).then(a.bbox[0].total_cmp(&b.bbox[0])));
            for line in words.chunk_by_mut(|a, b| a.line == b.line) {
                let n = line.len();
                for (pos, word) in line.iter_mut().enumerate() {
                    (word.pos, word.n) = (pos, n);
                }
            }
            &mirrored
        } else {
            gray
        };
        let n = words.len();
        let Some(table) = words.iter().map(|w| w.bbox).reduce(super::lines::union) else {
            return Ok(None);
        };
        let line_h = median(words.iter().map(|w| w.bbox[3] - w.bbox[1]).collect());
        let maps = match &self.split {
            Some(model) => split_maps(model, gray, table, line_h)?,
            None => None,
        };
        let base = word_features(&words, gray, table);
        let extra = split_features(&words, maps.as_ref());
        let feature_count = self
            .rel
            .input_shape("feat")
            .and_then(|s| s.last().copied())
            .and_then(|d| usize::try_from(d).ok())
            .unwrap_or(BASE_FEATURES + SPLIT_FEATURES);
        let mut feat = Vec::with_capacity(n * feature_count);
        for i in 0..n {
            let row = base[i * BASE_FEATURES..(i + 1) * BASE_FEATURES]
                .iter()
                .chain(&extra[i]);
            feat.extend(row.copied().take(feature_count));
        }
        // Word boxes in median line heights from the top-left word corner.
        let unit = line_h.max(1.0);
        let boxes: Vec<f32> = words
            .iter()
            .flat_map(|w| {
                let [x0, y0, x1, y1] = w.bbox;
                [x0 - table[0], y0 - table[1], x1 - table[0], y1 - table[1]].map(|v| v / unit)
            })
            .collect();
        let mut inputs = vec![
            input("feat", vec![1, n, feature_count], feat.clone())?,
            input("box", vec![1, n, 4], boxes.clone())?,
        ];
        if self.rel.input_shape("wid").is_some() {
            let vocab = self
                .rel
                .metadata("n_vocab")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|&v| v > 1)
                .ok_or_else(|| err("the table model has no vocabulary size"))?;
            let ids: Vec<i64> = words.iter().map(|w| word_id(&w.text, vocab)).collect();
            inputs.push(input("wid", vec![1, n], ids)?);
        }
        let (pair, mut tags) = self.rel.run(inputs, |out| {
            let (_, pair) = floats(out, 0)?;
            let (_, tags) = floats(out, 1)?;
            if pair.len() != 3 * n * n || tags.len() != 2 * n {
                return Err(err("unexpected table output"));
            }
            Ok((pair.to_vec(), tags.to_vec()))
        })?;
        if let Some(refine) = &self.refine {
            let inputs = vec![
                input("pair", vec![1, 3, n, n], pair.clone())?,
                input("tag", vec![1, n, 2], tags.clone())?,
                input("box", vec![1, n, 4], boxes)?,
                input("feat", vec![1, n, feature_count], feat)?,
                input(
                    "tfeat",
                    vec![1, n, REFINE_FEATURES],
                    refine_features(&words),
                )?,
            ];
            // The refiner changes only the word tags.
            tags = refine.run(inputs, |out| {
                let (_, refined) = floats(out, 1)?;
                if refined.len() != 2 * n {
                    return Err(err("unexpected table refiner output"));
                }
                Ok(refined.to_vec())
            })?;
        }
        let matrix = |k: usize| Square {
            n,
            d: pair[k * n * n..(k + 1) * n * n].to_vec(),
        };
        let (cell, row, col) = (matrix(0), matrix(1), matrix(2));
        Ok(structure([&cell, &row, &col], &tags, &words, &self.spans)
            .and_then(|s| to_grid(s, &words)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, bbox: Rect, line: usize) -> Word {
        Word {
            bbox,
            text: text.into(),
            line,
            pos: 0,
            n: 1,
        }
    }

    #[test]
    fn word_ids_ignore_case_and_digit_values() {
        assert_eq!(word_id("Total12", 4096), word_id("total99", 4096));
        assert_eq!(word_id("итог", 4096), 0);
        assert!(is_number_form("($1,234)**") && is_number_form("-12.5%") && !is_number_form("a1"));
    }

    #[test]
    fn word_relations_give_a_grid() {
        let words = [
            word("Name", [0.0, 0.0, 20.0, 10.0], 0),
            word("Qty", [50.0, 0.0, 70.0, 10.0], 0),
            word("Bolt", [0.0, 20.0, 20.0, 30.0], 1),
            word("4", [50.0, 20.0, 60.0, 30.0], 1),
        ];
        let related = |pairs: &[(usize, usize)]| {
            let mut l = Square::filled(4, -5.0);
            for &(a, b) in pairs {
                (l.d[a * 4 + b], l.d[b * 4 + a]) = (5.0, 5.0);
            }
            l
        };
        let (cell, row, col) = (
            related(&[]),
            related(&[(0, 1), (2, 3)]),
            related(&[(0, 2), (1, 3)]),
        );
        let tags = [1.0, -1.0, 1.0, -1.0, -1.0, -1.0, -1.0, -1.0];
        let grid = structure([&cell, &row, &col], &tags, &words, "rel2")
            .and_then(|s| to_grid(s, &words))
            .unwrap();
        assert_eq!(
            grid.html(),
            "<table>\n<tr><th>Name</th><th>Qty</th></tr>\n<tr><td>Bolt</td><td>4</td></tr>\n</table>"
        );
    }
}
