import { defaultRangeExtractor, useVirtualizer } from "@tanstack/react-virtual";
import { useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type MutableRefObject, type PointerEvent } from "react";
import { api, errorMessage } from "../lib/api";
import { between, DEFAULT_FOLDER, folderAt, inFolder, listStep, toggled } from "../lib/library";
import { pageCells, statusOf } from "../lib/logic";
import type { DocumentId, DocumentSummary, Folder, FolderId } from "../types";
import { ChevronIcon, FileIcon, FolderIcon, PlusIcon, Status } from "./Icons";
import { LibraryDialog, below, type Ask, type Target } from "./LibraryDialog";

/** What the column needs from the app; the same whether or not a document is open. */
export interface LibraryProps {
  summaries: DocumentSummary[];
  folders: Folder[];
  /** The folder being viewed. */
  folder: FolderId;
  /** The folder under files being dragged in from outside. */
  dropTarget: FolderId | null;
  /** A row to focus once rendered: the column is remounted with each document. */
  focusNext: MutableRefObject<string | null>;
  onFolder: (id: FolderId) => void;
  onPick: (id: DocumentId) => void;
  onAdd: () => void;
  onRefresh: () => Promise<void>;
  onError: (message: string) => void;
}

interface Props extends LibraryProps {
  selectedId: DocumentId | null;
  /** Open checks in the selected document. */
  openCount: number;
  open: boolean;
  onToggle: () => void;
  onNext?: () => void;
  /** Saves pending edits, so a copy includes them. */
  beforeChange?: () => Promise<void>;
}

/** The folder or document being renamed; folder `null` is the one being made. */
type Editing = { kind: "file"; id: DocumentId } | { kind: "folder"; id: FolderId | null } | null;

const ROW = 78;
const fileKey = (id: DocumentId) => `file-${id}`;
const folderKey = (id: FolderId) => `folder-${id}`;

