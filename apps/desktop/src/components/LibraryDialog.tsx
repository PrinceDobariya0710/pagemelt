import { useEffect, useRef } from "react";
import type { DocumentSummary, Folder, FolderContents, FolderId } from "../types";

export type Target = { kind: "file"; doc: DocumentSummary } | { kind: "folder"; folder: Folder; count: number };
export interface Ask {
  step: "menu" | "move" | "copy" | "delete";
  target: Target;
}

interface Props {
  ask: Ask;
  folders: Folder[];
  onStep: (step: Ask["step"]) => void;
  onClose: () => void;
  onRename: (target: Target) => void;
  onTransfer: (kind: "move" | "copy", doc: DocumentSummary, to: FolderId) => void;
  onDeleteFile: (doc: DocumentSummary) => void;
  onDeleteFolder: (folder: Folder, contents: FolderContents) => void;
}

/** The actions of one folder or document, and the questions they need answered. */
export function LibraryDialog({ ask, folders, onStep, onClose, onRename, onTransfer, onDeleteFile, onDeleteFolder }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const { step, target } = ask;
  const name = target.kind === "file" ? target.doc.name : target.folder.name;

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

  return (
    <dialog ref={dialog} className="ask" aria-labelledby="library-ask" onClose={onClose}>
      {step === "menu" && (
        <>
          <p id="library-ask" className="clip">{name}</p>
          <div className="choices">
            {target.kind === "file" && button("Move to…", () => onStep("move"))}
            {target.kind === "file" && button("Copy to…", () => onStep("copy"))}
            {button("Rename", run(() => onRename(target)))}
            {button("Delete", () => onStep("delete"))}
            {cancel}
          </div>
        </>
      )}
      {(step === "move" || step === "copy") && target.kind === "file" && (
        <>
          <p id="library-ask">{step === "move" ? "Move" : "Copy"} “{name}” to</p>
          <div className="choices">
            {cancel}
            {folders.filter((f) => f.id !== target.doc.folder).map((f) => (
              <button key={f.id} type="button" className="outline clip" onClick={run(() => onTransfer(step, target.doc, f.id))}>{f.name}</button>
            ))}
          </div>
          {folders.length < 2 && <p>Make a folder first.</p>}
        </>
      )}
      {step === "delete" && target.kind === "file" && (
        <>
          <p id="library-ask">Delete “{name}” from Pagemelt? Its Markdown and your edits are removed. The PDF on your disk is not deleted.</p>
          <div className="choices">
            {cancel}
            {button("Delete", run(() => onDeleteFile(target.doc)), "solid")}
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
