import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { commands } from "../bindings";
import type { AppError, BlockId, CheckReason, DocumentId, EngineChoice, ExportFormat, FolderContents, FolderId, ImageSize, PageNumber, Settings } from "../types";

/** A rejected command carries an `AppError`; anything else is a string or an Error. */
export function errorMessage(e: unknown): string {
  if (typeof e === "object" && e !== null && "kind" in e) {
    const err = e as AppError;
    return err.kind === "NotFound" ? "That file is no longer in the list." : err.message;
  }
  return e instanceof Error ? e.message : String(e);
}

export const api = {
  documents: () => commands.documents(),
  addFiles: (paths: string[], folder: FolderId) => commands.addFiles(paths, folder),
  pasteFiles: () => commands.pasteFiles(),
  folders: () => commands.folders(),
  createFolder: (name: string) => commands.createFolder(name),
  renameFolder: (id: FolderId, name: string) => commands.renameFolder(id, name),
  deleteFolder: (id: FolderId, contents: FolderContents) => commands.deleteFolder(id, contents),
  moveDocument: (id: DocumentId, folder: FolderId) => commands.moveDocument(id, folder),
  copyDocument: (id: DocumentId, folder: FolderId) => commands.copyDocument(id, folder),
  renameDocument: (id: DocumentId, name: string) => commands.renameDocument(id, name),
  deleteDocument: (id: DocumentId) => commands.deleteDocument(id),
  document: (id: DocumentId) => commands.document(id),
  rerun: (id: DocumentId) => commands.rerun(id),
  pageImageUrl: async (id: DocumentId, page: PageNumber, size: ImageSize = "Page") =>
    convertFileSrc(await commands.pageImage(id, page, size)),
  saveFix: (id: DocumentId, block: BlockId, markdown: string) => commands.saveFix(id, block, markdown),
  confirmCheck: (id: DocumentId, block: BlockId) => commands.confirmCheck(id, block),
  fixAll: (id: DocumentId, reason: CheckReason) => commands.fixAll(id, reason),
  confirmAll: (id: DocumentId, reason: CheckReason) => commands.confirmAll(id, reason),
  /** Rust shows the save dialog; resolves to the path written, or null when cancelled. */
  export: (id: DocumentId, format: ExportFormat) => commands.export(id, format),
  openLink: (url: string) => commands.openLink(url),
  languages: () => commands.languages(),
  indraStatus: (engine: EngineChoice) => commands.indraStatus(engine),
  downloadIndra: (engine: EngineChoice) => commands.downloadIndra(engine),
  settings: () => commands.settings(),
  saveSettings: (s: Settings) => commands.saveSettings(s),
};

/** The PDF picker. Returns nothing when the user cancels. */
export async function choosePdfs(): Promise<string[]> {
  const picked = await open({ multiple: true, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  return picked ?? [];
}

export const chooseFolder = async (): Promise<string | null> => open({ directory: true });
