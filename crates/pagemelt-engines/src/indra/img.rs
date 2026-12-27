//! The few OpenCV operations Indra's pre- and post-processing use, with OpenCV's
//! sampling and rounding rules so the models see the pixels they expect.

/// An 8-bit grayscale image, row-major.
#[derive(Debug, Clone)]
pub(super) struct Gray {
    pub w: usize,
    pub h: usize,
    pub d: Vec<u8>,
}

/// A float image (ink maps), row-major.
#[derive(Debug, Clone, Default)]
pub(super) struct FImg {
    pub w: usize,
    pub h: usize,
    pub d: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Interp {
    Area,
    Linear,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Border {
    Replicate,
    Zero,
}

impl Gray {
    pub fn new(w: usize, h: usize, value: u8) -> Self {
        Self {
            w,
            h,
            d: vec![value; w * h],
        }
    }

    /// OpenCV's RGB to gray weights (BT.601, 14-bit fixed point).
    pub fn from_rgb(w: usize, h: usize, rgb: &[u8]) -> Self {
        let d = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| {
                let v = u32::from(p[0]) * 4899 + u32::from(p[1]) * 9617 + u32::from(p[2]) * 1868;
                ((v + 8192) >> 14) as u8
            })
            .collect();
        Self { w, h, d }
    }

    pub fn row(&self, y: usize) -> &[u8] {
        &self.d[y * self.w..(y + 1) * self.w]
    }

    /// The pixels of `[x0, x1) x [y0, y1)`, which must lie inside the image.
    pub fn crop(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Gray {
        let mut d = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            d.extend_from_slice(&self.row(y)[x0..x1]);
        }
        Gray {
            w: x1 - x0,
            h: y1 - y0,
            d,
        }
    }

    /// Turned a quarter turn counter-clockwise `times` times (`numpy.rot90`).
    pub fn rot90(&self, times: usize) -> Gray {
        let (w, h) = (self.w, self.h);
        match times % 4 {
            0 => self.clone(),
            2 => Gray {
                w,
                h,
                d: self.d.iter().rev().copied().collect(),
            },
            t => {
                let mut d = vec![0; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let (nx, ny) = if t == 1 {
                            (y, w - 1 - x)
                        } else {
                            (h - 1 - y, x)
                        };
                        d[ny * h + nx] = self.d[y * w + x];
                    }
                }
                Gray { w: h, h: w, d }
            }
        }
    }

    pub fn resize(&self, dw: usize, dh: usize, interp: Interp) -> Gray {
        if (dw, dh) == (self.w, self.h) {
            return self.clone();
        }
        let (sx, sy) = (self.w as f64 / dw as f64, self.h as f64 / dh as f64);
        let shrinking = sx >= 1.0 && sy >= 1.0;
        let halving = self.w == 2 * dw && self.h == 2 * dh;
        match interp {
            // OpenCV turns a linear halving into an area one.
            Interp::Area if shrinking => self.resize_area(dw, dh),
            Interp::Linear if halving => self.resize_area(dw, dh),
            _ => self.resize_linear(dw, dh, interp == Interp::Area),
        }
    }

    fn resize_area(&self, dw: usize, dh: usize) -> Gray {
        let mut out = Gray::new(dw, dh, 0);
        if self.w.is_multiple_of(dw) && self.h.is_multiple_of(dh) {
            let (fx, fy) = (self.w / dw, self.h / dh);
            let scale = 1.0 / (fx * fy) as f32;
            for y in 0..dh {
                for x in 0..dw {
                    let sum: u32 = (0..fy)
                        .map(|j| {
                            let row = self.row(y * fy + j);
                            row[x * fx..(x + 1) * fx]
                                .iter()
                                .map(|&v| u32::from(v))
                                .sum::<u32>()
                        })
                        .sum();
                    out.d[y * dw + x] = if (fx, fy) == (2, 2) {
                        ((sum + 2) >> 2) as u8
                    } else {
                        (sum as f32 * scale).round_ties_even() as u8
                    };
                }
            }
            return out;
        }
        let xt = area_table(self.w, dw);
        let yt = area_table(self.h, dh);
        let mut line = vec![0.0f32; dw];
        let mut sum = vec![0.0f32; dw];
        let mut current = 0;
        for (i, &(sy, dy, beta)) in yt.iter().enumerate() {
            let row = self.row(sy);
            line.fill(0.0);
            for &(sx, dx, alpha) in &xt {
                line[dx] += f32::from(row[sx]) * alpha;
            }
            if i == 0 || dy != current {
                if i > 0 {
                    store(&mut out, current, &sum);
                }
                sum.iter_mut().zip(&line).for_each(|(s, l)| *s = beta * l);
                current = dy;
            } else {
                sum.iter_mut().zip(&line).for_each(|(s, l)| *s += beta * l);
            }
        }
        store(&mut out, current, &sum);
        out
    }

