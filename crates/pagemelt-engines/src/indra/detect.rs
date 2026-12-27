//! The text line detector: its input and the decoding of its maps
//! (`indra_ocr/det_post.py` and `OrtOCR.detect`, Apache-2.0).

use super::img::{FImg, Gray, Interp, components, median};
use super::session::{Model, Result, err, floats, input};

const OUT_STRIDE: f32 = 2.0;
const INPUT_MULTIPLE: usize = 32;
const CORE_X_SHRINK: f64 = 0.15;
/// Median line height (input px) under which the page is detected again, larger.
const ADAPTIVE_MIN_H: f32 = 9.0;
const ADAPTIVE_TARGET_H: f32 = 12.0;
const ADAPTIVE_MAX_SIDE: usize = 2048;
const PICTURE_MIN_AREA: f32 = 0.004;

/// `[x0, y0, x1, y1]` in pixels.
pub(super) type Rect = [f32; 4];

/// Python's `round` for a non-negative size, at least 1.
pub(super) fn size(v: f64) -> usize {
    (v.round_ties_even() as usize).max(1)
}

/// The page scaled so its long side is `long_side`, as an ink map padded to a multiple of 32.
fn page_to_input(gray: &Gray, long_side: usize) -> (FImg, f32) {
    let scale = long_side as f64 / gray.h.max(gray.w) as f64;
    let (nh, nw) = (size(gray.h as f64 * scale), size(gray.w as f64 * scale));
    let interp = if scale < 1.0 {
        Interp::Area
    } else {
        Interp::Linear
    };
    let small = gray.resize(nw, nh, interp);
    let mut out = FImg::new(
        nw.next_multiple_of(INPUT_MULTIPLE),
        nh.next_multiple_of(INPUT_MULTIPLE),
    );
    for y in 0..nh {
        for (x, &v) in small.row(y).iter().enumerate() {
            out.d[y * out.w + x] = 1.0 - f32::from(v) / 255.0;
        }
    }
    (out, scale as f32)
}

/// Line boxes in input pixels from the core logit and the top and bottom distance maps.
fn decode(maps: &[f32], w: usize, h: usize) -> Vec<Rect> {
    let n = w * h;
    let (core, rest) = maps.split_at(n);
    let (top, bottom) = rest.split_at(n);
    let mask: Vec<bool> = core
        .iter()
        .map(|&v| 1.0 / (1.0 + (-v).exp()) > 0.5)
        .collect();
    let (labels, stats) = components(&mask, w, false);
    let mut sums = vec![(0.0f64, 0.0f64); stats.len()];
    for (p, &label) in labels.iter().enumerate() {
        if label == 0 {
            continue;
        }
        let y = ((p / w) as f32 + 0.5) * OUT_STRIDE;
        let s = &mut sums[label as usize - 1];
        s.0 += f64::from(y - top[p]);
        s.1 += f64::from(y + bottom[p]);
    }
    stats
        .iter()
        .zip(sums)
        .filter(|(s, _)| s[4] >= 2)
        .map(|(s, (y0, y1))| {
            let (y0, y1) = (y0 / s[4] as f64, y1 / s[4] as f64);
            let lh = (y1 - y0).max(1.0);
            let ex = (CORE_X_SHRINK * lh).min(0.5 * lh);
            let stride = f64::from(OUT_STRIDE);
            [
                (s[0] as f64 * stride - ex) as f32,
                y0 as f32,
                (s[2] as f64 * stride + ex) as f32,
                y1 as f32,
            ]
        })
        .collect()
}

/// Picture regions in page pixels from the detector's fourth channel.
fn pictures(logit: &[f32], w: usize, scale: f32, page: &Gray) -> Vec<Rect> {
    // A probability above one half.
    let mask: Vec<bool> = logit.iter().map(|&v| v > 0.0).collect();
    let (_, stats) = components(&mask, w, true);
    let f = OUT_STRIDE / scale;
    let min_area = PICTURE_MIN_AREA * page.h as f32 * page.w as f32;
    stats
        .iter()
        .map(|s| {
            [
                s[0] as f32 * f,
                s[1] as f32 * f,
                (s[2] as f32 * f).min(page.w as f32),
                (s[3] as f32 * f).min(page.h as f32),
            ]
        })
        .filter(|b| (b[2] - b[0]) * (b[3] - b[1]) >= min_area)
        .collect()
}

