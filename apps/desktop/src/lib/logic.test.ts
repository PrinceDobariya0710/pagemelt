import { describe, expect, it } from "vitest";
import type { Doc, DocumentSummary } from "../types";
import { applyEdit, blockAtOffset, cropRatio, estimateTokens, firstLine, joinBlocks, nextTarget, pageCells, statusOf } from "./logic";

const block = (markdown: string) => ({ kind: { type: "paragraph" as const }, bbox: null, markdown, confidence: null, engine: "text_layer" as const });
const doc = (checks: [number, number][]): Doc => ({
  id: 1,
  path: "a.pdf",
  pages: [1, 2].map((n) => ({
    number: n,
    width_pt: 612,
    height_pt: 792,
    source: "ocr" as const,
    blocks: [block("a"), block("b"), block("c")],
    checks: checks.filter(([p]) => p === n).map(([, index]) => ({ block: { page: n, index }, reason: "scanned_table" as const })),
  })),
});

describe("estimateTokens", () => {
  it("is characters over four, rounded up", () => {
    expect(estimateTokens("")).toBe(0);
    expect(estimateTokens("abcd")).toBe(1);
    expect(estimateTokens("abcde")).toBe(2);
  });
});

describe("nextTarget", () => {
  it("goes to the first open check, then the next, wrapping round", () => {
    const d = doc([[1, 2], [2, 0]]);
    expect(nextTarget(d, null)).toEqual({ page: 1, index: 2 });
    expect(nextTarget(d, { page: 1, index: 2 })).toEqual({ page: 2, index: 0 });
    expect(nextTarget(d, { page: 2, index: 0 })).toEqual({ page: 1, index: 2 });
  });
  it("jumps from an unflagged block to the next flagged one", () => {
    expect(nextTarget(doc([[2, 1]]), { page: 1, index: 0 })).toEqual({ page: 2, index: 1 });
  });
  it("steps through every block once nothing is left to check", () => {
    const d = doc([]);
    expect(nextTarget(d, { page: 1, index: 2 })).toEqual({ page: 2, index: 0 });
    expect(nextTarget(d, { page: 2, index: 2 })).toEqual({ page: 1, index: 0 });
  });
});

describe("block and line mapping", () => {
  const { text, ranges } = joinBlocks(["# Title", "line one\nline two", "| a |"]);
  it("finds the block under an offset and its first line", () => {
    expect(blockAtOffset(ranges, 3)).toBe(0);
    expect(blockAtOffset(ranges, 7)).toBe(0); // end of the first block
    expect(blockAtOffset(ranges, 8)).toBe(1); // the separator belongs to the next block
    expect(blockAtOffset(ranges, text.length)).toBe(2);
    expect(ranges.map((r) => firstLine(text, r))).toEqual([1, 3, 6]);
  });
  it("maps an edit back to the touched block and shifts the others", () => {
    const edited = text.replace("line one", "line 1.5 one");
    const r = applyEdit(text, ranges, edited);
    expect(r.changed).toEqual([{ index: 1, markdown: "line 1.5 one\nline two" }]);
    expect(joinBlocks(["# Title", "line 1.5 one\nline two", "| a |"]).ranges).toEqual(r.ranges);
  });
  it("reports a change at the very end of the last block", () => {
    const r = applyEdit(text, ranges, text + "x");
    expect(r.changed).toEqual([{ index: 2, markdown: "| a |x" }]);
  });
});

describe("cropRatio", () => {
  it("keeps the page's proportions", () => {
    expect(cropRatio({ x0: 0, y0: 0, x1: 1, y1: 0.5 }, 0.5)).toBe(1);
  });
});

describe("files column", () => {
  const s = (state: DocumentSummary["state"], check_pages: number[] = []): DocumentSummary => ({ id: 1, name: "a.pdf", pages: 3, state, check_pages });
  it("words every state", () => {
    expect(statusOf({ state: "converting", done: 3, total: 12 }).word).toBe("Converting page 4 of 12");
    expect(statusOf({ state: "check", count: 1 }).word).toBe("Check 1 number");
    expect(statusOf({ state: "waiting" }).icon).toBe("waiting");
  });
  it("draws one cell per page", () => {
    expect(pageCells(s({ state: "check", count: 1 }, [1]))).toEqual(["check", "ok", "ok"]);
    expect(pageCells(s({ state: "converting", done: 1, total: 3 }))).toEqual(["ok", "now", "todo"]);
  });
});
