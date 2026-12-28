import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { serialQueue } from "../lib/logic";
import type { DocumentId, Page } from "../types";

const WIDTH = 80;
/** Padding, gap and page number around the image. */
const CHROME = 30;

const renders = serialQueue();

const imageHeight = (p: Page) => Math.round(WIDTH * Math.min(3, (p.height_pt ?? 0) / (p.width_pt ?? 0) || 1.29));

interface Props {
  documentId: DocumentId;
  pages: Page[];
  /** Position in `pages` of the page shown. */
  current: number;
  onPick: (page: number) => void;
}

/** Small images of every page. Only those near the view are mounted, so only they are rendered. */
export function Thumbnails({ documentId, pages, current, onPick }: Props) {
  const scroller = useRef<HTMLElement>(null);
  const urls = useRef(new Map<number, string>());
  const virtual = useVirtualizer({
    count: pages.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => imageHeight(pages[i]!) + CHROME,
    getItemKey: (i) => pages[i]!.number,
    overscan: 3,
    // The current page stays mounted: it is the strip's one tab stop.
    rangeExtractor: (range: Range) => [...new Set([...defaultRangeExtractor(range), current])].filter((i) => i >= 0 && i < range.count).sort((a, b) => a - b),
  });

  useEffect(() => {
    virtual.scrollToIndex(current, { align: "auto" });
    // Keyboard focus in the strip follows the page shown.
    if (scroller.current?.contains(document.activeElement)) scroller.current.querySelector<HTMLElement>('[aria-current="page"]')?.focus({ preventScroll: true });
  }, [current]);

  return (
    <nav
      className="thumbs"
      aria-label="Page thumbnails"
      ref={scroller}
      onKeyDown={(e) => {
        const by = e.key === "ArrowUp" ? -1 : e.key === "ArrowDown" ? 1 : 0;
        const target = by ? pages[current + by] : undefined;
        if (!by) return;
        e.preventDefault();
        if (target) onPick(target.number);
      }}
    >
      <ul style={{ height: virtual.getTotalSize() }}>
        {virtual.getVirtualItems().map((row) => {
          const page = pages[row.index];
          if (!page) return null;
          const open = page.checks.length > 0;
          return (
            <li key={page.number} style={{ transform: `translateY(${row.start}px)` }} aria-setsize={pages.length} aria-posinset={row.index + 1}>
              <button
                type="button"
                className="thumb"
                tabIndex={row.index === current ? 0 : -1}
                aria-current={row.index === current ? "page" : undefined}
                aria-label={`Page ${page.number}${open ? ", has a number to check" : ""}`}
                onClick={() => onPick(page.number)}
              >
                <span className="paper" style={{ height: imageHeight(page) }}>
                  <Image documentId={documentId} page={page.number} urls={urls.current} />
                </span>
                <span>{page.number}</span>
                {open && <span className="mark" aria-hidden="true">!</span>}
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}

/** Asks for its image when mounted and withdraws the request if scrolled away first. */
function Image({ documentId, page, urls }: { documentId: DocumentId; page: number; urls: Map<number, string> }) {
  const [url, setUrl] = useState(urls.get(page));
  useEffect(() => {
    if (urls.has(page)) return;
    let live = true;
    const cancel = renders(() =>
      api.pageImageUrl(documentId, page, "Thumbnail").then((u) => {
        urls.set(page, u);
        if (live) setUrl(u);
      }),
    );
    return () => {
      live = false;
      cancel();
    };
  }, [documentId, page, urls]);
  // Until then the box keeps the page's shape; the button already names the page.
  return url ? <img src={url} alt="" draggable={false} /> : null;
}
