//! Page skew and quarter turns (`indra_ocr/pipeline.py`, Apache-2.0).

use super::detect::{Rect, size};
use super::img::{Border, Gray, Interp, rotation_matrix};

const DESKEW_MAX: f64 = 45.0;
/// Smaller tilts are left alone.
const DESKEW_MIN: f64 = 0.3;
const PREVIEW_SIDE: usize = 1600;
pub(super) const ORIENT_SIDE: usize = 768;
/// The orientation class for pages set in vertical columns.
pub(super) const VERTICAL: usize = 4;

fn scaled(gray: &Gray, side: usize) -> Gray {
    let s = side as f64 / gray.h.max(gray.w) as f64;
    gray.resize(
        size(gray.w as f64 * s),
        size(gray.h as f64 * s),
        Interp::Area,
    )
}

/// The page shrunk once for the skew search and the orientation model.
pub(super) fn preview(gray: &Gray) -> Gray {
    if gray.h.max(gray.w) <= PREVIEW_SIDE {
        gray.clone()
    } else {
        scaled(gray, PREVIEW_SIDE)
    }
}

/// uint8 ink map (255 = ink) of the page shrunk to `side`.
fn ink_thumb(gray: &Gray, side: usize) -> Gray {
    let mut small = scaled(gray, side);
    small.d.iter_mut().for_each(|v| *v = 255 - *v);
    small
}

/// How sharply the row ink profile changes with the page turned `degrees`.
fn sharpness(ink: &Gray, degrees: f64) -> f64 {
    let turned = ink.warp(rotation_matrix(ink.w, ink.h, degrees), Border::Zero);
    let rows: Vec<i64> = turned
        .d
        .chunks(turned.w)
        .map(|r| r.iter().map(|&v| i64::from(v)).sum())
        .collect();
    rows.windows(2)
        .map(|w| ((w[1] - w[0]) as f64).powi(2))
        .sum()
}

/// `numpy.arange(from, to, step)` with the end included.
fn range(from: f64, to: f64, step: f64) -> impl Iterator<Item = f64> {
    let n = ((to + 1e-6 - from) / step).ceil().max(0.0) as usize;
    (0..n).map(move |i| from + i as f64 * step)
}

/// The first angle with the highest score.
fn sharpest(ink: &Gray, angles: &[f64]) -> (f64, f64) {
    angles
        .iter()
        .map(|&a| (a, sharpness(ink, a)))
        .fold((0.0, f64::NEG_INFINITY), |best, x| {
            if x.1 > best.1 { x } else { best }
        })
}

/// Degrees (counter-clockwise) that level the text rows.
pub(super) fn estimate_skew(gray: &Gray) -> f64 {
    let fine = ink_thumb(gray, 800);
    let ink: u64 = fine.d.iter().map(|&v| u64::from(v)).sum();
    // A blank page has no rows to level.
    if (ink as f64) < 0.003 * 255.0 * fine.d.len() as f64 {
        return 0.0;
    }
    let coarse = ink_thumb(gray, 150);
    let mut grid: Vec<(f64, f64)> = range(-DESKEW_MAX, DESKEW_MAX, 2.0)
        .map(|a| (a, sharpness(&coarse, a)))
        .collect();
    grid.sort_by(|a, b| a.1.total_cmp(&b.1));
    let starts = [0.0, grid[grid.len() - 2].0, grid[grid.len() - 1].0];
    let near: Vec<f64> = starts
        .iter()
        .flat_map(|&a| range(a - 2.0, a + 2.0, 0.5))
        .collect();
    let (a1, _) = sharpest(&fine, &near);
    let last: Vec<f64> = range(a1 - 0.5, a1 + 0.5, 0.1).collect();
    sharpest(&fine, &last).0
}

/// The page rotated about its centre, same size.
pub(super) fn rotate_page(gray: &Gray, degrees: f64) -> Gray {
    gray.warp(rotation_matrix(gray.w, gray.h, degrees), Border::Replicate)
}

/// Whether a tilt is worth undoing.
pub(super) fn tilted(degrees: f64) -> bool {
    degrees.abs() >= DESKEW_MIN
}

