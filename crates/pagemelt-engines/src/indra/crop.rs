//! Line crops for the recognizers (`indra_ocr/rec_preproc.py`, Apache-2.0).

use super::detect::Rect;
use super::img::{FImg, Gray, Interp};

const PAD_Y: f64 = 0.2;
pub(super) const PAD_X: f64 = 0.3;
const WIDTH_MULTIPLE: usize = 8;
const MIN_BATCH_WIDTH: usize = 32;
const MAX_CROP_WIDTH: usize = 4096;

/// numpy's linear percentiles of 8-bit pixels, from their histogram.
pub(super) fn percentiles<const N: usize>(histogram: &[usize; 256], at: [f64; N]) -> [f64; N] {
    let n: usize = histogram.iter().sum();
    let value = |rank: usize| {
        let mut seen = 0;
        let found = histogram.iter().position(|&c| {
            seen += c;
            seen > rank
        });
        found.unwrap_or(255) as f64
    };
    at.map(|q| {
        let x = q * n.saturating_sub(1) as f64;
        let i = x.floor();
        let g = x - i;
        let low = value(i as usize);
        let high = value((i as usize + 1).min(n.saturating_sub(1)));
        let d = high - low;
        if g >= 0.5 {
            high - d * (1.0 - g)
        } else {
            low + d * g
        }
    })
}

/// Light text on a dark ground: the recognizers read it inverted.
pub(super) fn is_dark_line(gray: &Gray, b: &Rect) -> bool {
    let x0 = b[0].max(0.0) as usize;
    let y0 = b[1].max(0.0) as usize;
    let x1 = ((b[2] as isize + 1).max(0) as usize).min(gray.w);
    let y1 = ((b[3] as isize + 1).max(0) as usize).min(gray.h);
    if x0 >= x1 || y0 >= y1 {
        return false;
    }
    let mut histogram = [0; 256];
    for y in y0..y1 {
        for &v in &gray.row(y)[x0..x1] {
            histogram[usize::from(v)] += 1;
        }
    }
    let [low, median, high] = percentiles(&histogram, [0.02, 0.5, 0.98]);
    high - median > 2.0 * (median - low) + 8.0
}

/// One line as an ink map `window * height` high. A tall window keeps the text
/// scale and adds the page above and below the line.
pub(super) fn crop_line(gray: &Gray, b: &Rect, height: usize, window: usize, dark: bool) -> FImg {
    let pad_y = (window as f64 * (1.0 + 2.0 * PAD_Y) - 1.0) / 2.0;
    let height = height * window;
    let [x0, y0, x1, y1] = b.map(f64::from);
    let h = (y1 - y0).max(1.0);
    let ix0 = (x0 - PAD_X * h).floor() as isize;
    let iy0 = (y0 - pad_y * h).floor() as isize;
    let ix1 = (x1 + PAD_X * h).ceil() as isize;
    let iy1 = (y1 + pad_y * h).ceil() as isize;
    let (cw, ch) = ((ix1 - ix0).max(1) as usize, (iy1 - iy0).max(1) as usize);
    let mut crop = Gray::new(cw, ch, if dark { 0 } else { 255 });
    let (sx0, sy0) = (ix0.max(0), iy0.max(0));
    let (sx1, sy1) = (ix1.min(gray.w as isize), iy1.min(gray.h as isize));
    if sx1 > sx0 && sy1 > sy0 {
        let run = (sx1 - sx0) as usize;
        for y in sy0..sy1 {
            let at = (y - iy0) as usize * cw + (sx0 - ix0) as usize;
            crop.d[at..at + run].copy_from_slice(&gray.row(y as usize)[sx0 as usize..sx1 as usize]);
        }
    }
    let width = ((cw as f64 * height as f64 / ch as f64).round_ties_even() as usize)
        .clamp(WIDTH_MULTIPLE, MAX_CROP_WIDTH);
    let interp = if ch > height {
        Interp::Area
    } else {
        Interp::Linear
    };
    let small = crop.resize(width, height, interp);
    let d = small
        .d
        .iter()
        .map(|&v| {
            let v = f32::from(v) / 255.0;
            if dark { v } else { 1.0 - v }
        })
        .collect();
    FImg {
        w: width,
        h: height,
        d,
    }
}

/// Lines right-padded to one width: the batch `[B, 1, H, W]`, its width, and the true widths.
pub(super) fn pad_batch(lines: &[&FImg]) -> (Vec<f32>, usize, usize, Vec<i64>) {
    let h = lines.first().map_or(0, |l| l.h);
    let widest = lines.iter().map(|l| l.w).max().unwrap_or(0);
    let w = widest.max(MIN_BATCH_WIDTH).next_multiple_of(WIDTH_MULTIPLE);
    let mut batch = vec![0.0; lines.len() * h * w];
    for (i, line) in lines.iter().enumerate() {
        for y in 0..h {
            let at = (i * h + y) * w;
            batch[at..at + line.w].copy_from_slice(&line.d[y * line.w..(y + 1) * line.w]);
        }
    }
    (batch, h, w, lines.iter().map(|l| l.w as i64).collect())
}

/// Line indices grouped into batches of similar width, narrowest first.
pub(super) fn width_batches(widths: &[usize]) -> Vec<Vec<usize>> {
    const MAX_BATCH: usize = 64;
    const MAX_RATIO: f64 = 1.3;
    const FLOOR: usize = 64;
    const MAX_AREA: usize = 64 * 640;
    let mut order: Vec<usize> = (0..widths.len()).collect();
    order.sort_by_key(|&i| widths[i]);
    let mut batches: Vec<Vec<usize>> = Vec::new();
    for i in order {
        let width = widths[i].max(FLOOR);
        match batches.last_mut() {
            Some(batch)
                if batch.len() < MAX_BATCH
                    && width as f64 <= MAX_RATIO * widths[batch[0]].max(FLOOR) as f64
                    && (batch.len() + 1) * width <= MAX_AREA =>
            {
                batch.push(i)
            }
            _ => batches.push(vec![i]),
        }
    }
    batches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_padded_scaled_and_inked() {
        let mut page = Gray::new(100, 40, 255);
        for y in 10..20 {
            page.d[y * 100 + 10..y * 100 + 50].fill(0);
        }
        let b = [10.0, 10.0, 50.0, 20.0];
        assert!(!is_dark_line(&page, &[0.0, 0.0, 100.0, 40.0]));
        // 46 x 14 px with its margins, scaled to 28 high.
        let line = crop_line(&page, &b, 28, 1, false);
        assert_eq!((line.w, line.h), (92, 28));
        assert_eq!((line.d[0], line.d[14 * 92 + 46]), (0.0, 1.0));
        assert_eq!(crop_line(&page, &b, 28, 3, false).h, 84);
    }

    #[test]
    fn batches_keep_similar_widths_together() {
        assert_eq!(
            width_batches(&[500, 20, 40, 90]),
            [vec![1, 2], vec![3], vec![0]]
        );
        let line = FImg {
            w: 10,
            h: 2,
            d: vec![1.0; 20],
        };
        let (batch, h, w, widths) = pad_batch(&[&line]);
        assert_eq!((batch.len(), h, w, widths), (64, 2, 32, vec![10]));
    }
}
