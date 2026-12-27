//! The seam between the app shell and the conversion engine.
//!
//! The shell only knows this trait; [`crate::library_backend::LibraryBackend`]
//! implements it over `pagemelt_core::supervisor::Library`.

use std::path::PathBuf;
use std::sync::Arc;

use pagemelt_core::document::{BlockId, CheckReason, Document, DocumentId, PageNumber};

use pagemelt_core::options::EngineChoice;
use pagemelt_core::supervisor::{Folder, FolderContents, FolderId};
use pagemelt_core::worker::ImageSize;

use crate::model::{AppError, DocumentSummary, IndraStatus, JobProgress, Settings};

/// Where a backend reports state changes. The shell throttles what reaches the UI.
pub type ProgressSink = Arc<dyn Fn(JobProgress) + Send + Sync>;

pub trait Backend: Send + Sync {
    /// Every document in the library, in the order they were added.
    fn documents(&self) -> Vec<DocumentSummary>;

    /// Queues PDFs into `folder`. Errors when a path is not a readable PDF;
    /// nothing is queued then.
    fn add_files(
        &self,
        paths: Vec<PathBuf>,
        folder: FolderId,
    ) -> Result<Vec<DocumentSummary>, AppError>;

    /// Default first. The folder and document operations below are those of
    /// `pagemelt_core::supervisor::Library`.
    fn folders(&self) -> Vec<Folder>;
    fn create_folder(&self, name: &str) -> Result<Folder, AppError>;
    fn rename_folder(&self, id: FolderId, name: &str) -> Result<(), AppError>;
    fn delete_folder(&self, id: FolderId, contents: FolderContents) -> Result<(), AppError>;
    fn move_document(&self, id: DocumentId, folder: FolderId) -> Result<(), AppError>;
    fn copy_document(&self, id: DocumentId, folder: FolderId) -> Result<DocumentId, AppError>;
    fn rename_document(&self, id: DocumentId, name: &str) -> Result<(), AppError>;
    fn delete_document(&self, id: DocumentId) -> Result<(), AppError>;

    /// Converts a document again with the current settings, dropping its fixes.
    ///
    /// # Errors
    /// Unknown document, a file that is gone, or Indra models not downloaded.
    fn rerun(&self, id: DocumentId) -> Result<(), AppError>;

    /// The document as the user sees it: fixes applied, confirmed checks removed,
    /// and only the pages converted so far.
    fn document(&self, id: DocumentId) -> Result<Document, AppError>;

    /// A PNG of the page on disk, inside the asset scope of the capability.
    fn page_image(
        &self,
        id: DocumentId,
        page: PageNumber,
        size: ImageSize,
    ) -> Result<PathBuf, AppError>;

    /// Replaces a block's Markdown. The engine output is kept apart (`Fixes`).
    fn save_fix(&self, id: DocumentId, block: BlockId, markdown: String) -> Result<(), AppError>;

    /// Marks the check on `block` as reviewed. Reports the new state through the sink.
    fn confirm_check(&self, id: DocumentId, block: BlockId) -> Result<(), AppError>;

    /// [`pagemelt_core::supervisor::Library::fix_all`]. Reports the new state through the sink.
    fn fix_all(&self, id: DocumentId, reason: CheckReason) -> Result<u32, AppError>;

    /// [`pagemelt_core::supervisor::Library::confirm_all`].
    fn confirm_all(&self, id: DocumentId, reason: CheckReason) -> Result<u32, AppError>;

    fn settings(&self) -> Settings;
    fn save_settings(&self, settings: Settings) -> Result<(), AppError>;

    /// The Indra models `engine` needs.
    ///
    /// # Errors
    /// When `engine` is not an Indra choice.
    fn indra_status(&self, engine: EngineChoice) -> Result<IndraStatus, AppError>;

    /// Downloads them, reporting whole percents. Blocks; call only when the user asked.
    fn download_indra(
        &self,
        engine: EngineChoice,
        percent: &mut dyn FnMut(u8),
    ) -> Result<(), AppError>;

    /// Called as the app exits: no worker process or page image may stay behind.
    fn shutdown(&self);
}
