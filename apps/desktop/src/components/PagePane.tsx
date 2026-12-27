import { boxStyle } from "../lib/logic";
import type { BlockKind, Page } from "../types";

const TAG: Record<BlockKind["type"], string> = {
  heading: "Heading",
  paragraph: "Text",
  list_item: "Text",
  table: "Table",
  figure: "Figure",
  caption: "Text",
  formula: "Formula",
  page_header: "Header",
  page_footer: "Footer",
};

interface Props {
  page: Page;
  imageUrl: string | null;
  selected: number | null;
  layout: boolean;
  onLayout: (on: boolean) => void;
  onSelect: (index: number) => void;
  onPrev?: () => void;
  onNext?: () => void;
}

/** The original page, with a box over each block. Hover or click selects its Markdown. */
export function PagePane({ page, imageUrl, selected, layout, onLayout, onSelect, onPrev, onNext }: Props) {
  const flagged = new Set(page.checks.map((c) => c.block.index));
  return (
    <section className="pane page" aria-label="Original page">
      <div className="sheet-bar">
        <span role="group" aria-label="Page" style={{ display: "flex", gap: 4 }}>
          <button type="button" className="outline" onClick={onPrev} disabled={!onPrev} aria-label="Previous page" title="Previous page (Left, Page Up)">&#8249;</button>
          <button type="button" className="outline" onClick={onNext} disabled={!onNext} aria-label="Next page" title="Next page (Right, Page Down)">&#8250;</button>
        </span>
        <button type="button" className="outline" onClick={() => onLayout(!layout)} aria-pressed={layout}>Show layout</button>
      </div>
      <div className={`sheet${layout ? " layout" : ""}`} style={{ aspectRatio: `${page.width_pt} / ${page.height_pt}` }}>
        {imageUrl ? <img src={imageUrl} alt={`Page ${page.number} as scanned`} draggable={false} /> : null}
        {page.blocks.map((b, index) =>
          b.bbox ? (
            <button
              key={index}
              type="button"
              className={`box${selected === index ? " sel" : ""}${flagged.has(index) ? " flag" : ""}`}
              data-type={TAG[b.kind.type]}
              aria-pressed={selected === index}
              aria-label={`${TAG[b.kind.type]}${flagged.has(index) ? ", to check" : ""}`}
              onClick={() => onSelect(index)}
              onMouseEnter={() => onSelect(index)}
              style={boxStyle(b.bbox)}
            />
          ) : null,
        )}
      </div>
    </section>
  );
}
