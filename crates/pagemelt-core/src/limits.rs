//! Hard upper bounds on work driven by outside input (PDFs, model output).
//! Exceeding one is a typed error, never a hang or an unbounded allocation.

/// Pages converted per document; later pages are refused with an error.
pub const MAX_PAGES: u32 = 2_000;
/// Longest side of a rendered page in pixels; the DPI is lowered to fit.
pub const MAX_RENDER_SIDE_PX: u32 = 4_000;
/// Row or column span accepted from a table model.
pub const MAX_TABLE_SPAN: u32 = 1_000;
/// Documents waiting in the queue.
pub const MAX_QUEUE: usize = 1_000;
/// Documents a worker converts before it is replaced, so engine leaks cannot grow.
pub const WORKER_DOCUMENTS: u32 = 20;
/// Time one page may take before its worker is killed.
pub const PAGE_TIMEOUT_SECS: u64 = 120;
/// Longest line a worker may print; a dense page is about 50 KB of JSON.
pub const MAX_EVENT_BYTES: usize = 16 * 1024 * 1024;
/// DPI for OCR rendering before the side limit is applied.
pub const OCR_DPI: f32 = 150.0;

/// DPI of the page image shown beside the Markdown.
pub const PREVIEW_DPI: f32 = 110.0;

/// Text lines on one page an OCR engine will arrange: the work grows with their square.
pub const MAX_OCR_LINES: usize = 3_000;

/// Longest side of a thumbnail in pixels: twice its width on screen, for dense displays.
pub const THUMBNAIL_SIDE_PX: u32 = 220;
/// Page images a render worker makes before it is replaced, so engine leaks cannot grow.
pub const WORKER_RENDERS: u32 = 500;

/// The DPI at which the longest side of the page is [`THUMBNAIL_SIDE_PX`].
pub fn thumbnail_dpi(width_pt: f32, height_pt: f32) -> f32 {
    let longest_inches = width_pt.max(height_pt) / 72.0;
    if longest_inches <= 0.0 || !longest_inches.is_finite() {
        return 24.0;
    }
    PREVIEW_DPI.min(THUMBNAIL_SIDE_PX as f32 / longest_inches)
}

/// The DPI to render a page of `width_pt` x `height_pt` at: `target`, lowered so neither
/// side exceeds [`MAX_RENDER_SIDE_PX`].
pub fn render_dpi(width_pt: f32, height_pt: f32, target: f32) -> f32 {
    let longest_inches = width_pt.max(height_pt) / 72.0;
    if longest_inches <= 0.0 || !longest_inches.is_finite() {
        return target;
    }
    target.min(MAX_RENDER_SIDE_PX as f32 / longest_inches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_page_renders_at_full_dpi() {
        assert_eq!(render_dpi(612.0, 792.0, OCR_DPI), OCR_DPI);
    }

    #[test]
    fn huge_page_is_capped_at_the_side_limit() {
        // A 100-inch poster: 4000 px / 100 in = 40 dpi.
        assert_eq!(render_dpi(7_200.0, 3_600.0, OCR_DPI), 40.0);
    }

    #[test]
    fn thumbnails_fit_their_side_limit() {
        // Letter is 11 inches long: 220 px / 11 in = 20 dpi.
        assert_eq!(thumbnail_dpi(612.0, 792.0), 20.0);
        assert_eq!(thumbnail_dpi(0.0, 0.0), 24.0);
    }

    #[test]
    fn broken_sizes_fall_back_to_default() {
        assert_eq!(render_dpi(0.0, 0.0, OCR_DPI), OCR_DPI);
        assert_eq!(render_dpi(f32::NAN, 10.0, OCR_DPI), OCR_DPI);
    }
}
