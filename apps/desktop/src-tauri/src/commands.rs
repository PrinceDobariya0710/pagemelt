//! Thin, typed commands. Behaviour lives behind [`Backend`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pagemelt_core::document::{
    BlockId, CheckReason, Document, DocumentId, Fixes, PageNumber, to_markdown,
};
use pagemelt_core::language::LanguageInfo;
use pagemelt_core::options::EngineChoice;
use pagemelt_core::supervisor::{Folder, FolderContents, FolderId};
use pagemelt_core::worker::ImageSize;
use tauri::{AppHandle, State, Url};
use tauri_plugin_dialog::DialogExt;
use tauri_specta::Event;

use crate::backend::Backend;
use crate::model::{AppError, DocumentSummary, ExportFormat, IndraDownload, IndraStatus, Settings};

pub type Shared<'a> = State<'a, Arc<dyn Backend>>;

/// Every document in the library. Not in the build plan's list; the UI needs it on start and reload.
#[tauri::command]
pub fn documents(backend: Shared<'_>) -> Vec<DocumentSummary> {
    backend.documents()
}

#[tauri::command]
pub fn add_files(
    backend: Shared<'_>,
    paths: Vec<String>,
    folder: FolderId,
) -> Result<Vec<DocumentSummary>, AppError> {
    backend.add_files(paths.into_iter().map(PathBuf::from).collect(), folder)
}

/// The files copied in Finder or Explorer; empty when the clipboard holds none.
/// They are not checked here: `add_files` checks them, as it does dropped files.
#[tauri::command]
pub fn paste_files() -> Result<Vec<String>, AppError> {
    pasted(arboard::Clipboard::new().and_then(|mut c| c.get().file_list()))
}

fn pasted(found: Result<Vec<PathBuf>, arboard::Error>) -> Result<Vec<String>, AppError> {
    match found {
        Ok(paths) => Ok(paths
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()),
        Err(arboard::Error::ContentNotAvailable) => Ok(vec![]),
        Err(e) => Err(AppError::Io(e.to_string())),
    }
}

#[tauri::command]
pub fn folders(backend: Shared<'_>) -> Vec<Folder> {
    backend.folders()
}

#[tauri::command]
pub fn create_folder(backend: Shared<'_>, name: String) -> Result<Folder, AppError> {
    backend.create_folder(&name)
}

#[tauri::command]
pub fn rename_folder(backend: Shared<'_>, id: FolderId, name: String) -> Result<(), AppError> {
    backend.rename_folder(id, &name)
}

/// The UI confirms first.
#[tauri::command]
pub fn delete_folder(
    backend: Shared<'_>,
    id: FolderId,
    contents: FolderContents,
) -> Result<(), AppError> {
    backend.delete_folder(id, contents)
}

#[tauri::command]
pub fn move_document(
    backend: Shared<'_>,
    id: DocumentId,
    folder: FolderId,
) -> Result<(), AppError> {
    backend.move_document(id, folder)
}

#[tauri::command]
pub fn copy_document(
    backend: Shared<'_>,
    id: DocumentId,
    folder: FolderId,
) -> Result<DocumentId, AppError> {
    backend.copy_document(id, folder)
}

#[tauri::command]
pub fn rename_document(backend: Shared<'_>, id: DocumentId, name: String) -> Result<(), AppError> {
    backend.rename_document(id, &name)
}

/// Removes it from the library, never from disk. The UI confirms first.
#[tauri::command]
pub fn delete_document(backend: Shared<'_>, id: DocumentId) -> Result<(), AppError> {
    backend.delete_document(id)
}

/// Converts a document again with the current settings. The UI confirms first.
#[tauri::command]
pub fn rerun(backend: Shared<'_>, id: DocumentId) -> Result<(), AppError> {
    backend.rerun(id)
}

#[tauri::command]
pub fn document(backend: Shared<'_>, id: DocumentId) -> Result<Document, AppError> {
    backend.document(id)
}

/// A path to a PNG of the page; the UI loads it through the asset protocol.
///
/// Rendering waits on a worker process, so it runs off the main thread.
#[tauri::command]
pub async fn page_image(
    backend: Shared<'_>,
    id: DocumentId,
    page: PageNumber,
    size: ImageSize,
) -> Result<String, AppError> {
    let backend = Arc::clone(&backend);
    let path = tauri::async_runtime::spawn_blocking(move || backend.page_image(id, page, size))
        .await
        .map_err(|e| AppError::Io(e.to_string()))??;
    Ok(path.display().to_string())
}

#[tauri::command]
pub fn save_fix(
    backend: Shared<'_>,
    id: DocumentId,
    block: BlockId,
    markdown: String,
) -> Result<(), AppError> {
    backend.save_fix(id, block, markdown)
}

#[tauri::command]
pub fn confirm_check(backend: Shared<'_>, id: DocumentId, block: BlockId) -> Result<(), AppError> {
    backend.confirm_check(id, block)
}

/// Fixes every open check of `reason`; returns how many blocks changed.
#[tauri::command]
pub fn fix_all(backend: Shared<'_>, id: DocumentId, reason: CheckReason) -> Result<u32, AppError> {
    backend.fix_all(id, reason)
}

