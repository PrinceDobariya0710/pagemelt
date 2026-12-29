import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { IndraModels } from "./IndraModels";

describe("IndraModels", () => {
  it("shows each model set's licence terms", () => {
    expect(renderToStaticMarkup(<IndraModels engine="Indra" />)).toContain("under $5M");
    expect(renderToStaticMarkup(<IndraModels engine="IndraTiny" />)).toContain("Apache-2.0");
  });

  // Datalab's conditions for offering Indra OCR (docs/PLAN.md, "Datalab's permission").
  it("credits Datalab with a link and says who the licence limits", () => {
    const html = renderToStaticMarkup(<IndraModels engine="Indra" />);
    expect(html).toMatch(/title="https:\/\/www\.datalab\.to"[^>]*>Powered by Datalab</);
    expect(html).toContain("personal use or research only");
    expect(html).toContain("Attachment A");
  });
});
