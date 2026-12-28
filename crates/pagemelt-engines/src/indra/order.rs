//! Reading order: line features, the order model's pairwise decisions, and the
//! XY-cut fallback (`indra_ocr/order_post.py`, Apache-2.0).

use super::detect::Rect;
use super::img::median;
use super::text::is_wide;

/// The order model's line classes.
pub(super) const CLASSES: usize = 10;
pub(super) const SECTION_HEADER: usize = 1;
pub(super) const PAGE_HEADER: usize = 2;
pub(super) const PAGE_FOOTER: usize = 3;
pub(super) const LIST_GROUP: usize = 4;
pub(super) const TABLE: usize = 5;
pub(super) const CAPTION: usize = 6;
pub(super) const FOOTNOTE: usize = 7;
pub(super) const TABLE_OF_CONTENTS: usize = 8;
pub(super) const FORM: usize = 9;

pub(super) const FEATURES: usize = 16;

/// A square matrix of pairwise logits.
#[derive(Debug, Clone)]
pub(super) struct Square {
    pub n: usize,
    pub d: Vec<f32>,
}

impl Square {
    pub fn filled(n: usize, value: f32) -> Self {
        Self {
            n,
            d: vec![value; n * n],
        }
    }

    pub fn at(&self, i: usize, j: usize) -> f32 {
        self.d[i * self.n + j]
    }

    pub fn sub(&self, members: &[usize]) -> Square {
        let d = members
            .iter()
            .flat_map(|&i| members.iter().map(move |&j| self.at(i, j)))
            .collect();
        Square {
            n: members.len(),
            d,
        }
    }
}

/// `[N, FEATURES]` geometry and text features of the lines.
pub(super) fn line_features(boxes: &[Rect], page: (f32, f32), texts: &[&str]) -> Vec<f32> {
    let (pw, ph) = page;
    let widths: Vec<f32> = boxes.iter().map(|b| (b[2] - b[0]).max(1e-3)).collect();
    let heights: Vec<f32> = boxes.iter().map(|b| (b[3] - b[1]).max(1e-3)).collect();
    let typical = median(heights.clone());
    let mut out = Vec::with_capacity(boxes.len() * FEATURES);
    for (i, b) in boxes.iter().enumerate() {
        let (w, h) = (widths[i], heights[i]);
        out.extend([
            b[0] / pw,
            b[1] / ph,
            b[2] / pw,
            b[3] / ph,
            (b[0] + b[2]) / (2.0 * pw),
            (b[1] + b[3]) / (2.0 * ph),
            w / pw,
            (h / typical).ln(),
            (w / h).ln() / 4.0,
            typical / ph * 20.0,
        ]);
        let mut text = [0.0f32; 6];
        let t = texts[i].trim();
        let chars: Vec<char> = t.chars().collect();
        if let (Some(&first), Some(&last)) = (chars.first(), chars.last()) {
            let n = chars.len();
            // East Asian wide characters count twice.
            let length = n + chars.iter().filter(|&&c| is_wide(c)).count();
            text[0] = (length as f64).ln_1p() as f32 / 5.0;
            text[1] = chars.iter().filter(|c| c.is_numeric()).count() as f32 / n as f32;
            let head: String = chars.iter().take(3).collect();
            let head = head.trim_end_matches(['.', ')']);
            let numbered = n > 3 && !head.is_empty() && head.chars().all(|c| c.is_numeric());
            text[2] = f32::from("•-–▪◦*·→".contains(first) || numbered);
            text[3] = f32::from(last == '-');
            text[4] = f32::from(".!?:;。！？：；．".contains(last));
            text[5] = f32::from(first.is_uppercase());
        }
        out.extend(text);
    }
    out
}

