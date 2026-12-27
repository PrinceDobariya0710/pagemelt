//! The library on disk: `library.json` (folders and which documents are in them)
//! and one `docs/<id>.json` per document (converted pages, fixes, confirmations),
//! so editing one document does not rewrite the text of all of them.
//!
//! Every file is replaced by rename, so a crash leaves the old or the new version.
// shortcut: two running copies of the app would overwrite each other's library;
// add a lock file (or single-instance) before shipping on Windows and Linux.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{DocState, Folder, FolderId, Inner, Job, LibraryError, Shared};
use crate::document::{BlockId, CheckReason, DocumentId, JobState, Page};

#[derive(Serialize, Deserialize)]
struct Index {
    folders: Vec<Folder>,
    documents: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    id: DocumentId,
    folder: FolderId,
    name: Option<String>,
    path: PathBuf,
    /// Loose, so options a later version cannot read fall back to the defaults
    /// instead of losing the library.
    options: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
struct Content {
    state: JobState,
    total: u32,
    pages: Vec<Page>,
    failed: BTreeMap<u32, String>,
    fixes: Vec<(BlockId, String)>,
    confirmed: BTreeSet<BlockId>,
    /// Missing in files saved by earlier versions.
    #[serde(default)]
    dismissed: BTreeSet<(BlockId, CheckReason)>,
    /// Missing in files saved by earlier versions.
    #[serde(default)]
    elapsed_ms: Option<u64>,
}

#[derive(Debug)]
pub(super) struct Store {
    dir: PathBuf,
    /// Held from snapshot to rename, so an older snapshot never lands last.
    writing: Mutex<()>,
}

impl Store {
    fn index(&self) -> PathBuf {
        self.dir.join("library.json")
    }

    fn content(&self, id: DocumentId) -> PathBuf {
        self.dir.join("docs").join(format!("{}.json", id.0))
    }

    /// Reads the library in `dir`, queueing again every document whose
    /// conversion had not finished. A damaged file is set aside as `*.bad`.
    pub(super) fn load(dir: &Path) -> Result<(Self, Inner), LibraryError> {
        private_dir(dir).map_err(storage)?;
        private_dir(&dir.join("docs")).map_err(storage)?;
        let store = Self {
            dir: dir.to_owned(),
            writing: Mutex::new(()),
        };
        let mut inner = Inner::default();
        let Some(index) = read::<Index>(&store.index())? else {
            return Ok((store, inner));
        };
        inner.folders = index.folders;
        for entry in index.documents {
            let options = serde_json::from_value(entry.options).unwrap_or_default();
            let mut doc = DocState::new(entry.path, options);
            doc.folder = entry.folder;
            doc.name = entry.name;
            if let Some(content) = read::<Content>(&store.content(entry.id))? {
                doc.fixes = content.fixes.into_iter().collect();
                doc.confirmed = content.confirmed;
                doc.dismissed = content.dismissed;
                if !matches!(
                    content.state,
                    JobState::Waiting | JobState::Converting { .. }
                ) {
                    doc.state = content.state;
                    doc.total = content.total;
                    doc.pages = content.pages.into_iter().map(|p| (p.number, p)).collect();
                    doc.failed = content.failed;
                    doc.elapsed_ms = content.elapsed_ms;
                }
            }
            if doc.state == JobState::Waiting {
                inner.queue.push_back(Job::Whole(entry.id));
            }
            inner.next_id = inner.next_id.max(entry.id.0 + 1);
            inner.docs.insert(entry.id, doc);
        }
        Ok((store, inner))
    }
}

impl Shared {
    /// Writes folders and membership. Does nothing for a library kept in memory.
    pub(super) fn save_index(&self) -> Result<(), LibraryError> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let _writing = store.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let json = {
            let inner = self.lock();
            let documents = inner
                .docs
                .iter()
                .map(|(&id, doc)| Entry {
                    id,
                    folder: doc.folder,
                    name: doc.name.clone(),
                    path: doc.path.clone(),
                    options: serde_json::to_value(&doc.options).unwrap_or_default(),
                })
                .collect();
            serde_json::to_vec(&Index {
                folders: inner.folders.clone(),
                documents,
            })
        };
        write_atomic(&store.index(), &json.map_err(storage)?).map_err(storage)
    }

    /// Writes one document's content, or removes it when the document is gone.
    pub(super) fn save_doc(&self, id: DocumentId) -> Result<(), LibraryError> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let _writing = store.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let json = self.lock().docs.get(&id).map(|doc| {
            serde_json::to_vec(&Content {
                state: doc.state.clone(),
                total: doc.total,
                pages: doc.pages.values().cloned().collect(),
                failed: doc.failed.clone(),
                fixes: doc.fixes.iter().map(|(b, t)| (*b, t.clone())).collect(),
                confirmed: doc.confirmed.clone(),
                dismissed: doc.dismissed.clone(),
                elapsed_ms: doc.elapsed_ms,
            })
        });
        let path = store.content(id);
        match json {
            Some(json) => write_atomic(&path, &json.map_err(storage)?).map_err(storage),
            None => match std::fs::remove_file(path) {
                Err(e) if e.kind() != ErrorKind::NotFound => Err(storage(e)),
                _ => Ok(()),
            },
        }
    }

    /// For writes nobody is waiting on: a queued or converted document stays
    /// usable, and the next successful write catches up.
    pub(super) fn log_unsaved(result: Result<(), LibraryError>) {
        if let Err(e) = result {
            eprintln!("{e}");
        }
    }
}

fn storage(e: impl std::fmt::Display) -> LibraryError {
    LibraryError::Storage(e.to_string())
}

/// `None` when there is no file, or when it is damaged and has been set aside.
fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, LibraryError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(storage(e)),
    };
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(Some(value)),
        Err(e) => {
            let aside = path.with_extension("json.bad");
            eprintln!(
                "{} is damaged ({e}); kept as {}",
                path.display(),
                aside.display()
            );
            std::fs::rename(path, aside).map_err(storage)?;
            Ok(None)
        }
    }
}

/// Creates `dir` for its owner only, and closes it to others if it already exists.
fn private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("tmp");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Document text: only its owner may read it. Windows' AppData ACL does this.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&part)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(part, path)
}