/// The orientation model's input: an ink map, long side scaled, padded square.
pub(super) fn orient_input(gray: &Gray) -> Vec<f32> {
    let small = scaled(gray, ORIENT_SIDE);
    let mut out = vec![0.0; ORIENT_SIDE * ORIENT_SIDE];
    for y in 0..small.h.min(ORIENT_SIDE) {
        for (x, &v) in small.row(y).iter().take(ORIENT_SIDE).enumerate() {
            out[y * ORIENT_SIDE + x] = 1.0 - f32::from(v) / 255.0;
        }
    }
    out
}

/// A page after its turn and straightening.
pub(super) struct Upright {
    pub gray: Gray,
    /// The orientation class undone: quarter turns, or [`VERTICAL`].
    pub class: usize,
    /// Degrees of tilt undone after the turn.
    pub skew: f64,
}

/// Turns the page upright (class `k`) and levels it; `skew` was measured before the turn.
pub(super) fn turn(gray: &Gray, k: usize, skew: f64, small: &Gray) -> Upright {
    // numpy.rot90 counter-clockwise turns to apply.
    let q = if k == VERTICAL { 1 } else { (4 - k % 4) % 4 };
    let mut out = gray.rot90(q);
    // After a quarter turn the rows were columns: measure again.
    let mut skew = skew;
    if k == 1 || k == 3 || k == VERTICAL {
        skew = estimate_skew(&small.rot90(q));
    }
    if tilted(skew) {
        out = rotate_page(&out, skew);
    } else {
        skew = 0.0;
    }
    Upright {
        gray: out,
        class: k,
        skew,
    }
}

impl Upright {
    /// A box on the upright page mapped back to the page as given.
    pub fn original(&self, b: Rect) -> Rect {
        let (w, h) = (self.gray.w as f64, self.gray.h as f64);
        let mut b = b.map(f64::from);
        if self.skew != 0.0 {
            let m = rotation_matrix(self.gray.w, self.gray.h, -self.skew);
            let corners = [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])]
                .map(|(x, y)| (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]));
            let low =
                |f: fn((f64, f64)) -> f64| corners.map(f).into_iter().fold(f64::INFINITY, f64::min);
            let high = |f: fn((f64, f64)) -> f64| {
                corners.map(f).into_iter().fold(f64::NEG_INFINITY, f64::max)
            };
            b = [
                low(|c| c.0).clamp(0.0, w),
                low(|c| c.1).clamp(0.0, h),
                high(|c| c.0).clamp(0.0, w),
                high(|c| c.1).clamp(0.0, h),
            ];
        }
        // Undo the quarter turns by turning counter-clockwise what is left of a circle.
        let turns = if self.class == VERTICAL {
            3
        } else {
            self.class % 4
        };
        let (mut width, mut height) = (w, h);
        for _ in 0..turns {
            // (x, y) -> (y, width - x)
            b = [b[1], width - b[2], b[3], width - b[0]];
            std::mem::swap(&mut width, &mut height);
        }
        b.map(|v| v as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of level text rows.
    fn rows() -> Gray {
        let mut g = Gray::new(600, 800, 255);
        for y in (100..700).step_by(40) {
            g.d[y * 600..(y + 12) * 600]
                .chunks_mut(600)
                .for_each(|r| r[80..520].fill(0));
        }
        g
    }

    #[test]
    fn skew_is_found_and_a_blank_page_has_none() {
        assert!(estimate_skew(&rows()).abs() < 0.2);
        let tilted = rotate_page(&rows(), 5.0);
        assert!((estimate_skew(&tilted) + 5.0).abs() < 0.3);
        assert_eq!(estimate_skew(&Gray::new(600, 800, 255)), 0.0);
    }

    #[test]
    fn boxes_return_to_the_turned_page() {
        let g = Gray::new(40, 20, 255);
        let mut marked = g.clone();
        marked.d[2 * 40 + 5] = 0; // pixel (5, 2)
        for k in [1, 2, 3, VERTICAL] {
            let up = turn(&marked, k, 0.0, &g);
            let at = up.gray.d.iter().position(|&v| v == 0).unwrap();
            let (x, y) = ((at % up.gray.w) as f32, (at / up.gray.w) as f32);
            assert_eq!(
                up.original([x, y, x + 1.0, y + 1.0]),
                [5.0, 2.0, 6.0, 3.0],
                "class {k}"
            );
        }
    }
}