export function FilesColumn(props: Props) {
  const { summaries, folders, folder, dropTarget, focusNext, selectedId, openCount, open } = props;
  const { onFolder, onPick, onAdd, onToggle, onNext, onRefresh, onError, beforeChange } = props;
  const nav = useRef<HTMLElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const [fileCursor, setFileCursor] = useState<DocumentId | null>(selectedId);
  const [folderCursor, setFolderCursor] = useState<FolderId>(folder);
  const [editing, setEditing] = useState<Editing>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [dragOver, setDragOver] = useState<FolderId | null>(null);
  const dragged = useRef(false);
  const [marked, setMarked] = useState<ReadonlySet<DocumentId>>(new Set());
  /** Where a range starts. */
  const anchor = useRef<DocumentId | null>(null);

  const files = inFolder(summaries, folder);
  const cursorAt = Math.max(0, files.findIndex((s) => s.id === fileCursor));
  const folderStop = folders.some((f) => f.id === folderCursor) ? folderCursor : folder;
  const current = folders.find((f) => f.id === folder);
  const selected = files.find((s) => s.id === selectedId);
  const order = files.map((s) => s.id);
  /** The rows marked with Cmd or Shift, in list order; none means just the open document. */
  const several = files.filter((s) => marked.has(s.id));
  const marks = new Set(several.map((s) => s.id));

  const virtual = useVirtualizer({
    count: files.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW,
    overscan: 8,
    // The row that takes Tab must exist even when scrolled away.
    rangeExtractor: (range) => {
      const shown = defaultRangeExtractor(range);
      return files.length === 0 || shown.includes(cursorAt) ? shown : [...shown, cursorAt].sort((a, b) => a - b);
    },
  });

  // Focus is a DOM matter: the wanted row may only exist after this render, or a later one.
  useLayoutEffect(() => {
    const key = focusNext.current;
    const row = key && nav.current?.querySelector<HTMLElement>(`[data-key="${key}"]`);
    if (!row) return;
    focusNext.current = null;
    row.focus();
  });

  const countOf = (id: FolderId) => inFolder(summaries, id).length;
  const change = async (action: () => Promise<unknown>) => {
    try {
      await beforeChange?.();
      await action();
    } catch (e) {
      onError(errorMessage(e));
    }
    await onRefresh();
  };

  const focusFile = (at: number) => {
    const s = files[at];
    if (!s) return;
    setFileCursor(s.id);
    virtual.scrollToIndex(at);
    focusNext.current = fileKey(s.id);
  };
  const focusFolder = (id: FolderId) => {
    setFolderCursor(id);
    focusNext.current = folderKey(id);
  };

  const unmark = () => setMarked(new Set());
  const select = (ids: Set<DocumentId>, from: DocumentId) => {
    anchor.current = from;
    setMarked(ids);
  };
  /** What an action on a row applies to: the whole selection when the row is in it. */
  const rowsFor = (doc: DocumentSummary) => (marks.has(doc.id) ? several : [doc]);
  const chosen = several.length > 0 ? several : selected ? [selected] : [];

  const fileTarget = (doc: DocumentSummary): Target => ({ kind: "files", docs: rowsFor(doc) });
  const folderTarget = (f: Folder): Target => ({ kind: "folder", folder: f, count: countOf(f.id) });

  /** Keys shared by both lists. */
  const rowKeys = (e: KeyboardEvent, target: Target | null) => {
    if (!target) return false;
    const fixed = target.kind === "folder" && target.folder.id === DEFAULT_FOLDER;
    if (e.key === "F2" && !fixed && !(target.kind === "files" && target.docs.length > 1)) startRename(target);
    else if ((e.key === "Delete" || e.key === "Backspace") && !fixed) setAsk({ step: "delete", target });
    else if ((e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) && !fixed) setAsk({ step: "menu", target, at: below(e.currentTarget as Element) });
    else return false;
    return true;
  };
  const handled = (e: KeyboardEvent) => {
    e.preventDefault();
    // The review screen turns pages with these keys.
    e.stopPropagation();
  };

  const onFileKey = (e: KeyboardEvent, at: number, s: DocumentSummary) => {
    const to = listStep(e.key, at, files.length);
    const next = to === null ? undefined : files[to];
    if (to !== null && next) {
      const from = (marks.size > 0 ? anchor.current : null) ?? s.id;
      if (e.shiftKey) select(between(order, from, next.id), from);
      focusFile(to);
    } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "a") select(new Set(order), s.id);
    else if (e.key === "Escape" && marks.size > 0) unmark();
    else if (!rowKeys(e, fileTarget(s))) return;
    handled(e);
  };
  const onFolderKey = (e: KeyboardEvent, at: number, f: Folder) => {
    const to = listStep(e.key, at, folders.length);
    const next = to === null ? null : folders[to];
    if (next) focusFolder(next.id);
    else if (!rowKeys(e, folderTarget(f))) return;
    handled(e);
  };

  const startRename = (target: Target) => {
    if (target.kind === "folder") setEditing({ kind: "folder", id: target.folder.id });
    else if (target.docs[0]) setEditing({ kind: "file", id: target.docs[0].id });
  };

  const commit = (name: string | null) => {
    const was = editing;
    if (!was) return;
    setEditing(null);
    if (was.kind === "file") focusNext.current = fileKey(was.id);
    else focusNext.current = folderKey(was.id ?? folderStop);
    if (name === null || name.trim() === "") return;
    void change(async () => {
      if (was.kind === "file") await api.renameDocument(was.id, name);
      else if (was.id !== null) await api.renameFolder(was.id, name);
      else focusFolder((await api.createFolder(name)).id);
    });
  };

  /** The row nearest the cursor that stays when `docs` leave the list. */
  const neighbourOf = (docs: DocumentSummary[]) => {
    const gone = new Set(docs.map((d) => d.id));
    const stays = (d: DocumentSummary) => !gone.has(d.id);
    return files.slice(cursorAt).find(stays) ?? files.slice(0, cursorAt).reverse().find(stays);
  };
  /**
   * One command per document: core saves once per command, which is cheap at the sizes a
   * person selects. A failure stops the rest; the refresh then shows what was done.
   */
  const each = (docs: DocumentSummary[], action: (id: DocumentId) => Promise<unknown>) => {
    unmark();
    void change(async () => {
      for (const d of docs) await action(d.id);
    });
  };
  const transfer = (kind: "move" | "copy", docs: DocumentSummary[], to: FolderId) => {
    // Moved rows leave the list: keep the keyboard on a neighbour.
    const neighbour = neighbourOf(docs);
    if (kind === "move" && neighbour) focusNext.current = fileKey(neighbour.id);
    each(docs, (id) => (kind === "move" ? api.moveDocument(id, to) : api.copyDocument(id, to)));
  };

  /** Pointer events rather than HTML drag and drop, which Tauri's file drop disables on Windows. */
  const startDrag = (down: PointerEvent, doc: DocumentSummary) => {
    dragged.current = false;
    const docs = rowsFor(doc);
    if (down.button !== 0 || down.pointerType === "touch") return;
    const over = (e: globalThis.PointerEvent) => {
      const at = folderAt(e.clientX, e.clientY);
      return at === doc.folder ? null : at;
    };
    const move = (e: globalThis.PointerEvent) => {
      dragged.current ||= Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) > 5;
      if (dragged.current) setDragOver(over(e));
    };
    const stop = (e: globalThis.PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
      setDragOver(null);
      const to = over(e);
      if (e.type === "pointerup" && dragged.current && to !== null) transfer("move", docs, to);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
  };

  return (
    <nav ref={nav} id="files-pane" className={`pane files${open ? "" : " closed"}`} aria-label="Files">
      <div className="files-head">
        <button type="button" className="fold" onClick={onToggle} aria-expanded={open} aria-controls="files-list" aria-label={open ? "Hide files" : "Show files"} aria-keyshortcuts="Control+B Meta+B" title={`${open ? "Hide" : "Show"} files (Ctrl or Cmd+B)`}>
          <ChevronIcon />
        </button>
        <strong style={{ fontWeight: 600, flex: 1 }}>Files</strong>
        <button type="button" className="outline" onClick={onAdd} aria-label="Add PDFs" aria-keyshortcuts="O" title="Add PDFs to Default (O)" style={{ minWidth: 32, padding: 0 }}><PlusIcon /></button>
      </div>

      <p className="section-label" aria-hidden="true">Folders</p>
      <div className="folders" role="listbox" aria-label="Folders">
        {folders.map((f, at) =>
          editing?.kind === "folder" && editing.id === f.id ? (
            <NameInput key={f.id} label={`New name for folder ${f.name}`} value={f.name} onDone={commit} />
          ) : (
            <button
              key={f.id}
              type="button"
              role="option"
              aria-selected={f.id === folder}
              className={`folder${f.id === folder ? " on" : ""}${f.id === dragOver || f.id === dropTarget ? " target" : ""}`}
              data-key={folderKey(f.id)}
              data-folder={f.id}
              tabIndex={f.id === folderStop ? 0 : -1}
              onClick={() => {
                focusFolder(f.id);
                unmark();
                onFolder(f.id);
              }}
              onKeyDown={(e) => onFolderKey(e, at, f)}
              onContextMenu={(e) => {
                e.preventDefault();
                if (f.id !== DEFAULT_FOLDER) setAsk({ step: "menu", target: folderTarget(f), at: { x: e.clientX, y: e.clientY } });
              }}
            >
              <span className="name"><FolderIcon /><span className="clip">{f.name}</span></span>
              <span className="count">{countOf(f.id)}</span>
            </button>
          ),
        )}
      </div>
      {editing?.kind === "folder" && editing.id === null && <NameInput label="Name of the new folder" value="" onDone={commit} />}
      <div className="list-actions">
        <button type="button" onClick={() => setEditing({ kind: "folder", id: null })}><PlusIcon />New folder</button>
        <button type="button" aria-label="Folder actions" title="Rename or delete this folder" disabled={!current || current.id === DEFAULT_FOLDER} onClick={(e) => current && setAsk({ step: "menu", target: folderTarget(current), at: below(e.currentTarget) })}>⋯</button>
      </div>

      <div className="list-actions files-title">
        <span className="clip"><span className="section-label">Files in</span> {current?.name}</span>
        <button type="button" aria-label="File actions" title="Move, copy, rename or delete the selected files" disabled={chosen.length === 0} onClick={(e) => setAsk({ step: "menu", target: { kind: "files", docs: chosen }, at: below(e.currentTarget) })}>⋯</button>
      </div>
      <div className="files-list" id="files-list" ref={scroller}>
        {files.length === 0 && <p className="none">No files here. Drop PDFs onto a folder, or drag a file to it.</p>}
        <div role="listbox" aria-multiselectable="true" aria-label={`Files in ${current?.name ?? "folder"}`} style={{ height: virtual.getTotalSize(), position: "relative" }}>
          {virtual.getVirtualItems().map((row) => {
            const s = files[row.index];
            if (!s) return null;
            const status = statusOf(s.state);
            const place = { position: "absolute", top: 0, left: 0, height: ROW - 2, transform: `translateY(${row.start}px)` } as const;
            if (editing?.kind === "file" && editing.id === s.id) {
              return <NameInput key={s.id} label={`New name for ${s.name}`} value={s.name} onDone={commit} style={{ ...place, height: 32 }} />;
            }
            return (
              <button
                key={s.id}
                type="button"
                role="option"
                aria-selected={marks.size > 0 ? marks.has(s.id) : s.id === selectedId}
                aria-setsize={files.length}
                aria-posinset={row.index + 1}
                className={`file${s.id === selectedId ? " on" : ""}${marks.has(s.id) ? " marked" : ""}`}
                data-key={fileKey(s.id)}
                tabIndex={row.index === cursorAt ? 0 : -1}
                onPointerDown={(e) => startDrag(e, s)}
                onClick={(e) => {
                  // The click that ends a drag; a key press has no click count.
                  if (dragged.current && e.detail > 0) return;
                  setFileCursor(s.id);
                  focusNext.current = fileKey(s.id);
                  // Cmd, Ctrl and Shift only select; the open document stays.
                  if (e.shiftKey) {
                    const from = (marks.size > 0 ? anchor.current : selected?.id) ?? s.id;
                    select(between(order, from, s.id), from);
                  } else if (e.metaKey || e.ctrlKey) {
                    select(toggled(marks.size > 0 ? marks : new Set(chosen.map((d) => d.id)), s.id), s.id);
                  } else {
                    unmark();
                    onPick(s.id);
                  }
                }}
                onKeyDown={(e) => onFileKey(e, row.index, s)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  if (!marks.has(s.id)) unmark();
                  setAsk({ step: "menu", target: fileTarget(s), at: { x: e.clientX, y: e.clientY } });
                }}
                style={place}
              >
                <span className="name"><FileIcon /><span className="clip">{s.name}</span></span>
                <span className={`meta ${status.icon}`}><Status icon={status.icon} />{status.word}</span>
                <span className="strip" aria-hidden="true">{pageCells(s).map((c, i) => <i key={i} className={c === "todo" ? "" : c} />)}</span>
              </button>
            );
          })}
        </div>
      </div>
      {onNext && (
        <div className="files-foot">
          <div style={{ fontWeight: 600, marginBottom: 8, color: openCount > 0 ? "var(--hot)" : undefined }}>
            {openCount > 0 ? `${openCount} ${openCount === 1 ? "place" : "places"} to check` : "Nothing left to check"}
          </div>
          <button type="button" className="outline" onClick={onNext} style={{ width: "100%" }}>{openCount > 0 ? "Show me" : "Browse blocks"}</button>
        </div>
      )}
      {ask && (
        <LibraryDialog
          ask={ask}
          folders={folders}
          onStep={(step) => setAsk({ step, target: ask.target })}
          onClose={() => setAsk(null)}
          onRename={startRename}
          onTransfer={transfer}
          onDeleteFiles={(docs) => {
            const neighbour = neighbourOf(docs);
            focusNext.current = neighbour ? fileKey(neighbour.id) : folderKey(folder);
            each(docs, api.deleteDocument);
          }}
          onDeleteFolder={(f, contents) => {
            focusFolder(DEFAULT_FOLDER);
            if (f.id === folder) onFolder(DEFAULT_FOLDER);
            void change(() => api.deleteFolder(f.id, contents));
          }}
        />
      )}
    </nav>
  );
}

/** Enter or leaving the field keeps the name; Escape gives it up. */
function NameInput({ label, value, onDone, style }: { label: string; value: string; onDone: (name: string | null) => void; style?: CSSProperties }) {
  const done = useRef(false);
  const finish = (name: string | null) => {
    if (done.current) return;
    done.current = true;
    onDone(name === value ? null : name);
  };
  return (
    <input
      className="name"
      aria-label={label}
      defaultValue={value}
      maxLength={255}
      autoFocus
      style={style}
      onFocus={(e) => e.currentTarget.select()}
      onBlur={(e) => finish(e.currentTarget.value)}
      onKeyDown={(e) => {
        if (e.key === "Enter") finish(e.currentTarget.value);
        else if (e.key === "Escape") finish(null);
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    />
  );
}