/// Ignores every open check of `reason`; returns how many blocks had one.
#[tauri::command]
pub fn confirm_all(
    backend: Shared<'_>,
    id: DocumentId,
    reason: CheckReason,
) -> Result<u32, AppError> {
    backend.confirm_all(id, reason)
}

/// Asks where to save, then writes there. The webview never supplies a write path.
/// Returns the path written, or `None` when the user cancels.
///
/// Async so the blocking dialog stays off the main thread.
#[tauri::command]
pub async fn export(
    app: AppHandle,
    backend: Shared<'_>,
    id: DocumentId,
    format: ExportFormat,
) -> Result<Option<String>, AppError> {
    let name = backend
        .documents()
        .into_iter()
        .find(|d| d.id == id)
        .ok_or(AppError::NotFound)?
        .name;
    let text = render(&backend.document(id)?, format)?;
    let picked = app
        .dialog()
        .file()
        .set_directory(backend.settings().save_folder)
        .set_file_name(default_file_name(&name, format))
        .add_filter(format.label(), &[format.extension()])
        .blocking_save_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    write_export(&path, format, &text)?;
    Ok(Some(path.display().to_string()))
}

/// Opens a link from a document in the system browser. The UI asks the user first.
#[tauri::command]
pub fn open_link(url: String) -> Result<(), AppError> {
    let url = web_url(&url)?;
    open::that_detached(url.as_str())?;
    Ok(())
}

/// Only web addresses: a document must not be able to start a file or another program.
fn web_url(url: &str) -> Result<Url, AppError> {
    Url::parse(url)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .ok_or_else(|| AppError::Invalid("Only web links can be opened".into()))
}

fn render(document: &Document, format: ExportFormat) -> Result<String, AppError> {
    match format {
        // `document` already has the fixes applied, so there are none left to pass.
        ExportFormat::Markdown => Ok(to_markdown(document, &Fixes::new())),
        ExportFormat::Json => {
            serde_json::to_string_pretty(document).map_err(|e| AppError::Io(e.to_string()))
        }
    }
}

fn default_file_name(document_name: &str, format: ExportFormat) -> String {
    // Only ".pdf" comes off: a renamed document may have dots of its own.
    let stem = match document_name.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("pdf") => stem,
        _ => document_name,
    };
    format!("{stem}.{}", format.extension())
}

/// Refuses a path whose extension is not the format's, so an export cannot replace
/// some other kind of file.
fn write_export(path: &Path, format: ExportFormat, text: &str) -> Result<(), AppError> {
    let matches = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()));
    if !matches {
        return Err(AppError::Invalid(format!(
            "The file name must end in .{}",
            format.extension()
        )));
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// The one language table, so the UI cannot drift from what core accepts.
#[tauri::command]
pub fn languages() -> Vec<LanguageInfo> {
    pagemelt_core::language::languages()
}

#[tauri::command]
pub fn settings(backend: Shared<'_>) -> Settings {
    backend.settings()
}

#[tauri::command]
pub fn save_settings(backend: Shared<'_>, settings: Settings) -> Result<(), AppError> {
    backend.save_settings(settings)
}

#[tauri::command]
pub fn indra_status(backend: Shared<'_>, engine: EngineChoice) -> Result<IndraStatus, AppError> {
    backend.indra_status(engine)
}

/// Downloads an Indra model set after the user asks, emitting `indra-download`.
#[tauri::command]
pub async fn download_indra(
    app: AppHandle,
    backend: Shared<'_>,
    engine: EngineChoice,
) -> Result<(), AppError> {
    let backend = Arc::clone(&backend);
    tauri::async_runtime::spawn_blocking(move || {
        backend.download_indra(engine, &mut |percent| {
            if let Err(e) = (IndraDownload { engine, percent }).emit(&app) {
                eprintln!("could not emit download progress: {e}");
            }
        })
    })
    .await
    .map_err(|e| AppError::Io(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_are_opened() {
        assert!(web_url("https://example.com/a?b").is_ok());
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "/Applications/x.app",
            "mailto:a@b.c",
        ] {
            assert!(web_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_clipboard_without_files_pastes_nothing() {
        let none = pasted(Err(arboard::Error::ContentNotAvailable));
        assert!(none.unwrap().is_empty());
        assert!(pasted(Err(arboard::Error::ClipboardOccupied)).is_err());
        assert_eq!(pasted(Ok(vec!["/a b.pdf".into()])).unwrap(), ["/a b.pdf"]);
    }

    #[test]
    fn export_names_follow_the_pdf_and_the_format() {
        assert_eq!(
            default_file_name("stock.report.pdf", ExportFormat::Markdown),
            "stock.report.md"
        );
        assert_eq!(default_file_name("a.PDF", ExportFormat::Json), "a.json");
        assert_eq!(
            default_file_name("May v1.2", ExportFormat::Json),
            "May v1.2.json"
        );
    }

    #[test]
    fn export_refuses_a_path_with_another_extension() {
        let dir = std::env::temp_dir().join(format!("pagemelt-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for bad in ["x.zshrc", "x", ".zshrc", "x.json"] {
            assert!(write_export(&dir.join(bad), ExportFormat::Markdown, "t").is_err());
            assert!(!dir.join(bad).exists());
        }
        write_export(&dir.join("x.MD"), ExportFormat::Markdown, "t").unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