/// Order from pairwise logits (`a[i, j] > 0`: i before j): rank by row sums,
/// then move single items while that raises the summed log-probability.
pub(super) fn decode_order(a: &Square) -> Vec<usize> {
    let n = a.n;
    if n <= 1 {
        return (0..n).collect();
    }
    // log P(i before j)
    let lp: Vec<f64> =
        a.d.iter()
            .map(|&v| {
                let x = -f64::from(v);
                -(x.max(0.0) + (-x.abs()).exp().ln_1p())
            })
            .collect();
    let lp = |i: usize, j: usize| lp[i * n + j];
    let score: Vec<f64> = (0..n)
        .map(|i| -(0..n).map(|j| lp(i, j)).sum::<f64>() + (0..n).map(|j| lp(j, i)).sum::<f64>())
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&x, &y| score[x].total_cmp(&score[y]));
    for _ in 0..4 {
        let mut improved = false;
        for x in order.clone() {
            let Some(current) = order.iter().position(|&v| v == x) else {
                continue;
            };
            let mut rest = order.clone();
            rest.remove(current);
            let mut after: f64 = rest.iter().map(|&r| lp(x, r)).sum();
            let mut before = 0.0;
            let mut gains = Vec::with_capacity(n);
            gains.push(after);
            for &r in &rest {
                before += lp(r, x);
                after -= lp(x, r);
                gains.push(before + after);
            }
            let mut best = 0;
            for (k, &g) in gains.iter().enumerate() {
                if g > gains[best] {
                    best = k;
                }
            }
            if gains[best] > gains[current] + 1e-6 {
                rest.insert(best, x);
                order = rest;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
    order
}

/// Rows top to bottom (centres within half a line height share a row), left to right.
fn top_down(boxes: &[Rect], ids: &[usize]) -> Vec<usize> {
    let h = median(ids.iter().map(|&i| boxes[i][3] - boxes[i][1]).collect());
    let row =
        |i: usize| ((boxes[i][1] + boxes[i][3]) / 2.0 / (h * 0.5).max(1e-3)).round_ties_even();
    let mut out = ids.to_vec();
    out.sort_by(|&a, &b| {
        row(a)
            .total_cmp(&row(b))
            .then(boxes[a][0].total_cmp(&boxes[b][0]))
    });
    out
}

/// The widest whitespace gap across `axis` (0 = x, 1 = y): its size and the
/// ids before and after it.
fn best_cut(boxes: &[Rect], ids: &[usize], axis: usize) -> Option<(f32, Vec<usize>, Vec<usize>)> {
    let mut sorted = ids.to_vec();
    sorted.sort_by(|&a, &b| boxes[a][axis].total_cmp(&boxes[b][axis]));
    let mut end = boxes[*sorted.first()?][axis + 2];
    let mut best = (0.0, 0);
    for (k, &i) in sorted.iter().enumerate().skip(1) {
        let gap = boxes[i][axis] - end;
        if gap > best.0 {
            best = (gap, k);
        }
        end = end.max(boxes[i][axis + 2]);
    }
    (best.1 > 0).then(|| {
        let second = sorted.split_off(best.1);
        (best.0, sorted, second)
    })
}

fn cut(boxes: &[Rect], ids: &[usize]) -> Option<(f32, Vec<usize>, Vec<usize>)> {
    match (best_cut(boxes, ids, 1), best_cut(boxes, ids, 0)) {
        (Some(y), Some(x)) => Some(if y.0 >= x.0 { y } else { x }),
        (y, x) => y.or(x),
    }
}

/// Recursive XY-cut over `ids`: split at the widest gap, upper or left part first.
pub(super) fn xycut(boxes: &[Rect], ids: &[usize]) -> Vec<usize> {
    if ids.len() <= 1 {
        return ids.to_vec();
    }
    match cut(boxes, ids) {
        Some((_, first, second)) => [xycut(boxes, &first), xycut(boxes, &second)].concat(),
        None => top_down(boxes, ids),
    }
}

/// Blocks in reading order by XY-cut, for vertical pages the order model does
/// not know. A cut needs a gap of at least one median line height.
pub(super) fn xycut_blocks(boxes: &[Rect]) -> Vec<Vec<usize>> {
    fn split(boxes: &[Rect], ids: &[usize], h: f32, out: &mut Vec<Vec<usize>>) {
        match cut(boxes, ids) {
            Some((gap, first, second)) if ids.len() > 1 && gap >= h => {
                split(boxes, &first, h, out);
                split(boxes, &second, h, out);
            }
            _ => out.push(xycut(boxes, ids)),
        }
    }
    let ids: Vec<usize> = (0..boxes.len()).collect();
    let h = median(boxes.iter().map(|b| b[3] - b[1]).collect());
    let mut out = Vec::new();
    if !ids.is_empty() {
        split(boxes, &ids, h, &mut out);
    }
    out
}

/// Average-linkage clustering of pairwise "same group" logits: merge the two
/// groups with the highest mean logit between them while that mean is positive.
pub(super) fn cluster(logits: &Square) -> Vec<Vec<usize>> {
    let n = logits.n;
    if n == 0 {
        return Vec::new();
    }
    let mut s: Vec<f64> = logits.d.iter().map(|&v| f64::from(v)).collect();
    for i in 0..n {
        s[i * n + i] = 0.0;
    }
    let mut means = s.clone();
    for i in 0..n {
        means[i * n + i] = f64::NEG_INFINITY;
    }
    let argmax = |row: &[f64]| {
        let mut best = 0;
        for (j, &v) in row.iter().enumerate() {
            if v > row[best] {
                best = j;
            }
        }
        best
    };
    let mut size = vec![1.0f64; n];
    let mut alive = vec![true; n];
    let mut members: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
    let mut best: Vec<usize> = (0..n).map(|i| argmax(&means[i * n..(i + 1) * n])).collect();
    let mut best_value: Vec<f64> = (0..n).map(|i| means[i * n + best[i]]).collect();
    for _ in 1..n {
        let a = argmax(&best_value);
        let b = best[a];
        if best_value[a] <= 0.0 {
            break;
        }
        let (a, b) = (a.min(b), a.max(b));
        for j in 0..n {
            s[a * n + j] += s[b * n + j];
        }
        for j in 0..n {
            s[j * n + a] += s[j * n + b];
        }
        s[a * n + a] = 0.0;
        size[a] += size[b];
        alive[b] = false;
        let moved = std::mem::take(&mut members[b]);
        members[a].extend(moved);
        let row: Vec<f64> = (0..n)
            .map(|j| {
                if j == a || !alive[j] {
                    f64::NEG_INFINITY
                } else {
                    s[a * n + j] / (size[a] * size[j])
                }
            })
            .collect();
        for j in 0..n {
            means[a * n + j] = row[j];
            means[j * n + a] = row[j];
            means[b * n + j] = f64::NEG_INFINITY;
            means[j * n + b] = f64::NEG_INFINITY;
        }
        best_value[b] = f64::NEG_INFINITY;
        best[a] = argmax(&row);
        best_value[a] = row[best[a]];
        for j in 0..n {
            if j == a || !alive[j] {
                continue;
            }
            if best[j] == a || best[j] == b {
                best[j] = argmax(&means[j * n..(j + 1) * n]);
                best_value[j] = means[j * n + best[j]];
            }
            if row[j] > best_value[j] {
                best[j] = a;
                best_value[j] = row[j];
            }
        }
    }
    (0..n)
        .filter(|&i| alive[i])
        .map(|i| {
            let mut m = std::mem::take(&mut members[i]);
            m.sort_unstable();
            m
        })
        .collect()
}

/// The class with the highest summed logit over `lines` (`cls` is `[N, CLASSES]`).
pub(super) fn class_of(cls: &[f32], lines: &[usize]) -> usize {
    let sum = |c: usize| lines.iter().map(|&i| cls[i * CLASSES + c]).sum::<f32>();
    let mut best = 0;
    for c in 1..CLASSES {
        if sum(c) > sum(best) {
            best = c;
        }
    }
    best
}

/// Reading order with the layout heads: cluster lines into blocks, order lines
/// inside each, then order the blocks by their mean pairwise logit.
pub(super) fn blocks_order(a: &Square, same: &Square, boxes: &[Rect], cls: &[f32]) -> Vec<usize> {
    let n = a.n;
    if n <= 1 {
        return (0..n).collect();
    }
    let blocks = cluster(same);
    let inner: Vec<Vec<usize>> = blocks
        .iter()
        .map(|b| match class_of(cls, b) {
            TABLE | TABLE_OF_CONTENTS | FORM => top_down(boxes, b),
            _ => xycut(boxes, b),
        })
        .collect();
    let m = blocks.len();
    let mean = |p: usize, q: usize| {
        let sum: f64 = blocks[p]
            .iter()
            .flat_map(|&i| blocks[q].iter().map(move |&j| f64::from(a.at(i, j))))
            .sum();
        sum / (blocks[p].len() * blocks[q].len()) as f64
    };
    let mut between = Square::filled(m, 0.0);
    for p in 0..m {
        for q in p + 1..m {
            let v = mean(p, q) as f32;
            between.d[p * m + q] = v;
            between.d[q * m + p] = -v;
        }
    }
    decode_order(&between)
        .into_iter()
        .flat_map(|k| inner[k].iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairwise_logits_give_a_total_order() {
        // 2 before 0 before 1.
        let a = Square {
            n: 3,
            d: vec![0.0, 4.0, -4.0, -4.0, 0.0, -4.0, 4.0, 4.0, 0.0],
        };
        assert_eq!(decode_order(&a), [2, 0, 1]);
    }

    #[test]
    fn one_wrong_pair_does_not_join_two_groups() {
        let l = Square {
            n: 4,
            d: vec![
                0.0, 5.0, -5.0, -5.0, 5.0, 0.0, 1.0, -5.0, -5.0, 1.0, 0.0, 5.0, -5.0, -5.0, 5.0,
                0.0,
            ],
        };
        assert_eq!(cluster(&l), [vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn xycut_reads_columns_before_crossing() {
        let boxes = [
            [60.0, 0.0, 100.0, 10.0],
            [0.0, 0.0, 40.0, 10.0],
            [0.0, 12.0, 40.0, 22.0],
            [60.0, 12.0, 100.0, 22.0],
        ];
        assert_eq!(xycut(&boxes, &[0, 1, 2, 3]), [1, 2, 0, 3]);
        assert_eq!(xycut_blocks(&boxes).len(), 2);
    }
}
