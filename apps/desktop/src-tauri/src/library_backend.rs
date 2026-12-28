//! The real [`Backend`]: a thin shell over `pagemelt_core::supervisor::Library`,
//! which converts and renders in worker processes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use pagemelt_core::document::{BlockId, CheckReason, Document, DocumentId, PageNumber};
use pagemelt_core::indra::{self, Variant};
use pagemelt_core::options::{ConvertOptions, EngineChoice};
use pagemelt_core::supervisor::{
    Folder, FolderContents, FolderId, Library, LibraryConfig, LibraryError, LibraryEvent,
};
use pagemelt_core::worker::ImageSize;

use crate::backend::{Backend, ProgressSink};
use crate::model::{AppError, DocumentSummary, IndraStatus, JobProgress, Settings};
use crate::settings::SettingsStore;

/// Where the worker, the OCR models and PDFium are.
///
/// The worker sits next to this program: cargo builds it into the same target
/// folder (`cargo build -p pagemelt-worker`, which `tauri dev` runs first) and
/// Tauri puts a sidecar there in a bundle. Models come from the workspace in
/// debug builds and from the bundle's resources in release builds.
/// `PAGEMELT_WORKER` and `PAGEMELT_MODELS` override both.
///
/// Release bundles are made by `scripts/bundle-macos.sh`, which also puts PDFium
/// in the resources.
///
/// # Errors
/// When this program's own path cannot be read.
pub fn config(resource_dir: &Path) -> std::io::Result<LibraryConfig> {
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let worker = match env("PAGEMELT_WORKER") {
        Some(path) => path,
        None => std::env::current_exe()?
            .with_file_name(format!("pagemelt-worker{}", std::env::consts::EXE_SUFFIX)),
    };
    let models = env("PAGEMELT_MODELS").unwrap_or_else(|| {
        if cfg!(debug_assertions) {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../models")
        } else {
            resource_dir.join("models")
        }
    });
    let mut config = LibraryConfig::new(worker, models);
    if !cfg!(debug_assertions) {
        // Without this the worker looks for the copy in the build machine's cache.
        config.worker_env.push((
            "PDFIUM_LIB_PATH".into(),
            resource_dir.to_string_lossy().into_owned(),
        ));
    }
    Ok(config)
}

#[derive(Debug)]
pub struct LibraryBackend {
    library: Library,
    cache_dir: PathBuf,
    indra_models: PathBuf,
    /// Two downloads at once would write the same files.
    downloading: AtomicBool,
    settings: SettingsStore,
}

impl LibraryBackend {
    /// # Errors
    /// [`LibraryError::Storage`] when the saved library cannot be read.
    pub fn start(
        config: LibraryConfig,
        cache_dir: PathBuf,
        library_dir: &Path,
        // Downloads go in the data folder: the system may empty the cache.
        indra_models: PathBuf,
        settings: SettingsStore,
        sink: ProgressSink,
    ) -> Result<Self, LibraryError> {
        // Page images of earlier sessions are private and no longer reachable.
        remove_page_images(&cache_dir);
        let library = Library::open(config, library_dir, move |event| {
            // Core reports a state after every page, so page events add nothing here.
            if let LibraryEvent::State { id, state } = event {
                eprintln!("document {}: {state:?}", id.0);
                sink(JobProgress { id, state });
            }
        })?;
        Ok(Self {
            library,
            cache_dir,
            indra_models,
            downloading: AtomicBool::new(false),
            settings,
        })
    }

    /// The options of the current settings.
    ///
    /// # Errors
    /// [`AppError::Invalid`] when they need Indra models that are not downloaded.
    fn options(&self) -> Result<ConvertOptions, AppError> {
        let options = self
            .settings
            .get()
            .convert_options(self.indra_models.clone());
        if let Some(variant) = options.engine.indra()
            && !indra::installed(&variant.dir(&self.indra_models), variant)
        {
            return Err(AppError::Invalid(indra::NOT_DOWNLOADED.into()));
        }
        Ok(options)
    }

