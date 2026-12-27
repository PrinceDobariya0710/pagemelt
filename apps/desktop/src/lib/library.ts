// Pure logic of the folder and file lists.
import type { DocumentId, DocumentSummary, FolderId } from "../types";

/** Matches `FolderId::DEFAULT` in core. */
export const DEFAULT_FOLDER: FolderId = 0;

export const inFolder = (all: DocumentSummary[], folder: FolderId): DocumentSummary[] => all.filter((s) => s.folder === folder);

/** The open document: the picked one, else the first of the folder being viewed. */
export const openDocument = (all: DocumentSummary[], picked: DocumentId | null, folder: FolderId): DocumentSummary | undefined =>
  all.find((s) => s.id === picked) ?? inFolder(all, folder)[0] ?? all[0];

/** Where an arrow, Home or End key moves focus in a list; null for any other key. */
export function listStep(key: string, at: number, length: number): number | null {
  const to = key === "ArrowUp" ? at - 1 : key === "ArrowDown" ? at + 1 : key === "Home" ? 0 : key === "End" ? length - 1 : null;
  return to === null || length === 0 ? null : Math.min(length - 1, Math.max(0, to));
}

/**
 * Turns the position of a Tauri file drop into CSS pixels. Only Windows reports
 * physical pixels; macOS and GTK already report logical ones, whatever the type says.
 */
export const cssPoint = (at: { x: number; y: number }, userAgent: string, ratio: number): { x: number; y: number } => {
  const scale = userAgent.includes("Windows") ? ratio : 1;
  return { x: at.x / scale, y: at.y / scale };
};

/** The folder row under a point of the window, if any. */
export function folderAt(x: number, y: number): FolderId | null {
  const row = document.elementFromPoint(x, y)?.closest("[data-folder]");
  return row instanceof HTMLElement ? Number(row.dataset.folder) : null;
}
