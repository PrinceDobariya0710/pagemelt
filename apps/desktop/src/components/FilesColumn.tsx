import { useVirtualizer } from "@tanstack/react-virtual";
import { useRef } from "react";
import { pageCells, statusOf } from "../lib/logic";
import type { DocumentId, DocumentSummary } from "../types";
import { ChevronIcon, PlusIcon, Status } from "./Icons";

interface Props {
  summaries: DocumentSummary[];
  selectedId: DocumentId;
  /** Open checks in the selected document. */
  openCount: number;
  open: boolean;
  onToggle: () => void;
  onPick: (id: DocumentId) => void;
  onAdd: () => void;
  onNext: () => void;
}

const ROW = 78;

export function FilesColumn({ summaries, selectedId, openCount, open, onToggle, onPick, onAdd, onNext }: Props) {
  const scroller = useRef<HTMLDivElement>(null);
  const virtual = useVirtualizer({ count: summaries.length, getScrollElement: () => scroller.current, estimateSize: () => ROW, overscan: 8 });

  return (
    <nav className={`pane files${open ? "" : " closed"}`} aria-label="Files">
      <div className="files-head">
        <button type="button" className="fold" onClick={onToggle} aria-expanded={open} aria-controls="files-list" aria-label={open ? "Hide files" : "Show files"} aria-keyshortcuts="Control+B Meta+B" title={`${open ? "Hide" : "Show"} files (Ctrl or Cmd+B)`}>
          <ChevronIcon />
        </button>
        <strong style={{ fontWeight: 600, flex: 1 }}>Files</strong>
        <button type="button" className="outline" onClick={onAdd} aria-label="Add PDFs" aria-keyshortcuts="O" title="Add PDFs (O)" style={{ minWidth: 32, padding: 0 }}><PlusIcon /></button>
      </div>
      <div className="files-list" id="files-list" ref={scroller}>
        <div style={{ height: virtual.getTotalSize(), position: "relative" }}>
          {virtual.getVirtualItems().map((row) => {
            const s = summaries[row.index];
            if (!s) return null;
            const status = statusOf(s.state);
            return (
              <button
                key={s.id}
                type="button"
                className={`file${s.id === selectedId ? " on" : ""}`}
                aria-current={s.id === selectedId ? "true" : undefined}
                onClick={() => onPick(s.id)}
                style={{ position: "absolute", top: 0, left: 0, height: ROW - 2, transform: `translateY(${row.start}px)` }}
              >
                <span>{s.name}</span>
                <span className={`meta ${status.icon}`}><Status icon={status.icon} />{status.word}</span>
                <span className="strip" aria-hidden="true">{pageCells(s).map((c, i) => <i key={i} className={c === "todo" ? "" : c} />)}</span>
              </button>
            );
          })}
        </div>
      </div>
      <div className="files-foot">
        <div style={{ fontWeight: 600, marginBottom: 8, color: openCount > 0 ? "var(--hot)" : undefined }}>
          {openCount > 0 ? `${openCount} ${openCount === 1 ? "number" : "numbers"} to check` : "Nothing left to check"}
        </div>
        <button type="button" className="outline" onClick={onNext} style={{ width: "100%" }}>{openCount > 0 ? "Show me" : "Browse blocks"}</button>
      </div>
    </nav>
  );
}