/// What one detector pass found, in input pixels.
struct Pass {
    boxes: Vec<Rect>,
    scale: f32,
    picture: Option<(Vec<f32>, usize)>,
}

fn pass(det: &Model, gray: &Gray, long_side: usize) -> Result<Pass> {
    let (x, scale) = page_to_input(gray, long_side);
    let shape = vec![1, 1, x.h, x.w];
    det.run(vec![input("x", shape, x.d)?], |out| {
        let (shape, maps) = floats(out, 0)?;
        let &[_, channels, h, w] = shape.as_slice() else {
            return Err(err("unexpected detector output"));
        };
        if channels < 3 || maps.len() < channels * h * w {
            return Err(err("unexpected detector output"));
        }
        let picture = (channels > 3).then(|| (maps[3 * w * h..4 * w * h].to_vec(), w));
        Ok(Pass {
            boxes: decode(&maps[..3 * w * h], w, h),
            scale,
            picture,
        })
    })
}

fn median_height(boxes: &[Rect]) -> f32 {
    median(boxes.iter().map(|b| b[3] - b[1]).collect())
}

/// Text line boxes and picture regions in page pixels.
// shortcut: no tiled second pass; it starts above 4096 px and `limits::MAX_RENDER_SIDE_PX`
// keeps every page under that.
pub(super) fn detect(det: &Model, gray: &Gray, long_side: usize) -> Result<(Vec<Rect>, Vec<Rect>)> {
    let mut found = pass(det, gray, long_side)?;
    if found.boxes.len() >= 8 {
        let height = median_height(&found.boxes);
        if height < ADAPTIVE_MIN_H {
            let wanted = long_side as f32 * ADAPTIVE_TARGET_H / height.max(1.0);
            let larger = (wanted as usize).min(ADAPTIVE_MAX_SIDE) / INPUT_MULTIPLE * INPUT_MULTIPLE;
            if larger > long_side {
                found = pass(det, gray, larger)?;
            }
        }
    }
    let (w, h, s) = (gray.w as f32, gray.h as f32, found.scale);
    let boxes = found
        .boxes
        .iter()
        .map(|b| {
            [
                (b[0] / s).clamp(0.0, w),
                (b[1] / s).clamp(0.0, h),
                (b[2] / s).clamp(0.0, w),
                (b[3] / s).clamp(0.0, h),
            ]
        })
        .collect();
    let pictures = found
        .picture
        .map(|(logit, width)| pictures(&logit, width, s, gray))
        .unwrap_or_default();
    Ok((boxes, pictures))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_input_is_an_ink_map_padded_to_32() {
        let gray = Gray::new(100, 50, 0);
        let (x, scale) = page_to_input(&gray, 200);
        assert_eq!((x.w, x.h, scale), (224, 128, 2.0));
        assert_eq!((x.d[0], x.d[199], x.d[200]), (1.0, 1.0, 0.0));
    }

    #[test]
    fn a_core_band_decodes_to_its_line() {
        let (w, h) = (10, 6);
        let mut maps = vec![-9.0f32; w * h];
        maps.resize(3 * w * h, 0.0);
        for x in 2..8 {
            maps[2 * w + x] = 9.0;
            maps[w * h + 2 * w + x] = 3.0; // top distance
            maps[2 * w * h + 2 * w + x] = 5.0; // bottom distance
        }
        // Row 2 is y = 5 at stride 2; the line is 8 high, so it grows 1.2 sideways.
        assert_eq!(decode(&maps, w, h), [[2.8, 2.0, 17.2, 10.0]]);
    }
}
