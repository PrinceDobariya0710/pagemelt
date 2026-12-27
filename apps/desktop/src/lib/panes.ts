/** Widths of the review screen's panes, in CSS pixels. */

export const FILES_MIN = 180;
export const FILES_MAX = 480;
export const PAGE_MIN = 280;
export const RESULT_MIN = 320;
/** The closed files column, and the rail left by a hidden page or result. */
export const FILES_RAIL = 49;
export const RAIL = 32;
/** At this width or less one pane shows at a time; matches the container query. */
export const ONE_PANE = 720;

/** A width the user chose; 0 means the default. */
export interface Widths {
  files: number;
  page: number;
}

/** Which panes are open. Page and result are never both closed. */
export interface Shown {
  files: boolean;
  page: boolean;
  result: boolean;
}

export interface Range {
  value: number;
  min: number;
  max: number;
}

const clamp = (n: number, min: number, max: number) => Math.round(Math.min(max, Math.max(min, n)));

/** Fits the chosen widths into the window without forgetting them. */
export function paneLayout(width: number, want: Widths, shown: Shown) {
  const others = (shown.page ? PAGE_MIN : RAIL) + (shown.result ? RESULT_MIN : RAIL);
  const filesMax = Math.max(FILES_MIN, Math.min(FILES_MAX, width - others));
  const files: Range = { min: FILES_MIN, max: filesMax, value: shown.files ? clamp(want.files || (width <= 1100 ? 208 : 248), FILES_MIN, filesMax) : FILES_RAIL };
  const rest = width - files.value;
  // Too narrow for both minimums: the two share what there is in the same proportion.
  const min = Math.min(PAGE_MIN, Math.floor((rest * PAGE_MIN) / (PAGE_MIN + RESULT_MIN)));
  const max = Math.max(min, rest - RESULT_MIN);
  const page: Range = { min, max, value: clamp(want.page || rest / 2, min, max) };
  const middle = !shown.result ? "minmax(0,1fr)" : shown.page ? `${page.value}px` : `${RAIL}px`;
  const end = shown.result ? "minmax(0,1fr)" : `${RAIL}px`;
  return { files, page, columns: `${files.value}px 0 ${middle} 0 ${end}` };
}

/** The width a key press on a splitter asks for, or null for other keys. */
export function keyWidth(key: string, shift: boolean, { value, min, max }: Range): number | null {
  const step = shift ? 64 : 16;
  if (key === "ArrowLeft") return clamp(value - step, min, max);
  if (key === "ArrowRight") return clamp(value + step, min, max);
  if (key === "Home") return min;
  if (key === "End") return max;
  return null;
}

/** The width a drag of `dx` pixels from `start` asks for. */
export const dragWidth = (start: number, dx: number, { min, max }: Range) => clamp(start + dx, min, max);