    fn resize_linear(&self, dw: usize, dh: usize, area: bool) -> Gray {
        let coeff = |i: usize, s: usize, d: usize| {
            let (i0, i1, f) = linear_coeff(i, s, d, area);
            let b = (f * 2048.0).round_ties_even() as i32;
            (i0, i1, 2048 - b, b)
        };
        let xs: Vec<_> = (0..dw).map(|x| coeff(x, self.w, dw)).collect();
        let mut out = Gray::new(dw, dh, 0);
        for y in 0..dh {
            let (y0, y1, b0, b1) = coeff(y, self.h, dh);
            let (r0, r1) = (self.row(y0), self.row(y1));
            for (x, &(x0, x1, a0, a1)) in xs.iter().enumerate() {
                let s0 = i32::from(r0[x0]) * a0 + i32::from(r0[x1]) * a1;
                let s1 = i32::from(r1[x0]) * a0 + i32::from(r1[x1]) * a1;
                let v = (((b0 * (s0 >> 4)) >> 16) + ((b1 * (s1 >> 4)) >> 16) + 2) >> 2;
                out.d[y * dw + x] = v.clamp(0, 255) as u8;
            }
        }
        out
    }

    /// `cv2.warpAffine` with bilinear sampling; `m` maps source to destination.
    pub fn warp(&self, m: [f64; 6], border: Border) -> Gray {
        let [a, b, c, d, e, f] = m;
        let det = a * e - b * d;
        let k = if det == 0.0 { 0.0 } else { 1.0 / det };
        let (ia, ib, id, ie) = (e * k, -b * k, -d * k, a * k);
        let (ic, iff) = (-ia * c - ib * f, -id * c - ie * f);
        let (w, h) = (self.w as isize, self.h as isize);
        let px = |x: isize, y: isize| -> f32 {
            match border {
                Border::Replicate => {
                    f32::from(self.d[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize])
                }
                Border::Zero if x < 0 || y < 0 || x >= w || y >= h => 0.0,
                Border::Zero => f32::from(self.d[(y * w + x) as usize]),
            }
        };
        let mut out = Gray::new(self.w, self.h, 0);
        for y in 0..self.h {
            let (bx, by) = (ib * y as f64 + ic, ie * y as f64 + iff);
            for x in 0..self.w {
                let sx = ia * x as f64 + bx;
                let sy = id * x as f64 + by;
                let (x0, y0) = (sx.floor(), sy.floor());
                let (fx, fy) = ((sx - x0) as f32, (sy - y0) as f32);
                let (x0, y0) = (x0 as isize, y0 as isize);
                let top = px(x0, y0) * (1.0 - fx) + px(x0 + 1, y0) * fx;
                let bottom = px(x0, y0 + 1) * (1.0 - fx) + px(x0 + 1, y0 + 1) * fx;
                out.d[y * self.w + x] = (top * (1.0 - fy) + bottom * fy)
                    .round_ties_even()
                    .clamp(0.0, 255.0) as u8;
            }
        }
        out
    }
}

/// `cv2.getRotationMatrix2D` about the image centre, scale 1.
pub(super) fn rotation_matrix(w: usize, h: usize, degrees: f64) -> [f64; 6] {
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let (sin, cos) = degrees.to_radians().sin_cos();
    [
        cos,
        sin,
        (1.0 - cos) * cx - sin * cy,
        -sin,
        cos,
        sin * cx + (1.0 - cos) * cy,
    ]
}

fn store(out: &mut Gray, y: usize, sum: &[f32]) {
    let w = out.w;
    for (o, s) in out.d[y * w..(y + 1) * w].iter_mut().zip(sum) {
        *o = s.round_ties_even().clamp(0.0, 255.0) as u8;
    }
}

/// (source index, destination index, weight) entries of an area shrink, as OpenCV builds them.
fn area_table(ssize: usize, dsize: usize) -> Vec<(usize, usize, f32)> {
    let scale = ssize as f64 / dsize as f64;
    let mut table = Vec::with_capacity(ssize + 2 * dsize);
    for d in 0..dsize {
        let f1 = d as f64 * scale;
        let f2 = f1 + scale;
        let width = scale.min(ssize as f64 - f1);
        let s2 = (f2.floor() as usize).min(ssize - 1);
        let s1 = (f1.ceil() as usize).min(s2);
        if s1 as f64 - f1 > 1e-3 {
            table.push((s1 - 1, d, ((s1 as f64 - f1) / width) as f32));
        }
        for s in s1..s2 {
            table.push((s, d, (1.0 / width) as f32));
        }
        if f2 - s2 as f64 > 1e-3 {
            let cover = (f2 - s2 as f64).min(1.0).min(width);
            table.push((s2, d, (cover / width) as f32));
        }
    }
    table
}

