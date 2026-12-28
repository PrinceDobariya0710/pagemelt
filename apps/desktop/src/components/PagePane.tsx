import { useEffect, useRef, type ReactNode } from "react";
import { boxStyle } from "../lib/logic";
import type { BlockKind, Page } from "../types";
import { ChevronIcon } from "./Icons";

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
  /** Pages in the PDF, converted or not. */
  pageCount: number;
  imageUrl: string | null;
  selected: number | null;
  layout: boolean;
  /** Counts jumps to a check; each one scrolls the selected box into view. */
  reveal: number;
  onLayout: (on: boolean) => void;
  onSelect: (index: number) => void;
  onPrev?: () => void;
  onNext?: () => void;
  /** Takes what was typed; returns the page now shown. */
  onJump: (input: string) => number;
  thumbs: boolean;
  onThumbs: (on: boolean) => void;
  thumbnails: ReactNode;
  onHide: () => void;
}

/** The original page, with a box over each block. Hover or click selects its Markdown. */
export function PagePane({ page, pageCount, imageUrl, selected, layout, reveal, onLayout, onSelect, onPrev, onNext, onJump, thumbs, onThumbs, thumbnails, onHide }: Props) {
  // Set through the ref, not by remounting, so the field keeps focus after a jump.
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (field.current) field.current.value = String(page.number);
  }, [page.number]);
  const scroll = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const area = scroll.current;
    const box = area?.querySelector(".box.sel");
    if (!area || !box || reveal === 0) return;
    // Only this scroller moves; scrollIntoView would also shift the panes around it.
    const at = box.getBoundingClientRect();
    const view = area.getBoundingClientRect();
    area.scrollTop += at.top - view.top - Math.max(16, (view.height - at.height) / 2);
  }, [reveal]);
  const flagged = new Set(page.checks.map((c) => c.block.index));
  return (
    <section id="page-pane" className="pane page" aria-label="Original page">
      <div className="page-bar" role="toolbar" aria-label="Page">
        <button type="button" className="outline" onClick={onPrev} disabled={!onPrev} aria-keyshortcuts="ArrowLeft PageUp Home" title="Previous page (Left, Page Up; Home for the first)">&#8249; Prev</button>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            const input = field.current;
            if (!input) return;
            input.value = String(onJump(input.value));
            input.select();
          }}
        >
          <label>
            Page{" "}
            <input ref={field} type="text" inputMode="numeric" autoComplete="off" defaultValue={page.number} onFocus={(e) => e.target.select()} onBlur={(e) => (e.target.value = String(page.number))} />
          </label>{" "}
          / {pageCount}
        </form>
        <button type="button" className="outline" onClick={onNext} disabled={!onNext} aria-keyshortcuts="ArrowRight PageDown End" title="Next page (Right, Page Down; End for the last)">Next &#8250;</button>
        <span style={{ flex: 1 }} />
        <button type="button" className="outline" onClick={() => onThumbs(!thumbs)} aria-expanded={thumbs}>{thumbs ? "Hide" : "Show"} thumbnails</button>
        <button type="button" className="outline" onClick={() => onLayout(!layout)} aria-pressed={layout}>Show layout</button>
        <button id="hide-page" type="button" className="outline fold" onClick={onHide} aria-label="Hide original page" aria-expanded={true} aria-controls="page-pane" aria-keyshortcuts="Control+Shift+1 Meta+Shift+1" title="Hide original page (Ctrl or Cmd+Shift+1)">
          <ChevronIcon />
        </button>
      </div>
      <div className="page-body">
        {thumbs && thumbnails}
        <div className="page-scroll" ref={scroll}>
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
                  onPointerMove={() => selected !== index && onSelect(index)}
                  style={boxStyle(b.bbox)}
                />
              ) : null,
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
