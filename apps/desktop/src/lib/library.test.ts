import { describe, expect, it } from "vitest";
import type { DocumentSummary } from "../types";
import { cssPoint, inFolder, listStep, openDocument } from "./library";

const doc = (id: number, folder: number): DocumentSummary => ({ id, folder, name: `${id}.pdf`, pages: 1, state: { state: "ready" }, check_pages: [], engine: "Auto", edited: false, elapsed_ms: null, failed_pages: 0 });

describe("library lists", () => {
  const all = [doc(1, 0), doc(2, 5), doc(3, 5)];

  it("shows only the folder's documents", () => {
    expect(inFolder(all, 5).map((s) => s.id)).toEqual([2, 3]);
    expect(inFolder(all, 9)).toEqual([]);
  });

  it("keeps the picked document open, else takes the folder's first", () => {
    expect(openDocument(all, 1, 5)?.id).toBe(1);
    expect(openDocument(all, null, 5)?.id).toBe(2);
    expect(openDocument(all, 99, 9)?.id).toBe(1);
    expect(openDocument([], 1, 0)).toBeUndefined();
  });

  it("moves focus without leaving the list", () => {
    expect(listStep("ArrowDown", 2, 3)).toBe(2);
    expect(listStep("ArrowUp", 0, 3)).toBe(0);
    expect(listStep("End", 0, 3)).toBe(2);
    expect(listStep("Home", 2, 3)).toBe(0);
    expect(listStep("Enter", 0, 3)).toBeNull();
    expect(listStep("ArrowDown", 0, 0)).toBeNull();
  });

  it("scales drop positions on Windows only", () => {
    expect(cssPoint({ x: 300, y: 150 }, "Windows NT", 1.5)).toEqual({ x: 200, y: 100 });
    expect(cssPoint({ x: 300, y: 150 }, "Macintosh", 2)).toEqual({ x: 300, y: 150 });
  });
});