    fn summary_list(&self) -> Vec<DocumentSummary> {
        self.library
            .overview()
            .into_iter()
            .map(|d| DocumentSummary {
                id: d.id,
                name: d.name,
                folder: d.folder,
                pages: d.pages,
                state: d.state,
                check_pages: d.check_pages,
                engine: d.engine,
                edited: d.edited,
                elapsed_ms: d.elapsed_ms,
                failed_pages: d.failed_pages,
            })
            .collect()
    }
}

fn remove_page_images(cache_dir: &Path) {
    let dir = cache_dir.join("pages");
    if let Err(e) = std::fs::remove_dir_all(&dir)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("could not remove old page images: {e}");
    }
}

impl From<LibraryError> for AppError {
    fn from(e: LibraryError) -> Self {
        match e {
            LibraryError::UnknownDocument(_) => Self::NotFound,
            LibraryError::Render { .. } | LibraryError::Storage(_) => Self::Io(e.to_string()),
            _ => Self::Invalid(e.to_string()),
        }
    }
}

fn indra_variant(engine: EngineChoice) -> Result<Variant, AppError> {
    engine
        .indra()
        .ok_or_else(|| AppError::Invalid("Choose an Indra engine first".into()))
}

impl Backend for LibraryBackend {
    fn documents(&self) -> Vec<DocumentSummary> {
        self.summary_list()
    }

    fn add_files(
        &self,
        paths: Vec<PathBuf>,
        folder: FolderId,
    ) -> Result<Vec<DocumentSummary>, AppError> {
        let options = self.options()?;
        let added = self.library.add_all_to(paths, &options, folder)?;
        let mut list = self.summary_list();
        list.retain(|d| added.contains(&d.id));
        Ok(list)
    }

    fn folders(&self) -> Vec<Folder> {
        self.library.folders()
    }

    fn create_folder(&self, name: &str) -> Result<Folder, AppError> {
        Ok(self.library.create_folder(name)?)
    }

    fn rename_folder(&self, id: FolderId, name: &str) -> Result<(), AppError> {
        Ok(self.library.rename_folder(id, name)?)
    }

    fn delete_folder(&self, id: FolderId, contents: FolderContents) -> Result<(), AppError> {
        Ok(self.library.delete_folder(id, contents)?)
    }

    fn move_document(&self, id: DocumentId, folder: FolderId) -> Result<(), AppError> {
        Ok(self.library.move_document(id, folder)?)
    }

    fn copy_document(&self, id: DocumentId, folder: FolderId) -> Result<DocumentId, AppError> {
        Ok(self.library.copy_document(id, folder)?)
    }

    fn rename_document(&self, id: DocumentId, name: &str) -> Result<(), AppError> {
        Ok(self.library.rename_document(id, name)?)
    }

    fn delete_document(&self, id: DocumentId) -> Result<(), AppError> {
        Ok(self.library.delete_document(id)?)
    }

    fn document(&self, id: DocumentId) -> Result<Document, AppError> {
        self.library.view(id).ok_or(AppError::NotFound)
    }

    fn rerun(&self, id: DocumentId) -> Result<(), AppError> {
        Ok(self.library.rerun(id, &self.options()?)?)
    }

    fn page_image(
        &self,
        id: DocumentId,
        page: PageNumber,
        size: ImageSize,
    ) -> Result<PathBuf, AppError> {
        Ok(self.library.page_image(id, page, size, &self.cache_dir)?)
    }

    fn save_fix(&self, id: DocumentId, block: BlockId, markdown: String) -> Result<(), AppError> {
        Ok(self.library.save_fix(id, block, markdown)?)
    }

    fn confirm_check(&self, id: DocumentId, block: BlockId) -> Result<(), AppError> {
        Ok(self.library.confirm_check(id, block)?)
    }

    fn fix_all(&self, id: DocumentId, reason: CheckReason) -> Result<u32, AppError> {
        Ok(self.library.fix_all(id, reason)?)
    }

