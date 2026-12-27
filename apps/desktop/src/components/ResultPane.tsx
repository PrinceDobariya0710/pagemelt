import { lazy, Suspense, useMemo, type Ref } from "react";
import { pageMarkdown } from "../lib/logic";
import type { Page } from "../types";
import { CheckCard } from "./CheckCard";
import { ChevronIcon } from "./Icons";
import { MarkdownEditor, type EditorHandle } from "./MarkdownEditor";

// Loaded on first use: the Markdown renderer is the largest part of the bundle.
const Preview = lazy(() => import("./Preview"));

export type View = "md" | "preview" | "json";
const VIEWS: [View, string][] = [["md", "Markdown"], ["preview", "Preview"], ["json", "JSON"]];

interface Props {
  page: Page;
  /** Each block's Markdown with the user's edits applied. */
  texts: string[];
  /** The T of "Page N of T" in the preview's header and footer. */
  total: number;
  view: View;
  onView: (v: View) => void;
  selected: number | null;
  reveal: number;
  /** Jumps to the card's block on the page and in the editor. */
  onReveal: (index: number) => void;
  onSelect: (index: number) => void;
  onEdit: (index: number, markdown: string) => void;
  imageUrl: string | null;
  /** The check to show in the card, if the page has an open one. */
  check: { index: number; position: string | null } | null;
  onConfirm: () => void;
  editor: Ref<EditorHandle>;
  onHide: () => void;
}

export function ResultPane({ page, texts, total, view, onView, selected, reveal, onReveal, onSelect, onEdit, imageUrl, check, onConfirm, editor, onHide }: Props) {
  const preview = useMemo(() => pageMarkdown(page.number, total, texts), [page.number, total, texts]);
  const json = useMemo(
    () =>
      JSON.stringify(
        {
          page: page.number,
          blocks: page.blocks.map((b, i) => ({
            type: b.kind.type,
            box: b.bbox && [b.bbox.x0, b.bbox.y0, b.bbox.x1, b.bbox.y1],
            markdown: texts[i],
            check: page.checks.some((c) => c.block.index === i) ? "open" : undefined,
          })),
        },
        null,
        2,
      ),
    [page, texts],
  );
  const checked = check ? page.blocks[check.index] : undefined;

  return (
    <section id="result-pane" className="pane md" aria-label="Result">
      <div className="md-bar">
        <div className="seg" role="group" aria-label="Result view">
          {VIEWS.map(([v, label]) => <button key={v} type="button" aria-pressed={view === v} onClick={() => onView(v)}>{label}</button>)}
        </div>
        <button id="hide-result" type="button" className="outline fold" onClick={onHide} aria-label="Hide Markdown" aria-expanded={true} aria-controls="result-pane" aria-keyshortcuts="Control+Shift+2 Meta+Shift+2" title="Hide Markdown (Ctrl or Cmd+Shift+2)">
          <ChevronIcon />
        </button>
      </div>
      {view === "preview" && (
        <Suspense fallback={null}><Preview markdown={preview} /></Suspense>
      )}
      {view === "json" && <pre className="json">{json}</pre>}
      {view === "md" && (
        <>
          {check && checked && (
            <CheckCard
              reason={page.checks.find((c) => c.block.index === check.index)?.reason ?? "scanned_table"}
              bbox={checked.bbox ?? null}
              imageUrl={imageUrl}
              pageRatio={(page.width_pt ?? 1) / (page.height_pt ?? 1)}
              value={texts[check.index] ?? ""}
              position={check.position}
              onChange={(v) => onEdit(check.index, v)}
              onConfirm={onConfirm}
              onShow={() => onReveal(check.index)}
            />
          )}
          {page.blocks.length === 0 ? (
            <p className="empty-note">No text on this page yet.</p>
          ) : (
            <>
              {/* Written by Copy and Export around every page; shown here, not editable. */}
              <p className="page-mark" title="Added around each page in Copy and Export">*Page {page.number} of {total}*</p>
              <MarkdownEditor blocks={texts} selected={selected} reveal={reveal} onSelect={onSelect} onEdit={onEdit} handle={editor} />
              <p className="page-mark" title="Added around each page in Copy and Export">*End of page {page.number} of {total}*</p>
            </>
          )}
        </>
      )}
    </section>
  );
}
