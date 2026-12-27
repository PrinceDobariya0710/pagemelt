import { describe, expect, it } from "vitest";
import { webUrl } from "./links";

describe("webUrl", () => {
  it("accepts http and https, normalised", () => {
    expect(webUrl("https://example.com/a b")).toBe("https://example.com/a%20b");
    expect(webUrl("HTTP://example.com")).toBe("http://example.com/");
  });
  it("rejects every other scheme and relative paths", () => {
    for (const href of ["javascript:alert(1)", "file:///etc/passwd", "tauri://localhost", "mailto:a@b.c", "data:text/html,x", "page.html", "#top", "", undefined]) {
      expect(webUrl(href)).toBeNull();
    }
  });
});