/// The two source indices and the second one's weight for destination index `i`.
/// `area` is OpenCV's variant for `INTER_AREA` when enlarging.
fn linear_coeff(i: usize, ssize: usize, dsize: usize, area: bool) -> (usize, usize, f32) {
    let scale = ssize as f64 / dsize as f64;
    let (mut s, mut f) = if area {
        let s = (i as f64 * scale).floor();
        let f = (i + 1) as f64 - (s + 1.0) / scale;
        (
            s as isize,
            if f <= 0.0 {
                0.0
            } else {
                (f - f.floor()) as f32
            },
        )
    } else {
        let f = ((i as f64 + 0.5) * scale - 0.5) as f32;
        let s = f.floor();
        (s as isize, f - s)
    };
    if s < 0 {
        (s, f) = (0, 0.0);
    }
    if s >= ssize as isize - 1 {
        (s, f) = (ssize as isize - 1, 0.0);
    }
    let s = s as usize;
    (s, (s + 1).min(ssize - 1), f)
}

impl FImg {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            d: vec![0.0; w * h],
        }
    }

    /// Linear resize to `dw` x the same height (`rec_preproc.widen`).
    pub fn widen(&self, dw: usize) -> FImg {
        let mut out = FImg::new(dw, self.h);
        for x in 0..dw {
            let (x0, x1, f) = linear_coeff(x, self.w, dw, false);
            for y in 0..self.h {
                let row = y * self.w;
                out.d[y * dw + x] = self.d[row + x0] * (1.0 - f) + self.d[row + x1] * f;
            }
        }
        out
    }
}

/// Connected regions of a mask, in raster order of their first pixel.
/// Returns each pixel's label (0 = background, regions from 1) and per region
/// `[x0, y0, x1, y1, area]` with exclusive maxima.
pub(super) fn components(mask: &[bool], w: usize, eight: bool) -> (Vec<u32>, Vec<[usize; 5]>) {
    let mut labels = vec![0u32; mask.len()];
    let mut stats = Vec::new();
    let mut stack = Vec::new();
    let h = mask.len().checked_div(w).unwrap_or(0);
    for start in 0..mask.len() {
        if !mask[start] || labels[start] != 0 {
            continue;
        }
        let label = stats.len() as u32 + 1;
        let mut s = [usize::MAX, usize::MAX, 0, 0, 0];
        labels[start] = label;
        stack.push(start);
        while let Some(p) = stack.pop() {
            let (x, y) = (p % w, p / w);
            s = [
                s[0].min(x),
                s[1].min(y),
                s[2].max(x + 1),
                s[3].max(y + 1),
                s[4] + 1,
            ];
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let q = ny * w + nx;
                    if (eight || nx == x || ny == y) && mask[q] && labels[q] == 0 {
                        labels[q] = label;
                        stack.push(q);
                    }
                }
            }
        }
        stats.push(s);
    }
    (labels, stats)
}

/// `numpy.median`: the mean of the middle two for an even count; 0 when empty.
pub(super) fn median(mut values: Vec<f32>) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(w: usize, h: usize) -> Gray {
        Gray {
            w,
            h,
            d: (0..w * h).map(|i| (i * 37 % 251) as u8).collect(),
        }
    }

    // Expected values come from OpenCV 4 on the same ramp.
    #[test]
    fn resizing_matches_opencv() {
        let src = ramp(7, 5);
        assert_eq!(src.resize(3, 2, Interp::Area).d, RAMP_AREA);
        assert_eq!(src.resize(4, 3, Interp::Linear).d, RAMP_LINEAR);
        assert_eq!(src.resize(9, 6, Interp::Area).d, RAMP_AREA_UP);
    }

    const RAMP_AREA: [u8; 6] = [33, 117, 202, 52, 137, 178];
    const RAMP_LINEAR: [u8; 12] = [16, 81, 146, 211, 30, 95, 159, 224, 43, 108, 173, 133];
    const RAMP_AREA_UP: [u8; 54] = [
        0, 26, 53, 79, 111, 143, 169, 196, 222, 6, 33, 59, 86, 117, 149, 175, 202, 228, 13, 39, 66,
        92, 124, 155, 182, 208, 235, 19, 45, 72, 98, 130, 162, 188, 215, 241, 25, 52, 78, 105, 136,
        168, 195, 207, 197, 32, 58, 85, 111, 143, 175, 201, 156, 3,
    ];

    #[test]
    fn quarter_turns_match_rot90() {
        let g = Gray {
            w: 3,
            h: 2,
            d: vec![0, 1, 2, 3, 4, 5],
        };
        assert_eq!(g.rot90(1).d, [2, 5, 1, 4, 0, 3]);
        assert_eq!(g.rot90(2).d, [5, 4, 3, 2, 1, 0]);
        assert_eq!(g.rot90(3).d, [3, 0, 4, 1, 5, 2]);
    }

    #[test]
    fn regions_respect_connectivity() {
        let mask = [true, false, false, true];
        assert_eq!(components(&mask, 2, false).1.len(), 2);
        assert_eq!(components(&mask, 2, true).1.len(), 1);
    }
}
