import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { IndraModels } from "./IndraModels";

describe("IndraModels", () => {
  it("shows each model set's licence terms", () => {
    expect(renderToStaticMarkup(<IndraModels engine="Indra" />)).toContain("under $5M");
    expect(renderToStaticMarkup(<IndraModels engine="IndraTiny" />)).toContain("Apache-2.0");
  });
});
