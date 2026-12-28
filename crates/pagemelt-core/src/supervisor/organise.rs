//! Folders, and moving, copying, renaming and removing documents.
//!
//! Folders are a flat list of names over the library; nothing here creates,
//! moves or deletes anything where the user's PDFs are.

use serde::{Deserialize, Serialize};

use super::{DocState, Job, Library, LibraryError, LibraryEvent, Shared, job_id};
use crate::document::{DocumentId, JobState};
use crate::limits;

/// Longest folder or document name, in characters.
const MAX_NAME: usize = 255;
const DEFAULT_NAME: &str = "Default";

/// Identifies a folder. [`FolderId::DEFAULT`] always exists.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FolderId(pub u64);

impl FolderId {
    /// Where new documents go. It cannot be renamed or deleted.
    pub const DEFAULT: Self = Self(0);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Folder {
    pub id: FolderId,
    pub name: String,
}

/// What becomes of a folder's documents when the folder is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum FolderContents {
    MoveToDefault,
    Delete,
}

impl Library {
    /// Every folder: Default first, then the user's in the order they were made.
    pub fn folders(&self) -> Vec<Folder> {
        let default = Folder {
            id: FolderId::DEFAULT,
            name: DEFAULT_NAME.into(),
        };
        std::iter::once(default)
            .chain(self.shared.lock().folders.iter().cloned())
            .collect()
    }

    /// Makes a folder. Its name is trimmed.
    ///
    /// # Errors
    /// [`LibraryError::InvalidName`], [`LibraryError::NameTaken`] (ignoring
    /// case, "Default" included), [`LibraryError::Storage`].
    pub fn create_folder(&self, name: &str) -> Result<Folder, LibraryError> {
        let name = valid_name(name)?;
        let folder = {
            let mut inner = self.shared.lock();
            free_name(&inner.folders, &name, None)?;
            let last = inner.folders.iter().map(|f| f.id.0).max().unwrap_or(0);
            let folder = Folder {
                id: FolderId(last + 1),
                name,
            };
            inner.folders.push(folder.clone());
            folder
        };
        self.shared.save_index()?;
        Ok(folder)
    }

    /// # Errors
    /// [`LibraryError::DefaultFolder`], [`LibraryError::UnknownFolder`], and
    /// those of [`Library::create_folder`].
    pub fn rename_folder(&self, id: FolderId, name: &str) -> Result<(), LibraryError> {
        if id == FolderId::DEFAULT {
            return Err(LibraryError::DefaultFolder);
        }
        let name = valid_name(name)?;
        {
            let mut inner = self.shared.lock();
            free_name(&inner.folders, &name, Some(id))?;
            inner
                .folders
                .iter_mut()
                .find(|f| f.id == id)
                .ok_or(LibraryError::UnknownFolder)?
                .name = name;
        }
        self.shared.save_index()
    }

    /// Deletes a folder, moving its documents to Default or removing them.
    ///
    /// # Errors
    /// [`LibraryError::DefaultFolder`], [`LibraryError::UnknownFolder`],
    /// [`LibraryError::Storage`].
    pub fn delete_folder(
        &self,
        id: FolderId,
        contents: FolderContents,
    ) -> Result<(), LibraryError> {
        if id == FolderId::DEFAULT {
            return Err(LibraryError::DefaultFolder);
        }
        let removed = {
            let mut inner = self.shared.lock();
            let before = inner.folders.len();
            inner.folders.retain(|f| f.id != id);
            if inner.folders.len() == before {
                return Err(LibraryError::UnknownFolder);
            }
            let held: Vec<DocumentId> = inner
                .docs
                .iter()
                .filter(|(_, d)| d.folder == id)
                .map(|(&doc, _)| doc)
                .collect();
            match contents {
                FolderContents::MoveToDefault => {
                    for doc in &held {
                        if let Some(doc) = inner.docs.get_mut(doc) {
                            doc.folder = FolderId::DEFAULT;
                        }
                    }
                    vec![]
                }
                FolderContents::Delete => {
                    for &doc in &held {
                        inner.remove(doc);
                    }
                    held
                }
            }
        };
        self.shared.save_index()?;
        removed
            .into_iter()
            .try_for_each(|doc| self.shared.save_doc(doc))
    }

    /// Puts a document in another folder. Conversion, if any, carries on.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::UnknownFolder`],
    /// [`LibraryError::Storage`].
    pub fn move_document(&self, id: DocumentId, folder: FolderId) -> Result<(), LibraryError> {
        {
            let mut inner = self.shared.lock();
            inner.require_folder(folder)?;
            inner
                .docs
                .get_mut(&id)
                .ok_or(LibraryError::UnknownDocument(id))?
                .folder = folder;
        }
        self.shared.save_index()
    }