    fn confirm_all(&self, id: DocumentId, reason: CheckReason) -> Result<u32, AppError> {
        Ok(self.library.confirm_all(id, reason)?)
    }

    fn settings(&self) -> Settings {
        self.settings.get()
    }

    fn save_settings(&self, settings: Settings) -> Result<(), AppError> {
        self.settings.save(settings)
    }

    fn indra_status(&self, engine: EngineChoice) -> Result<IndraStatus, AppError> {
        let variant = indra_variant(engine)?;
        Ok(IndraStatus {
            installed: indra::installed(&variant.dir(&self.indra_models), variant),
            bytes: variant.bytes(),
        })
    }

    fn download_indra(
        &self,
        engine: EngineChoice,
        percent: &mut dyn FnMut(u8),
    ) -> Result<(), AppError> {
        let variant = indra_variant(engine)?;
        if self.downloading.swap(true, Ordering::SeqCst) {
            return Err(AppError::Invalid("A download is already running".into()));
        }
        let mut last = None;
        let result = indra::download(
            &variant.dir(&self.indra_models),
            variant,
            &mut |done, total| {
                let now = (done * 100 / total.max(1)).min(100) as u8;
                if last.replace(now) != Some(now) {
                    percent(now);
                }
            },
        );
        self.downloading.store(false, Ordering::SeqCst);
        result.map_err(|e| AppError::Io(e.to_string()))
    }

    fn shutdown(&self) {
        self.library.shutdown();
        remove_page_images(&self.cache_dir);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_bad_path_queues_nothing_and_unknown_documents_are_not_found() {
        let dir = std::env::temp_dir().join(format!("pagemelt-backend-{}", std::process::id()));
        let backend = LibraryBackend::start(
            LibraryConfig::new("no-worker".into(), dir.clone()),
            dir.clone(),
            &dir.join("library"),
            dir.join("indra-models"),
            SettingsStore::load(&dir, &dir),
            Arc::new(|_| {}),
        )
        .unwrap();
        let refused = backend.add_files(vec!["notes.txt".into()], FolderId::DEFAULT);
        assert!(matches!(refused, Err(AppError::Invalid(m)) if m == "notes.txt is not a PDF"));
        // Pasted and dropped paths take this way in: the name alone is not enough.
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("fake.pdf");
        std::fs::write(&fake, "not really").unwrap();
        let refused = backend.add_files(vec![fake], FolderId::DEFAULT);
        assert!(matches!(refused, Err(AppError::Invalid(m)) if m == "fake.pdf is not a PDF"));
        assert!(backend.documents().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(
            backend.document(DocumentId(99)),
            Err(AppError::NotFound)
        ));
    }

    #[test]
    fn indra_needs_its_models_before_a_file_is_queued() {
        let dir = std::env::temp_dir().join(format!("pagemelt-no-indra-{}", std::process::id()));
        let backend = LibraryBackend::start(
            LibraryConfig::new("no-worker".into(), dir.clone()),
            dir.clone(),
            &dir.join("library"),
            dir.join("indra-models"),
            SettingsStore::load(&dir, &dir),
            Arc::new(|_| {}),
        )
        .unwrap();
        let status = backend.indra_status(EngineChoice::IndraTiny).unwrap();
        assert!(!status.installed && status.bytes > 0);
        assert!(backend.indra_status(EngineChoice::Auto).is_err());
        let mut settings = backend.settings();
        settings.engine = EngineChoice::IndraTiny;
        backend.save_settings(settings).unwrap();
        let refused = backend.add_files(vec!["a.pdf".into()], FolderId::DEFAULT);
        assert!(matches!(refused, Err(AppError::Invalid(m)) if m == indra::NOT_DOWNLOADED));
        let refused = backend.rerun(DocumentId(1));
        assert!(matches!(refused, Err(AppError::Invalid(m)) if m == indra::NOT_DOWNLOADED));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
