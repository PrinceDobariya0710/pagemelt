import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import Preview from "./Preview";

const html = (md: string) => renderToStaticMarkup(<Preview markdown={md} />);

describe("Preview", () => {
  it("renders table HTML and inline tags", () => {
    const out = html('<table><tr><td colspan="2">a</td></tr></table>\n\n31<sup>st</sup>');
    expect(out).toContain('<td colSpan="2">a</td>');
    expect(out).toContain("<sup>st</sup>");
  });

  it("drops scripts, handlers and images", () => {
    const out = html('<table><tr><td onclick="x()"><script>alert(1)</script><img src="http://a" onerror="x()"></td></tr></table>');
    expect(out).not.toMatch(/script|onclick|onerror|<img/);
  });
});
