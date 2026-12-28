import { describe, expect, it } from "vitest";
import type { Doc, DocumentSummary } from "../types";
import { shortCount, tokenSavings, applyEdit, blockAtOffset, blockKey, checkPosition, conversionSummary, formatElapsed, openChecks, placesWith, cropRatio, documentMarkdown, estimateTokens, firstLine, joinBlocks, jumpTarget, stepTarget, pageCells, serialQueue, statusOf } from "./logic";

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

describe("stepTarget", () => {
  it("goes to the first open check, then the next, wrapping round", () => {
    const d = doc([[1, 2], [2, 0]]);
    expect(stepTarget(d, null, 1)).toEqual({ page: 1, index: 2 });
    expect(stepTarget(d, { page: 1, index: 2 }, 1)).toEqual({ page: 2, index: 0 });
    expect(stepTarget(d, { page: 2, index: 0 }, 1)).toEqual({ page: 1, index: 2 });
  });
  it("jumps from an unflagged block to the next flagged one", () => {
    expect(stepTarget(doc([[2, 1]]), { page: 1, index: 0 }, 1)).toEqual({ page: 2, index: 1 });
  });
  it("steps through every block once nothing is left to check", () => {
    const d = doc([]);
    expect(stepTarget(d, { page: 1, index: 2 }, 1)).toEqual({ page: 2, index: 0 });
    expect(stepTarget(d, { page: 2, index: 2 }, 1)).toEqual({ page: 1, index: 0 });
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
  const s = (state: DocumentSummary["state"], check_pages: number[] = []): DocumentSummary => ({ id: 1, name: "a.pdf", folder: 0, pages: 3, state, check_pages, engine: "Auto", edited: false, elapsed_ms: null, failed_pages: 0 });
  it("words every state", () => {
    expect(statusOf({ state: "converting", done: 3, total: 12 }).word).toBe("Converting page 4 of 12");
    expect(statusOf({ state: "check", count: 1 }).word).toBe("Check 1 place");
    expect(statusOf({ state: "waiting" }).icon).toBe("waiting");
  });
  it("draws one cell per page", () => {
    expect(pageCells(s({ state: "check", count: 1 }, [1]))).toEqual(["check", "ok", "ok"]);
    expect(pageCells(s({ state: "converting", done: 1, total: 3 }))).toEqual(["ok", "now", "todo"]);
  });
});

describe("page navigation", () => {
  it("clamps a typed page number and skips missing pages", () => {
    const pages = [1, 2, 4, 5];
    expect(jumpTarget(pages, "0")).toBe(1);
    expect(jumpTarget(pages, " 99 ")).toBe(5);
    expect(jumpTarget(pages, "4")).toBe(4);
    expect(jumpTarget(pages, "3")).toBe(2);
    expect(jumpTarget(pages, "two")).toBeNull();
    expect(jumpTarget(pages, "")).toBeNull();
    expect(jumpTarget([], "1")).toBeNull();
  });

  it("runs queued tasks one at a time and drops cancelled ones", async () => {
    const enqueue = serialQueue();
    const ran: number[] = [];
    let release = () => {};
    enqueue(() => new Promise<void>((done) => ((release = done), ran.push(1))));
    const cancel = enqueue(async () => void ran.push(2));
    enqueue(async () => {
      throw new Error("a failed render");
    });
    enqueue(async () => void ran.push(3));
    expect(ran).toEqual([1]);
    cancel();
    release();
    await new Promise((r) => setTimeout(r));
    expect(ran).toEqual([1, 3]);
  });
});

describe("documentMarkdown", () => {
  it("marks where every page starts and ends, like core's export", () => {
    const page = (number: number, md: string[]) => ({ number, width_pt: 612, height_pt: 792, source: "TextLayer", checks: [], blocks: md.map((markdown) => ({ kind: { kind: "Paragraph" }, bbox: null, markdown, confidence: null, engine: { kind: "TextLayer" } })) });
    const doc = { id: 1, path: "a.pdf", pages: [page(1, ["# Title", "  ", "3,500"]), page(2, ["End.\n"])] } as unknown as Doc;
    expect(documentMarkdown(doc, { [blockKey({ page: 1, index: 2 })]: "13,500" })).toBe(
      "*Page 1 of 2*\n\n# Title\n\n13,500\n\n*End of page 1 of 2*\n\n---\n\n*Page 2 of 2*\n\nEnd.\n\n*End of page 2 of 2*\n",
    );
  });
});

describe("review order", () => {
  const d = doc([[1, 1], [2, 0], [2, 2]]);

  it("steps back as well as forward, wrapping round", () => {
    expect(stepTarget(d, null, -1)).toEqual({ page: 2, index: 2 });
    expect(stepTarget(d, { page: 2, index: 0 }, -1)).toEqual({ page: 1, index: 1 });
    expect(stepTarget(d, { page: 1, index: 1 }, -1)).toEqual({ page: 2, index: 2 });
  });

  it("starts from the shown page when nothing on it is selected", () => {
    expect(stepTarget(d, { page: 2, index: -1 }, 1)).toEqual({ page: 2, index: 0 });
    expect(stepTarget(d, { page: 2, index: -1 }, -1)).toEqual({ page: 1, index: 1 });
  });

  it("counts a block with two reasons once, so it cannot trap Next", () => {
    const twice = doc([[1, 1], [1, 1], [2, 0]]);
    expect(openChecks(twice)).toHaveLength(2);
    expect(stepTarget(twice, { page: 1, index: 1 }, 1)).toEqual({ page: 2, index: 0 });
  });

  it("counts the places with one reason", () => {
    expect(placesWith(doc([[1, 1], [1, 1], [2, 0]]), "scanned_table")).toBe(2);
    expect(placesWith(doc([[1, 1]]), "currency_glyph")).toBe(0);
  });

  it("says where a check is among the open ones", () => {
    expect(checkPosition(d, { page: 2, index: 0 })).toEqual({ at: 2, total: 3 });
    expect(checkPosition(d, { page: 2, index: 1 })).toEqual({ at: 0, total: 3 });
  });
});

describe("conversion summary", () => {
  it("counts pages by where their text came from", () => {
    const d = doc([[1, 1]]);
    d.pages[1]!.source = "text_layer";
    d.pages[0]!.blocks[0]!.engine = { ocr: { name: "PP-OCR" } };
    expect(conversionSummary(d)).toEqual({ processed: 2, textLayer: 1, ocr: 1, models: ["PP-OCR"], toCheck: 1 });
  });

  it("formats the time", () => {
    expect([null, 840, 42_400, 185_000].map(formatElapsed)).toEqual(["Not recorded", "0.8 s", "42 s", "3 min 05 s"]);
  });
});

describe("tokenSavings", () => {
  it("adds a page image per page to the PDF estimate", () => {
    expect(tokenSavings(50_000, 56)).toEqual({ markdown: 50_000, pdf: 134_000, percent: 63 });
    expect(tokenSavings(0, 0).percent).toBe(0);
    expect(shortCount(49_974)).toBe("50k");
    expect(shortCount(820)).toBe("820");
  });
});
