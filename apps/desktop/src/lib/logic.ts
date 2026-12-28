// Pure UI logic: no React, no Tauri. Kept here so it can be tested without a window.
import type { BBox, Block, BlockId, CheckReason, Doc, DocumentSummary, EngineChoice, JobState, Page } from "../types";

export const blockKey = (id: BlockId): string => `${id.page}:${id.index}`;
export const sameBlock = (a: BlockId | null, b: BlockId | null): boolean =>
  a !== null && b !== null && a.page === b.page && a.index === b.index;

/** "About N tokens": a rough estimate, four characters to a token. */
export const estimateTokens = (text: string): number => Math.ceil(text.length / 4);

/**
 * Tokens a model charges for one PDF page's image, on top of its text: Claude's PDF
 * support quotes 1,500 to 3,000 per page. The low end, so savings are not overstated.
 */
export const PDF_PAGE_TOKENS = 1500;

/** The same document as Markdown and, estimated, as a PDF given to a model. */
export function tokenSavings(markdown: number, pages: number): { markdown: number; pdf: number; percent: number } {
  const pdf = markdown + pages * PDF_PAGE_TOKENS;
  return { markdown, pdf, percent: pdf > 0 ? Math.round((1 - markdown / pdf) * 100) : 0 };
}

/** 49974 as "50k", 820 as "820". */
export const shortCount = (n: number): string => (n >= 1000 ? `${Math.round(n / 1000)}k` : String(n));

/** Markdown of a block with the user's unsaved edits applied. */
export type Edits = Readonly<Record<string, string>>;
export const blockText = (block: Block, id: BlockId, edits: Edits): string => edits[blockKey(id)] ?? block.markdown;

export const pageTexts = (page: Page, edits: Edits): string[] =>
  page.blocks.map((b, index) => blockText(b, { page: page.number, index }, edits));

/** The last converted page: the T of "Page N of T". */
export const pageTotal = (doc: Doc): number => doc.pages.reduce((most, p) => Math.max(most, p.number), 0);

/**
 * One page between `*Page N of T*` and `*End of page N of T*`, so a model reading the
 * whole document knows where each page starts and ends. Same format as core's
 * `to_markdown`, which writes exports.
 */
export const pageMarkdown = (number: number, total: number, texts: readonly string[]): string =>
  [`*Page ${number} of ${total}*`, ...texts.filter((t) => t.trim() !== "").map((t) => t.trimEnd()), `*End of page ${number} of ${total}*`].join("\n\n");

export const documentMarkdown = (doc: Doc, edits: Edits): string => {
  const total = pageTotal(doc);
  const out = doc.pages.map((p) => pageMarkdown(p.number, total, pageTexts(p, edits))).join("\n\n---\n\n");
  return out ? `${out}\n` : "";
};

/** Blocks with an open check, in reading order. A block with two reasons is one stop. */
export const openChecks = (doc: Doc): BlockId[] =>
  [...new Map(doc.pages.flatMap((p) => p.checks.map((c) => [blockKey(c.block), c.block] as const))).values()].sort(byPosition);

const byPosition = (a: BlockId, b: BlockId): number => a.page - b.page || a.index - b.index;

/**
 * Where "Next to check" (`by` 1) and "Previous check" (-1) go from `current`, wrapping
 * round. With nothing left to check they step through every block instead.
 */
export function stepTarget(doc: Doc, current: BlockId | null, by: 1 | -1): BlockId | null {
  const flagged = openChecks(doc);
  const all = flagged.length > 0 ? flagged : doc.pages.flatMap((p) => p.blocks.map((_, index) => ({ page: p.number, index })));
  const found =
    by === 1
      ? all.find((b) => !current || byPosition(b, current) > 0)
      : [...all].reverse().find((b) => !current || byPosition(b, current) < 0);
  return found ?? all.at(by === 1 ? 0 : -1) ?? null;
}

/** "3 of 6": where `current` is among the open checks; `at` is 0 when it is not one of them. */
export function checkPosition(doc: Doc, current: BlockId | null): { at: number; total: number } {
  const open = openChecks(doc);
  return { at: open.findIndex((b) => sameBlock(b, current)) + 1, total: open.length };
}

