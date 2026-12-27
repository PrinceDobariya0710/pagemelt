import { describe, expect, it } from "vitest";
import { dragWidth, keyWidth, paneLayout } from "./panes";

const all = { files: true, page: true, result: true };
const none = { files: 0, page: 0 };

describe("paneLayout", () => {
  it("splits what the files column leaves in half by default", () => {
    expect(paneLayout(1448, none, all).columns).toBe("248px 0 600px 0 minmax(0,1fr)");
    expect(paneLayout(1008, none, all).files.value).toBe(208);
  });

  it("clamps chosen widths to the minimums and the window", () => {
    expect(paneLayout(1200, { files: 10, page: 10 }, all).columns).toBe("180px 0 280px 0 minmax(0,1fr)");
    const wide = paneLayout(1200, { files: 248, page: 5000 }, all);
    expect(wide.page).toEqual({ min: 280, max: 632, value: 632 });
    expect(paneLayout(1200, { files: 5000, page: 0 }, all).files.value).toBe(480);
  });

  it("shares a window too narrow for both minimums", () => {
    const { files, page } = paneLayout(721, { files: 400, page: 400 }, all);
    expect(files.value).toBe(180);
    expect(page.value).toBe(252);
  });

  it("gives a hidden pane a rail and the other the rest", () => {
    expect(paneLayout(1200, none, { ...all, page: false }).columns).toBe("248px 0 32px 0 minmax(0,1fr)");
    expect(paneLayout(1200, none, { ...all, result: false }).columns).toBe("248px 0 minmax(0,1fr) 0 32px");
    expect(paneLayout(1200, none, { ...all, files: false }).columns).toBe("49px 0 576px 0 minmax(0,1fr)");
  });
});

describe("splitter input", () => {
  const range = { value: 300, min: 280, max: 500 };

  it("steps by 16, or 64 with Shift, and jumps to the ends", () => {
    expect(keyWidth("ArrowRight", false, range)).toBe(316);
    expect(keyWidth("ArrowRight", true, range)).toBe(364);
    expect(keyWidth("ArrowLeft", true, range)).toBe(280);
    expect(keyWidth("Home", false, range)).toBe(280);
    expect(keyWidth("End", false, range)).toBe(500);
    expect(keyWidth("a", false, range)).toBeNull();
  });

  it("keeps a drag inside the range", () => {
    expect(dragWidth(300, 40.6, range)).toBe(341);
    expect(dragWidth(300, 900, range)).toBe(500);
  });
});
