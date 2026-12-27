import { useEffect, useRef } from "react";
import type { DocumentSummary, Folder, FolderContents, FolderId } from "../types";

export type Target = { kind: "files"; docs: DocumentSummary[] } | { kind: "folder"; folder: Folder; count: number };
export interface Ask {
  step: "menu" | "move" | "copy" | "delete";
  target: Target;
  /** Where the menu opens: the pointer, or below the control that opened it. */
  at?: { x: number; y: number };
}

/** The point below `el`, for a menu opened by a button or a key. */
export const below = (el: Element) => {
  const r = el.getBoundingClientRect();
  return { x: r.left, y: r.bottom + 4 };
};

const MENU_W = 220;
const MENU_H = 200;

interface Props {
  ask: Ask;
  folders: Folder[];
  onStep: (step: Ask["step"]) => void;
  onClose: () => void;
  onRename: (target: Target) => void;
  onTransfer: (kind: "move" | "copy", docs: DocumentSummary[], to: FolderId) => void;
  onDeleteFiles: (docs: DocumentSummary[]) => void;
  onDeleteFolder: (folder: Folder, contents: FolderContents) => void;
}

/** The actions of one folder or document, and the questions they need answered. */
export function LibraryDialog({ ask, folders, onStep, onClose, onRename, onTransfer, onDeleteFiles, onDeleteFolder }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const { step, target, at } = ask;
  const menu = step === "menu";
  // Kept on screen; the menu is at most MENU_W x MENU_H.
  const place = menu && at
    ? { left: Math.max(8, Math.min(at.x, window.innerWidth - MENU_W - 8)), top: Math.max(8, Math.min(at.y, window.innerHeight - MENU_H - 8)) }
    : undefined;
  const docs = target.kind === "files" ? target.docs : [];
  const many = docs.length > 1;
  const name = target.kind === "folder" ? target.folder.name : many ? `${docs.length} documents` : (docs[0]?.name ?? "");
  const count = many ? ` ${docs.length}` : "";

  useEffect(() => dialog.current?.showModal(), []);
  // The buttons change with the step; keep focus inside, on the safest one.
  useEffect(() => dialog.current?.querySelector("button")?.focus(), [step]);

  const button = (label: string, act: () => void, className = "outline") => (
    <button type="button" className={className} onClick={act}>{label}</button>
  );
  /** Closes first, so the dialog gives focus back before the list changes. */
  const run = (act: () => void) => () => {
    dialog.current?.close();
    act();
  };
  const cancel = button("Cancel", () => dialog.current?.close());
  const item = (label: string, act: () => void, danger = false) => (
    <button type="button" role="menuitem" className={`item${danger ? " danger" : ""}`} onClick={act}>{label}</button>
  );

  return (
    <dialog
      ref={dialog}
      className={menu ? "ask menu" : "ask"}
      style={place}
      aria-labelledby="library-ask"
      onClose={onClose}
      // A click on the backdrop lands on the dialog itself.
      onClick={(e) => e.target === e.currentTarget && dialog.current?.close()}
    >
      {menu && (
        <>
          <p id="library-ask" className="menu-title clip">{name}</p>
          <div role="menu" aria-labelledby="library-ask">
            {target.kind === "files" && item(`Move${count} to…`, () => onStep("move"))}
            {target.kind === "files" && item(`Copy${count} to…`, () => onStep("copy"))}
            {!many && item("Rename", run(() => onRename(target)))}
            <hr />
            {item(`Delete${count}…`, () => onStep("delete"), true)}
          </div>
        </>
      )}
      {(step === "move" || step === "copy") && target.kind === "files" && (
        <>
          <p id="library-ask">{step === "move" ? "Move" : "Copy"} {many ? name : `“${name}”`} to</p>
          <div className="choices">
            {cancel}
            {folders.filter((f) => f.id !== docs[0]?.folder).map((f) => (
              <button key={f.id} type="button" className="outline clip" onClick={run(() => onTransfer(step, docs, f.id))}>{f.name}</button>
            ))}
          </div>
          {folders.length < 2 && <p>Make a folder first.</p>}
        </>
      )}
      {step === "delete" && target.kind === "files" && (
        <>
          <p id="library-ask">
            {many
              ? `Delete ${name} from Pagemelt? Their Markdown and your edits are removed. The PDFs on your disk are not deleted.`
              : `Delete “${name}” from Pagemelt? Its Markdown and your edits are removed. The PDF on your disk is not deleted.`}
          </p>
          <div className="choices">
            {cancel}
            {button("Delete", run(() => onDeleteFiles(docs)), "solid")}
          </div>
        </>
      )}
      {step === "delete" && target.kind === "folder" && (
        <>
          <p id="library-ask">
            Delete the folder “{name}”?
            {target.count > 0 && ` It holds ${target.count} ${target.count === 1 ? "document" : "documents"}. Deleting them removes their Markdown and your edits, never the PDFs on your disk.`}
          </p>
          <div className="choices">
            {cancel}
            {target.count > 0 ? (
              <>
                {button("Move documents to Default", run(() => onDeleteFolder(target.folder, "MoveToDefault")), "solid")}
                {button("Delete documents too", run(() => onDeleteFolder(target.folder, "Delete")))}
              </>
            ) : (
              button("Delete folder", run(() => onDeleteFolder(target.folder, "MoveToDefault")), "solid")
            )}
          </div>
        </>
      )}
    </dialog>
  );
}