/** Places with an open check for this reason. */
export const placesWith = (doc: Doc, reason: CheckReason): number =>
  new Set(doc.pages.flatMap((p) => p.checks.filter((c) => c.reason === reason).map((c) => blockKey(c.block)))).size;

// ---- Conversion summary -----------------------------------------------------------------

/** What the summary counts from the converted pages. */
export function conversionSummary(doc: Doc) {
  const ocr = doc.pages.filter((p) => p.source === "ocr").length;
  const models = doc.pages.flatMap((p) => p.blocks.flatMap((b) => (typeof b.engine === "object" ? [b.engine.ocr.name] : [])));
  return { processed: doc.pages.length, textLayer: doc.pages.length - ocr, ocr, models: [...new Set(models)], toCheck: openChecks(doc).length };
}

export function formatElapsed(ms: number | null): string {
  if (ms === null) return "Not recorded";
  if (ms < 10_000) return `${(ms / 1000).toFixed(1)} s`;
  const seconds = Math.round(ms / 1000);
  return seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, "0")} s`;
}

// ---- Markdown view: one string per page, blocks separated by a blank line -------------

export interface BlockRange {
  from: number;
  to: number;
}

const SEPARATOR = "\n\n";

export function joinBlocks(texts: readonly string[]): { text: string; ranges: BlockRange[] } {
  const ranges: BlockRange[] = [];
  let at = 0;
  for (const t of texts) {
    ranges.push({ from: at, to: at + t.length });
    at += t.length + SEPARATOR.length;
  }
  return { text: texts.join(SEPARATOR), ranges };
}

/** The block under an offset; between two blocks it is the one that follows. */
export function blockAtOffset(ranges: readonly BlockRange[], offset: number): number {
  const i = ranges.findIndex((r) => offset <= r.to);
  return i === -1 ? Math.max(0, ranges.length - 1) : i;
}

/** 1-based first line of a block, for the "block to line" mapping. */
export const firstLine = (text: string, range: BlockRange): number => text.slice(0, range.from).split("\n").length;

/**
 * Maps an edit of the joined text back to the blocks it touched.
 * shortcut: a change that spans a separator re-slices both neighbours by position,
 * so deleting the blank line between two blocks glues them; fine until blocks can merge.
 */
export function applyEdit(
  oldText: string,
  ranges: readonly BlockRange[],
  newText: string,
): { ranges: BlockRange[]; changed: { index: number; markdown: string }[] } {
  let prefix = 0;
  const maxPrefix = Math.min(oldText.length, newText.length);
  while (prefix < maxPrefix && oldText[prefix] === newText[prefix]) prefix++;
  let suffix = 0;
  const maxSuffix = maxPrefix - prefix;
  while (suffix < maxSuffix && oldText[oldText.length - 1 - suffix] === newText[newText.length - 1 - suffix]) suffix++;
  const oldEnd = oldText.length - suffix;
  const newEnd = newText.length - suffix;
  const delta = newText.length - oldText.length;

  const changed: { index: number; markdown: string }[] = [];
  const next = ranges.map((r, index) => {
    if (r.from > oldEnd) return { from: r.from + delta, to: r.to + delta };
    if (r.to < prefix) return r;
    const range = { from: Math.min(r.from, prefix), to: r.to >= oldEnd ? r.to + delta : newEnd };
    changed.push({ index, markdown: newText.slice(range.from, range.to) });
    return range;
  });
  return { ranges: next, changed };
}

// ---- Page image -----------------------------------------------------------------------

const pct = (n: number | null): number => (n ?? 0) * 100;

/** Absolute placement of a block box over the page image. */
export const boxStyle = (b: BBox) => ({
  left: `${pct(b.x0)}%`,
  top: `${pct(b.y0)}%`,
  width: `${pct(b.x1) - pct(b.x0)}%`,
  height: `${pct(b.y1) - pct(b.y0)}%`,
});

/** Background settings that show only `b` of a page image, filling its container. */
export function cropStyle(b: BBox, url: string) {
  const w = Math.max(0.001, (b.x1 ?? 0) - (b.x0 ?? 0));
  const h = Math.max(0.001, (b.y1 ?? 0) - (b.y0 ?? 0));
  const px = w === 1 ? 0 : ((b.x0 ?? 0) / (1 - w)) * 100;
  const py = h === 1 ? 0 : ((b.y0 ?? 0) / (1 - h)) * 100;
  return {
    backgroundImage: `url("${url}")`,
    backgroundSize: `${100 / w}% ${100 / h}%`,
    backgroundPosition: `${px}% ${py}%`,
  };
}

/** Width over height of the cropped region, in real page proportions. */
export const cropRatio = (b: BBox, pageRatio: number): number =>
  (((b.x1 ?? 0) - (b.x0 ?? 0)) / Math.max(0.001, (b.y1 ?? 0) - (b.y0 ?? 0))) * pageRatio;

// ---- Files column -----------------------------------------------------------------------

export type CellKind = "todo" | "ok" | "now" | "check" | "bad";

export function pageCells(s: DocumentSummary): CellKind[] {
  return Array.from({ length: s.pages }, (_, i): CellKind => {
    const page = i + 1;
    switch (s.state.state) {
      case "waiting":
        return "todo";
      case "converting":
        return page <= s.state.done ? "ok" : page === s.state.done + 1 ? "now" : "todo";
      case "check":
        return s.check_pages.includes(page) ? "check" : "ok";
      case "ready":
        return "ok";
      case "failed":
        return s.state.page === null ? "bad" : page < s.state.page ? "ok" : page === s.state.page ? "bad" : "todo";
    }
  });
}

export type StatusIcon = "waiting" | "converting" | "check" | "ready" | "failed";

/** Word and icon for a state, so colour is never the only cue. */
export function statusOf(state: JobState): { word: string; icon: StatusIcon } {
  switch (state.state) {
    case "waiting":
      return { word: "Waiting", icon: "waiting" };
    case "converting":
      return { word: `Converting page ${Math.min(state.done + 1, state.total)} of ${state.total}`, icon: "converting" };
    case "check":
      return { word: `Check ${state.count} ${state.count === 1 ? "place" : "places"}`, icon: "check" };
    case "ready":
      return { word: "Ready", icon: "ready" };
    case "failed":
      return { word: state.page === null ? "Failed" : `Failed on page ${state.page}`, icon: "failed" };
  }
}

export const pageOf = (doc: Doc, n: number): Page | undefined => doc.pages.find((p) => p.number === n);

// ---- Page navigation ------------------------------------------------------------------

/**
 * The page a typed number leads to: clamped to the pages there are, and a page missing
 * from the list (it failed or is not converted yet) goes to the nearest one.
 * Null when the text is not a whole number or there are no pages.
 */
export function jumpTarget(numbers: readonly number[], input: string): number | null {
  if (!/^\s*\d+\s*$/.test(input)) return null;
  const wanted = Number(input);
  let best: number | null = null;
  for (const n of numbers) if (best === null || Math.abs(n - wanted) < Math.abs(best - wanted)) best = n;
  return best;
}

/**
 * Runs tasks one at a time, so a fast scroll cannot pile up page renders.
 * The returned function drops a task that has not started yet.
 */
export function serialQueue() {
  const waiting: (() => Promise<unknown>)[] = [];
  let busy = false;
  const run = async () => {
    if (busy) return;
    busy = true;
    for (let task = waiting.shift(); task; task = waiting.shift()) await task().catch(() => {});
    busy = false;
  };
  return (task: () => Promise<unknown>) => {
    waiting.push(task);
    void run();
    return () => {
      const at = waiting.indexOf(task);
      if (at >= 0) waiting.splice(at, 1);
    };
  };
}

// ---- Engines --------------------------------------------------------------------------

export const ENGINES: [EngineChoice, string][] = [
  ["Auto", "Auto"],
  ["TextLayerOnly", "Text layer only"],
  ["OcrEveryPage", "OCR every page"],
  ["Indra", "Indra OCR (multilingual)"],
  ["IndraTiny", "Indra Tiny (Latin)"],
];

export const engineLabel = (engine: EngineChoice): string => ENGINES.find(([v]) => v === engine)?.[1] ?? engine;