    /// Makes an independent entry for the same PDF, with its own fixes and
    /// confirmations. The file itself is not copied. A copy of a document that
    /// has not finished converting is queued and converted itself.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::UnknownFolder`],
    /// [`LibraryError::QueueFull`], [`LibraryError::Storage`].
    pub fn copy_document(
        &self,
        id: DocumentId,
        folder: FolderId,
    ) -> Result<DocumentId, LibraryError> {
        let (copy, state) = {
            let mut inner = self.shared.lock();
            inner.require_folder(folder)?;
            let source = inner
                .docs
                .get(&id)
                .ok_or(LibraryError::UnknownDocument(id))?;
            let mut doc = source.duplicate();
            doc.folder = folder;
            let unfinished = matches!(doc.state, JobState::Waiting | JobState::Converting { .. });
            if unfinished {
                if inner.queue.len() >= limits::MAX_QUEUE {
                    return Err(LibraryError::QueueFull);
                }
                doc.state = JobState::Waiting;
                doc.pages.clear();
                doc.failed.clear();
                doc.total = 0;
                doc.elapsed_ms = None;
            }
            let copy = DocumentId(inner.next_id);
            inner.next_id += 1;
            let state = doc.state.clone();
            inner.docs.insert(copy, doc);
            if unfinished {
                inner.queue.push_back(Job::Whole(copy));
            }
            (copy, state)
        };
        self.shared.wake.notify_all();
        (self.shared.callback)(LibraryEvent::State { id: copy, state });
        self.shared.save_doc(copy)?;
        self.shared.save_index()?;
        Ok(copy)
    }

    /// Changes the name shown for a document. The PDF keeps its file name.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::InvalidName`],
    /// [`LibraryError::Storage`].
    pub fn rename_document(&self, id: DocumentId, name: &str) -> Result<(), LibraryError> {
        let name = valid_name(name)?;
        self.shared
            .lock()
            .docs
            .get_mut(&id)
            .ok_or(LibraryError::UnknownDocument(id))?
            .name = Some(name);
        self.shared.save_index()
    }

    /// Removes a document from the library, stopping its conversion first. The
    /// PDF on disk is never touched.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::Storage`].
    pub fn delete_document(&self, id: DocumentId) -> Result<(), LibraryError> {
        if !self.shared.lock().remove(id) {
            return Err(LibraryError::UnknownDocument(id));
        }
        Shared::log_unsaved(self.shared.save_doc(id));
        self.shared.save_index()
    }
}

impl super::Inner {
    pub(super) fn require_folder(&self, id: FolderId) -> Result<(), LibraryError> {
        if id == FolderId::DEFAULT || self.folders.iter().any(|f| f.id == id) {
            Ok(())
        } else {
            Err(LibraryError::UnknownFolder)
        }
    }

    /// Forgets a document and stops whatever is queued or running for it.
    fn remove(&mut self, id: DocumentId) -> bool {
        if self.docs.remove(&id).is_none() {
            return false;
        }
        self.queue.retain(|job| job_id(job) != id);
        if self.running.is_some_and(|(running, _)| running == id) {
            self.cancel_running = true;
        }
        true
    }
}

impl DocState {
    fn duplicate(&self) -> Self {
        Self {
            path: self.path.clone(),
            options: self.options.clone(),
            folder: self.folder,
            name: self.name.clone(),
            pages: self.pages.clone(),
            failed: self.failed.clone(),
            state: self.state.clone(),
            total: self.total,
            run: 0,
            fixes: self.fixes.clone(),
            confirmed: self.confirmed.clone(),
            dismissed: self.dismissed.clone(),
            elapsed_ms: self.elapsed_ms,
        }
    }
}

fn valid_name(name: &str) -> Result<String, LibraryError> {
    let name = name.trim();
    let bad = |c: char| c.is_control() || c == '/' || c == '\\';
    if name.is_empty() || name.chars().count() > MAX_NAME || name.contains(bad) {
        return Err(LibraryError::InvalidName);
    }
    Ok(name.to_owned())
}

/// `renaming` may keep its own name in another case.
fn free_name(
    folders: &[Folder],
    name: &str,
    renaming: Option<FolderId>,
) -> Result<(), LibraryError> {
    let wanted = name.to_lowercase();
    let taken = wanted == DEFAULT_NAME.to_lowercase()
        || folders
            .iter()
            .any(|f| Some(f.id) != renaming && f.name.to_lowercase() == wanted);
    if taken {
        Err(LibraryError::NameTaken(name.to_owned()))
    } else {
        Ok(())
    }
}
