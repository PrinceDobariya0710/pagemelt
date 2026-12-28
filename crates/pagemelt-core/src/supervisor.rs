//! Runs documents through a worker child process, one document at a time.
//!
//! A bad file can hang, crash or bloat the worker; the supervisor then kills the
//! whole process tree, marks the page failed, keeps every finished page and
//! carries on with a fresh worker. Nothing here panics on worker misbehaviour.

mod organise;
mod store;

pub use organise::{Folder, FolderContents, FolderId};
use store::Store;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use process_wrap::std::{ChildWrapper, CommandWrap};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::checks;
use crate::document::{
    BlockId, Check, CheckReason, Document, DocumentId, Fixes, JobState, Page, PageNumber,
};
use crate::engine::require_pdf;
use crate::limits;
use crate::options::{ConvertOptions, EngineChoice};
use crate::worker::{Event, ImageSize, Request};

/// How often the worker's memory use is read.
const POLL: Duration = Duration::from_millis(500);
/// Worker deaths in a row (no page finished between) before the document gives up.
const MAX_CONSECUTIVE_DEATHS: u32 = 3;
/// Events buffered between the worker's stdout reader and the supervisor.
const EVENT_BUFFER: usize = 16;
/// Extra time for a new worker's first event: starting a process and opening a
/// document is not a hung page (a first run can be slow while the OS scans the binary).
const STARTUP_GRACE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct LibraryConfig {
    pub worker_exe: PathBuf,
    pub models: PathBuf,
    /// No event for this long and the worker is killed.
    pub page_timeout: Duration,
    /// Worker resident memory above this and the worker is killed.
    pub max_worker_bytes: u64,
    /// Documents per worker before it is replaced.
    pub worker_documents: u32,
    /// Extra environment for the worker process.
    pub worker_env: Vec<(String, String)>,
}

impl LibraryConfig {
    pub fn new(worker_exe: PathBuf, models: PathBuf) -> Self {
        Self {
            worker_exe,
            models,
            page_timeout: Duration::from_secs(limits::PAGE_TIMEOUT_SECS),
            max_worker_bytes: 1_500_000_000,
            worker_documents: limits::WORKER_DOCUMENTS,
            worker_env: vec![],
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("the queue is full ({} documents)", limits::MAX_QUEUE)]
    QueueFull,
    #[error("no such document")]
    UnknownDocument(DocumentId),
    #[error("page {0} has not failed, so there is nothing to retry")]
    NothingToRetry(u32),
    #[error("block {} of page {} does not exist", .0.index + 1, .0.page.get())]
    UnknownBlock(BlockId),
    #[error("only currency sign checks can be fixed all at once")]
    NoBulkFix(CheckReason),
    #[error("{0} is not a PDF")]
    NotAPdf(String),
    #[error("no such folder")]
    UnknownFolder,
    #[error("the Default folder cannot be renamed or deleted")]
    DefaultFolder,
    #[error("a name needs 1 to 255 characters, without slashes")]
    InvalidName,
    #[error("there is already a folder called {0}")]
    NameTaken(String),
    #[error("the library could not be saved or read: {0}")]
    Storage(String),
    #[error("page {} could not be shown: {reason}", .page.get())]
    Render { page: PageNumber, reason: String },
}

/// One row of a document list, built without copying any page.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentOverview {
    pub id: DocumentId,
    pub path: PathBuf,
    /// The name the user gave it, else the PDF's file name.
    pub name: String,
    pub folder: FolderId,
    /// Pages in the document; 0 until a worker has opened it.
    pub pages: u32,
    pub state: JobState,
    /// Pages with an open check, in order, without repeats.
    pub check_pages: Vec<u32>,
    /// The engine choice the document was converted with.
    pub engine: EngineChoice,
    /// The user has fixes or confirmed or ignored checks, which [`Library::rerun`] would drop.
    pub edited: bool,
    /// Time spent converting, retried pages included. `None` until a conversion
    /// job has ended, and for documents saved before it was recorded.
    pub elapsed_ms: Option<u64>,
    /// Pages that could not be converted.
    pub failed_pages: u32,
}

/// Progress, delivered to the callback given to [`Library::new`].
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryEvent {
    State {
        id: DocumentId,
        state: JobState,
    },
    /// A page was finished; it is already part of [`Library::document`].
    Page {
        id: DocumentId,
        page: Page,
    },
}

type Callback = Arc<dyn Fn(LibraryEvent) + Send + Sync>;

enum Job {
    Whole(DocumentId),
    Retry(DocumentId, u32),
}

struct DocState {
    path: PathBuf,
    options: ConvertOptions,
    folder: FolderId,
    /// Set by a rename; `None` shows the file name.
    name: Option<String>,
    pages: BTreeMap<PageNumber, Page>,
    failed: BTreeMap<u32, String>,
    state: JobState,
    total: u32,
    /// Counts reruns, so a job started before one can no longer write here.
    run: u32,
    /// Kept apart from engine output so a retry never loses them.
    fixes: Fixes,
    confirmed: BTreeSet<BlockId>,
    /// Checks resolved in bulk, per reason, so the block's other checks stay open.
    dismissed: BTreeSet<(BlockId, CheckReason)>,
    /// See [`DocumentOverview::elapsed_ms`].
    elapsed_ms: Option<u64>,
}

impl DocState {
    fn new(path: PathBuf, options: ConvertOptions) -> Self {
        Self {
            path,
            options,
            folder: FolderId::DEFAULT,
            name: None,
            run: 0,
            pages: BTreeMap::new(),
            failed: BTreeMap::new(),
            state: JobState::Waiting,
            total: 0,
            fixes: Fixes::new(),
            confirmed: BTreeSet::new(),
            dismissed: BTreeSet::new(),
            elapsed_ms: None,
        }
    }

    fn open_checks(&self) -> impl Iterator<Item = &Check> {
        self.pages
            .values()
            .flat_map(|p| &p.checks)
            .filter(|c| self.is_open(c))
    }

    fn is_open(&self, check: &Check) -> bool {
        !self.confirmed.contains(&check.block)
            && !self.dismissed.contains(&(check.block, check.reason))
    }

    /// Blocks with an open check. A block with two reasons counts once, as review shows it.
    fn open_blocks(&self) -> usize {
        self.open_checks()
            .map(|c| c.block)
            .collect::<BTreeSet<_>>()
            .len()
    }

    fn has_block(&self, block: BlockId) -> bool {
        self.pages
            .get(&block.page)
            .is_some_and(|p| (block.index as usize) < p.blocks.len())
    }
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    queue: VecDeque<Job>,
    docs: BTreeMap<DocumentId, DocState>,
    /// The user's folders; Default is implied.
    folders: Vec<Folder>,
    paused: bool,
    shutdown: bool,
    /// The document being converted and its `run` when that job started.
    running: Option<(DocumentId, u32)>,
    cancel_running: bool,
}

impl Inner {
    /// Where the running job writes; `None` once a rerun has replaced its document.
    fn running_doc(&mut self) -> Option<(DocumentId, &mut DocState)> {
        let (id, run) = self.running?;
        let doc = self.docs.get_mut(&id).filter(|d| d.run == run)?;
        Some((id, doc))
    }
}

struct Shared {
    inner: Mutex<Inner>,
    wake: Condvar,
    callback: Callback,
    /// `None` keeps the library in memory only.
    store: Option<Store>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_state(&self, id: DocumentId, state: JobState) {
        if let Some(doc) = self.lock().docs.get_mut(&id) {
            doc.state = state.clone();
        }
        (self.callback)(LibraryEvent::State { id, state });
    }

    /// Records and reports the running job's state, unless it has been replaced.
    fn report_running(&self, state: JobState) {
        let mut inner = self.lock();
        let Some((id, doc)) = inner.running_doc() else {
            return;
        };
        doc.state = state.clone();
        drop(inner);
        (self.callback)(LibraryEvent::State { id, state });
    }
}

/// A queue of documents converted by one worker process at a time. Dropping it
/// stops the worker and its children.
#[derive(Debug)]
pub struct Library {
    shared: Arc<Shared>,
    config: LibraryConfig,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// The render worker, kept so a long document is parsed once, not per page image.
    /// Holding the lock also means one render at a time.
    render: Mutex<Option<Renderer>>,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Renderer")
    }
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shared")
    }
}

impl Library {
    /// A library kept in memory only. Starts the supervisor thread. `on_event` runs on library threads and must
    /// not block for long; the worker waits on nothing it does.
    pub fn new(
        config: LibraryConfig,
        on_event: impl Fn(LibraryEvent) + Send + Sync + 'static,
    ) -> Self {
        Self::start(config, Arc::new(on_event), Inner::default(), None)
    }

    /// The library saved in `dir`, created when there is none. Folders, documents,
    /// fixes and finished pages come back; unfinished documents convert again.
    ///
    /// # Errors
    /// [`LibraryError::Storage`] when `dir` cannot be read or written.
    pub fn open(
        config: LibraryConfig,
        dir: &Path,
        on_event: impl Fn(LibraryEvent) + Send + Sync + 'static,
    ) -> Result<Self, LibraryError> {
        let (store, inner) = Store::load(dir)?;
        Ok(Self::start(config, Arc::new(on_event), inner, Some(store)))
    }

    fn start(
        config: LibraryConfig,
        callback: Callback,
        mut inner: Inner,
        store: Option<Store>,
    ) -> Self {
        // Ids start at the clock so files cached under an id by an earlier
        // session are never mistaken for this one's.
        inner.next_id = inner.next_id.max(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
        );
        let shared = Arc::new(Shared {
            inner: Mutex::new(inner),
            wake: Condvar::new(),
            callback,
            store,
        });
        let mut runner = Runner {
            shared: Arc::clone(&shared),
            config: config.clone(),
            worker: None,
            documents_done: 0,
        };
        let thread = std::thread::spawn(move || runner.run());
        Self {
            shared,
            config,
            thread: Mutex::new(Some(thread)),
            render: Mutex::new(None),
        }
    }

    /// Stops the queue and returns once no worker process is left.
    pub fn shutdown(&self) {
        self.shared.lock().shutdown = true;
        self.shared.wake.notify_all();
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(thread) = thread {
            // The thread notices shutdown within one poll and kills the worker.
            let _ = thread.join();
        }
        // A render in flight holds this until its worker is dead.
        *self.render.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Queues a document.
    ///
    /// # Errors
    /// [`LibraryError::QueueFull`] at `limits::MAX_QUEUE` waiting documents.
    pub fn add(&self, path: impl Into<PathBuf>) -> Result<DocumentId, LibraryError> {
        let ids = self.queue(
            vec![path.into()],
            &ConvertOptions::default(),
            FolderId::DEFAULT,
        )?;
        // Invariant: `queue` returns one id per path.
        Ok(ids[0])
    }

    /// Queues files chosen by a person into the Default folder: all of them, or
    /// none when one of them is not a readable PDF or they do not all fit.
    ///
    /// # Errors
    /// [`LibraryError::NotAPdf`] with the file's name, [`LibraryError::QueueFull`].
    pub fn add_all(
        &self,
        paths: Vec<PathBuf>,
        options: &ConvertOptions,
    ) -> Result<Vec<DocumentId>, LibraryError> {
        self.add_all_to(paths, options, FolderId::DEFAULT)
    }

    /// [`Library::add_all`] into a folder the user pointed at.
    ///
    /// # Errors
    /// Those of [`Library::add_all`], and [`LibraryError::UnknownFolder`].
    pub fn add_all_to(
        &self,
        paths: Vec<PathBuf>,
        options: &ConvertOptions,
        folder: FolderId,
    ) -> Result<Vec<DocumentId>, LibraryError> {
        if let Some(bad) = paths.iter().find(|p| require_pdf(p).is_err()) {
            return Err(not_a_pdf(bad));
        }
        self.queue(paths, options, folder)
    }

    fn queue(
        &self,
        paths: Vec<PathBuf>,
        options: &ConvertOptions,
        folder: FolderId,
    ) -> Result<Vec<DocumentId>, LibraryError> {
        let mut inner = self.shared.lock();
        inner.require_folder(folder)?;
        if inner.queue.len() + paths.len() > limits::MAX_QUEUE {
            return Err(LibraryError::QueueFull);
        }
        let ids: Vec<DocumentId> = paths
            .into_iter()
            .map(|path| {
                let id = DocumentId(inner.next_id);
                inner.next_id += 1;
                let mut doc = DocState::new(path, options.clone());
                doc.folder = folder;
                inner.docs.insert(id, doc);
                inner.queue.push_back(Job::Whole(id));
                id
            })
            .collect();
        drop(inner);
        Shared::log_unsaved(self.shared.save_index());
        self.shared.wake.notify_all();
        for &id in &ids {
            (self.shared.callback)(LibraryEvent::State {
                id,
                state: JobState::Waiting,
            });
        }
        Ok(ids)
    }

    /// Replaces a block's Markdown. The engine output is kept as it was.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::UnknownBlock`].
    pub fn save_fix(
        &self,
        id: DocumentId,
        block: BlockId,
        markdown: String,
    ) -> Result<(), LibraryError> {
        let mut inner = self.shared.lock();
        let doc = inner
            .docs
            .get_mut(&id)
            .ok_or(LibraryError::UnknownDocument(id))?;
        if !doc.has_block(block) {
            return Err(LibraryError::UnknownBlock(block));
        }
        doc.fixes.insert(block, markdown);
        drop(inner);
        self.shared.save_doc(id)
    }

    /// Marks the checks on `block` as reviewed and reports the document's state,
    /// which becomes `Ready` when nothing is left to check.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::UnknownBlock`].
    pub fn confirm_check(&self, id: DocumentId, block: BlockId) -> Result<(), LibraryError> {
        let state = {
            let mut inner = self.shared.lock();
            let doc = inner
                .docs
                .get_mut(&id)
                .ok_or(LibraryError::UnknownDocument(id))?;
            if !doc.has_block(block) {
                return Err(LibraryError::UnknownBlock(block));
            }
            doc.confirmed.insert(block);
            if matches!(doc.state, JobState::Check { .. }) {
                doc.state = JobState::finished(doc.open_blocks());
            }
            doc.state.clone()
        };
        (self.shared.callback)(LibraryEvent::State { id, state });
        self.shared.save_doc(id)
    }

    /// Writes `₹` over the stand-in glyphs in every block with an open `reason`
    /// check, on top of the user's fix where there is one, and marks those checks
    /// reviewed. The block's other checks stay open. Returns how many blocks changed.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::NoBulkFix`] unless
    /// `reason` is [`CheckReason::CurrencyGlyph`], [`LibraryError::Storage`].
    pub fn fix_all(&self, id: DocumentId, reason: CheckReason) -> Result<u32, LibraryError> {
        if reason != CheckReason::CurrencyGlyph {
            return Err(LibraryError::NoBulkFix(reason));
        }
        self.resolve_all(id, reason, Some(checks::replace_currency_glyphs))
    }

    /// Marks every open `reason` check reviewed, leaving the text as it is. The
    /// blocks' other checks stay open. Returns how many blocks had such a check.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::Storage`].
    pub fn confirm_all(&self, id: DocumentId, reason: CheckReason) -> Result<u32, LibraryError> {
        self.resolve_all(id, reason, None)
    }

    /// Dismisses every open `reason` check in one save. Counts the blocks `fix`
    /// changed, or without a `fix` the blocks dismissed.
    fn resolve_all(
        &self,
        id: DocumentId,
        reason: CheckReason,
        fix: Option<fn(&str) -> String>,
    ) -> Result<u32, LibraryError> {
        let (count, state) = {
            let mut inner = self.shared.lock();
            let doc = inner
                .docs
                .get_mut(&id)
                .ok_or(LibraryError::UnknownDocument(id))?;
            let blocks: BTreeSet<BlockId> = doc
                .open_checks()
                .filter(|c| c.reason == reason)
                .map(|c| c.block)
                .collect();
            if blocks.is_empty() {
                return Ok(0);
            }
            let mut count = 0;
            for block in blocks {
                if let Some(fix) = fix {
                    let engine_text = doc
                        .pages
                        .get(&block.page)
                        .and_then(|p| p.blocks.get(block.index as usize));
                    let Some(text) = doc.fixes.get(&block).or(engine_text.map(|b| &b.markdown))
                    else {
                        continue;
                    };
                    let fixed = fix(text);
                    if fixed != *text {
                        doc.fixes.insert(block, fixed);
                        count += 1;
                    }
                } else {
                    count += 1;
                }
                doc.dismissed.insert((block, reason));
            }
            if matches!(doc.state, JobState::Check { .. }) {
                doc.state = JobState::finished(doc.open_blocks());
            }
            (count, doc.state.clone())
        };
        (self.shared.callback)(LibraryEvent::State { id, state });
        self.shared.save_doc(id)?;
        Ok(count)
    }

    /// The document as the user sees it: fixes applied, confirmed checks removed,
    /// and only the pages converted so far.
    pub fn view(&self, id: DocumentId) -> Option<Document> {
        let inner = self.shared.lock();
        let doc = inner.docs.get(&id)?;
        let mut pages: Vec<Page> = doc.pages.values().cloned().collect();
        for page in &mut pages {
            page.checks.retain(|c| doc.is_open(c));
            for (index, block) in page.blocks.iter_mut().enumerate() {
                let at = BlockId {
                    page: page.number,
                    index: index as u32,
                };
                if let Some(fixed) = doc.fixes.get(&at) {
                    block.markdown.clone_from(fixed);
                }
            }
        }
        Some(Document {
            id,
            path: doc.path.clone(),
            pages,
        })
    }

    /// Every document of this session, in the order they were added.
    pub fn overview(&self) -> Vec<DocumentOverview> {
        let inner = self.shared.lock();
        inner
            .docs
            .iter()
            .map(|(&id, doc)| {
                let mut check_pages: Vec<u32> =
                    doc.open_checks().map(|c| c.block.page.get()).collect();
                check_pages.dedup();
                DocumentOverview {
                    id,
                    path: doc.path.clone(),
                    name: doc.name.clone().unwrap_or_else(|| file_name(&doc.path)),
                    folder: doc.folder,
                    pages: doc.total,
                    state: doc.state.clone(),
                    check_pages,
                    engine: doc.options.engine,
                    edited: !(doc.fixes.is_empty()
                        && doc.confirmed.is_empty()
                        && doc.dismissed.is_empty()),
                    elapsed_ms: doc.elapsed_ms,
                    failed_pages: doc.failed.len() as u32,
                }
            })
            .collect()
    }

    /// The path of a PNG of the page under `cache_dir/pages`, rendering it in the
    /// render worker when it is not there yet. Blocks while rendering.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::Render`] when the worker
    /// cannot render the page or misbehaves (same limits as conversion).
    pub fn page_image(
        &self,
        id: DocumentId,
        page: PageNumber,
        size: ImageSize,
        cache_dir: &Path,
    ) -> Result<PathBuf, LibraryError> {
        let path = self
            .shared
            .lock()
            .docs
            .get(&id)
            .map(|d| d.path.clone())
            .ok_or(LibraryError::UnknownDocument(id))?;
        let dir = cache_dir.join("pages");
        let suffix = match size {
            ImageSize::Page => "",
            ImageSize::Thumbnail => "-thumb",
        };
        let out = dir.join(format!("{}-{}{suffix}.png", id.0, page.get()));
        // Images appear by rename, so a cached one is whole and needs no lock.
        if out.exists() {
            return Ok(out);
        }
        let mut renderer = self.render.lock().unwrap_or_else(PoisonError::into_inner);
        if out.exists() {
            return Ok(out);
        }
        let part = out.with_extension("part.png");
        std::fs::create_dir_all(&dir)
            .and_then(|()| {
                self.render_in_worker(&mut renderer, path, page, size, part.clone())
                    .map_err(std::io::Error::other)
            })
            .and_then(|()| std::fs::rename(&part, &out))
            .map_err(|e| {
                let _ = std::fs::remove_file(&part);
                LibraryError::Render {
                    page,
                    reason: e.to_string(),
                }
            })?;
        Ok(out)
    }

    /// Leaves the worker in `slot` only when it answered, so a broken one is killed.
    fn render_in_worker(
        &self,
        slot: &mut Option<Renderer>,
        path: PathBuf,
        page: PageNumber,
        size: ImageSize,
        out: PathBuf,
    ) -> Result<(), String> {
        let stopping = || self.shared.lock().shutdown;
        if stopping() {
            return Err("the library is shutting down".into());
        }
        let mut renderer = match slot.take().filter(|r| r.renders < limits::WORKER_RENDERS) {
            Some(renderer) => renderer,
            None => Renderer {
                worker: Worker::spawn(&self.config)
                    .map_err(|e| format!("could not start the worker: {e}"))?,
                renders: 0,
            },
        };
        renderer
            .worker
            .send(&Request::Render {
                path,
                page,
                out,
                size,
            })
            .map_err(|e| format!("worker not accepting work: {e}"))?;
        renderer.renders += 1;
        match renderer.worker.next_event(&self.config, &stopping) {
            Ok(Event::Rendered) => {
                *slot = Some(renderer);
                Ok(())
            }
            Ok(Event::Fatal { reason }) | Err(Stop::Died(reason)) => Err(reason),
            Ok(_) => Err("worker sent an unexpected event".into()),
            Err(Stop::Cancelled) => Err("the library is shutting down".into()),
        }
    }

    /// Stops a waiting or running document; it ends `Failed` with reason "cancelled"
    /// and keeps the pages it finished.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`].
    pub fn cancel(&self, id: DocumentId) -> Result<(), LibraryError> {
        let mut inner = self.shared.lock();
        if !inner.docs.contains_key(&id) {
            return Err(LibraryError::UnknownDocument(id));
        }
        let run = inner.docs[&id].run;
        if inner.running == Some((id, run)) {
            inner.cancel_running = true;
            return Ok(());
        }
        let before = inner.queue.len();
        inner.queue.retain(|job| job_id(job) != id);
        let was_queued = inner.queue.len() != before;
        drop(inner);
        if was_queued {
            self.shared.set_state(id, cancelled());
            Shared::log_unsaved(self.shared.save_doc(id));
        }
        Ok(())
    }

    /// Converts a whole document again with `options`. A job running or queued for
    /// it is stopped, and its pages, checks, fixes and confirmations are dropped,
    /// so ask the user first when [`DocumentOverview::edited`] is true. The
    /// document keeps its id.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::NotAPdf`] when the file
    /// is no longer a readable PDF, [`LibraryError::QueueFull`]. Nothing is
    /// dropped on error.
    pub fn rerun(&self, id: DocumentId, options: &ConvertOptions) -> Result<(), LibraryError> {
        let path = self
            .shared
            .lock()
            .docs
            .get(&id)
            .map(|d| d.path.clone())
            .ok_or(LibraryError::UnknownDocument(id))?;
        // Checked first: results must not be thrown away for a file that has gone.
        require_pdf(&path).map_err(|_| not_a_pdf(&path))?;
        let mut inner = self.shared.lock();
        let others = inner.queue.iter().filter(|job| job_id(job) != id).count();
        if others >= limits::MAX_QUEUE {
            return Err(LibraryError::QueueFull);
        }
        let Some(old) = inner.docs.get(&id) else {
            return Err(LibraryError::UnknownDocument(id));
        };
        let (run, folder, name) = (old.run + 1, old.folder, old.name.clone());
        inner.queue.retain(|job| job_id(job) != id);
        if inner.running.is_some_and(|(running, _)| running == id) {
            inner.cancel_running = true;
        }
        let mut doc = DocState::new(path, options.clone());
        doc.run = run;
        doc.folder = folder;
        doc.name = name;
        inner.docs.insert(id, doc);
        inner.queue.push_back(Job::Whole(id));
        drop(inner);
        // The old pages and fixes must not come back after a restart.
        Shared::log_unsaved(self.shared.save_doc(id));
        Shared::log_unsaved(self.shared.save_index());
        self.shared.wake.notify_all();
        (self.shared.callback)(LibraryEvent::State {
            id,
            state: JobState::Waiting,
        });
        Ok(())
    }

    /// Stops starting new documents; the one running finishes.
    pub fn pause(&self) {
        self.shared.lock().paused = true;
    }

    pub fn resume(&self) {
        self.shared.lock().paused = false;
        self.shared.wake.notify_all();
    }

    /// Converts one failed page again.
    ///
    /// # Errors
    /// [`LibraryError::UnknownDocument`], [`LibraryError::NothingToRetry`] when
    /// the page did not fail, [`LibraryError::QueueFull`].
    pub fn retry_page(&self, id: DocumentId, page: u32) -> Result<(), LibraryError> {
        let mut inner = self.shared.lock();
        let doc = inner
            .docs
            .get(&id)
            .ok_or(LibraryError::UnknownDocument(id))?;
        if !doc.failed.contains_key(&page) {
            return Err(LibraryError::NothingToRetry(page));
        }
        if inner.queue.len() >= limits::MAX_QUEUE {
            return Err(LibraryError::QueueFull);
        }
        inner.queue.push_back(Job::Retry(id, page));
        drop(inner);
        self.shared.wake.notify_all();
        Ok(())
    }

    pub fn state(&self, id: DocumentId) -> Option<JobState> {
        self.shared.lock().docs.get(&id).map(|d| d.state.clone())
    }

    /// The pages finished so far, in page order, as the engines produced them.
    pub fn document(&self, id: DocumentId) -> Option<Document> {
        let inner = self.shared.lock();
        let doc = inner.docs.get(&id)?;
        Some(Document {
            id,
            path: doc.path.clone(),
            pages: doc.pages.values().cloned().collect(),
        })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn not_a_pdf(path: &Path) -> LibraryError {
    LibraryError::NotAPdf(file_name(path))
}

fn job_id(job: &Job) -> DocumentId {
    match job {
        Job::Whole(id) | Job::Retry(id, _) => *id,
    }
}

fn cancelled() -> JobState {
    JobState::Failed {
        page: None,
        reason: "cancelled".into(),
    }
}

struct Renderer {
    worker: Worker,
    renders: u32,
}

/// A running worker process and the stream of what it prints.
struct Worker {
    child: Box<dyn ChildWrapper>,
    events: Receiver<Result<Event, String>>,
    pid: Pid,
    /// No event seen yet: the worker may still be starting up.
    fresh: bool,
    memory: Option<System>,
}

/// Why waiting for a worker gave no event.
enum Stop {
    Cancelled,
    /// The worker misbehaved and has to be killed.
    Died(String),
}

impl Worker {
    fn spawn(config: &LibraryConfig) -> std::io::Result<Self> {
        let mut command = Command::new(&config.worker_exe);
        command
            .envs(config.worker_env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut wrap = CommandWrap::from(command);
        // Own process group (Unix) or Job Object (Windows), so kill takes the whole tree.
        #[cfg(unix)]
        wrap.wrap(process_wrap::std::ProcessGroup::leader());
        #[cfg(windows)]
        wrap.wrap(process_wrap::std::JobObject);
        // CREATE_NO_WINDOW: the desktop app has no console, so Windows would open one per worker.
        #[cfg(windows)]
        wrap.wrap(process_wrap::std::CreationFlags(0x0800_0000));
        let mut child = wrap.spawn()?;
        let pid = Pid::from_u32(child.id());
        let stdout = child
            .stdout()
            .take()
            .ok_or_else(|| std::io::Error::other("worker stdout missing"))?;
        let (tx, events) = mpsc::sync_channel(EVENT_BUFFER);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let item = match read_event_line(&mut reader) {
                    Ok(None) => return,
                    Ok(Some(line)) => serde_json::from_slice(&line)
                        .map_err(|e| format!("worker printed garbage: {e}")),
                    Err(e) => Err(e),
                };
                let stop = item.is_err();
                if tx.send(item).is_err() || stop {
                    return;
                }
            }
        });
        Ok(Self {
            child,
            events,
            pid,
            fresh: true,
            memory: System::new().ok(),
        })
    }

    fn send(&mut self, request: &Request) -> std::io::Result<()> {
        let stdin = self
            .child
            .stdin()
            .as_mut()
            .ok_or_else(|| std::io::Error::other("worker stdin closed"))?;
        let mut line = serde_json::to_string(request).map_err(std::io::Error::other)?;
        line.push('\n');
        stdin.write_all(line.as_bytes())?;
        stdin.flush()
    }

    /// The next event, unless the worker takes too long, grows past the memory
    /// cap, exits or prints garbage, or `stop` turns true.
    fn next_event(
        &mut self,
        config: &LibraryConfig,
        stop: &dyn Fn() -> bool,
    ) -> Result<Event, Stop> {
        let timeout = config.page_timeout;
        let grace = if std::mem::take(&mut self.fresh) {
            STARTUP_GRACE
        } else {
            Duration::ZERO
        };
        let deadline = Instant::now() + timeout + grace;
        loop {
            if stop() {
                return Err(Stop::Cancelled);
            }
            let wait = deadline.saturating_duration_since(Instant::now()).min(POLL);
            // Checked every round, not only when the worker is quiet: a fast stream of
            // pages must not hide growing memory.
            if resident_bytes(&mut self.memory, self.pid) > config.max_worker_bytes {
                return Err(Stop::Died("worker used too much memory".into()));
            }
            match self.events.recv_timeout(wait) {
                Ok(Ok(event)) => return Ok(event),
                Ok(Err(garbage)) => return Err(Stop::Died(garbage)),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Stop::Died("worker exited unexpectedly".into()));
                }
                Err(RecvTimeoutError::Timeout) => {
                    if Instant::now() >= deadline {
                        return Err(Stop::Died(format!("page took longer than {timeout:?}")));
                    }
                }
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Kill the whole tree, then reap so no zombie or orphan stays behind.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// How one request to a worker ended.
enum Outcome {
    Finished,
    /// The document cannot be opened or the worker is unusable.
    Fatal(String),
    Cancelled,
    /// The worker misbehaved while converting `cursor`; the page is lost.
    Died(String),
}

struct Runner {
    shared: Arc<Shared>,
    config: LibraryConfig,
    worker: Option<Worker>,
    documents_done: u32,
}

impl Runner {
    fn run(&mut self) {
        loop {
            let job = {
                let mut inner = self.shared.lock();
                loop {
                    if inner.shutdown {
                        return;
                    }
                    if !inner.paused && !inner.queue.is_empty() {
                        break;
                    }
                    inner = self
                        .shared
                        .wake
                        .wait(inner)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                let Some(job) = inner.queue.pop_front() else {
                    continue;
                };
                let id = job_id(&job);
                inner.running = inner.docs.get(&id).map(|d| (id, d.run));
                inner.cancel_running = false;
                job
            };
            match job {
                Job::Whole(id) => self.convert(id, 1, None),
                Job::Retry(id, page) => self.convert(id, page, Some(page)),
            }
            self.shared.lock().running = None;
            self.documents_done += 1;
        }
    }

    fn worker(&mut self) -> std::io::Result<&mut Worker> {
        if self.documents_done >= self.config.worker_documents {
            self.worker = None;
            self.documents_done = 0;
        }
        if self.worker.is_none() {
            self.worker = Some(Worker::spawn(&self.config)?);
        }
        self.worker
            .as_mut()
            .ok_or_else(|| std::io::Error::other("worker missing"))
    }

    /// Converts pages `first..=last` of a document, replacing the worker whenever it dies.
    fn convert(&mut self, id: DocumentId, first: u32, last: Option<u32>) {
        let (path, mut total) = {
            let inner = self.shared.lock();
            let Some(doc) = inner.docs.get(&id) else {
                return;
            };
            (doc.path.clone(), doc.total)
        };
        if last.is_some() {
            self.shared.report_running(converting(&self.shared, id));
        }
        let started = Instant::now();
        let mut cursor = first;
        let mut deaths = 0;
        let mut dead_end = None;
        while total == 0 || cursor <= total {
            if last.is_some_and(|l| cursor > l) {
                break;
            }
            match self.drive(id, &path, &mut cursor, &mut total, last, &mut deaths) {
                Outcome::Finished => break,
                Outcome::Cancelled => {
                    self.worker = None;
                    // Quitting is not cancelling: a saved library converts it next time.
                    if self.shared.store.is_some() && self.shared.lock().shutdown {
                        return;
                    }
                    self.add_elapsed(started);
                    self.shared.report_running(cancelled());
                    Shared::log_unsaved(self.shared.save_doc(id));
                    return;
                }
                Outcome::Fatal(reason) => {
                    self.worker = None;
                    dead_end = Some((None, reason));
                    break;
                }
                Outcome::Died(reason) => {
                    self.worker = None;
                    deaths += 1;
                    if total == 0 {
                        dead_end = Some((None, reason));
                        break;
                    }
                    self.fail_page(cursor, reason.clone());
                    cursor += 1;
                    if deaths >= MAX_CONSECUTIVE_DEATHS {
                        dead_end = Some((Some(cursor - 1), reason));
                        break;
                    }
                }
            }
        }
        // Before the final state, so whoever reads it on that event sees the time.
        self.add_elapsed(started);
        if let Some((page, reason)) = dead_end {
            self.shared
                .report_running(JobState::Failed { page, reason });
        } else {
            self.shared.report_running(final_state(&self.shared, id));
        }
        Shared::log_unsaved(self.shared.save_doc(id));
    }

    fn add_elapsed(&self, started: Instant) {
        let spent = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if let Some((_, doc)) = self.shared.lock().running_doc() {
            doc.elapsed_ms = Some(doc.elapsed_ms.unwrap_or(0).saturating_add(spent));
        }
    }

    fn fail_page(&self, page: u32, reason: String) {
        if let Some((_, doc)) = self.shared.lock().running_doc() {
            doc.failed.insert(page, reason);
        }
    }

    /// Sends one request and follows the worker until it finishes or misbehaves.
    fn drive(
        &mut self,
        id: DocumentId,
        path: &Path,
        cursor: &mut u32,
        total: &mut u32,
        last: Option<u32>,
        deaths: &mut u32,
    ) -> Outcome {
        let options = self
            .shared
            .lock()
            .docs
            .get(&id)
            .map(|d| d.options.clone())
            .unwrap_or_default();
        let request = Request::Convert {
            options,
            path: path.to_owned(),
            models: self.config.models.clone(),
            first_page: *cursor,
            last_page: last,
        };
        if let Err(e) = self.worker().and_then(|w| w.send(&request)) {
            return match self.worker {
                Some(_) => Outcome::Died(format!("worker not accepting work: {e}")),
                None => Outcome::Fatal(format!("could not start the worker: {e}")),
            };
        }
        let shared = Arc::clone(&self.shared);
        let stop = move || {
            let inner = shared.lock();
            inner.shutdown || inner.cancel_running
        };
        loop {
            let Some(worker) = self.worker.as_mut() else {
                return Outcome::Fatal("worker missing".into());
            };
            let event = match worker.next_event(&self.config, &stop) {
                Ok(event) => event,
                Err(Stop::Cancelled) => return Outcome::Cancelled,
                Err(Stop::Died(reason)) => return Outcome::Died(reason),
            };
            match event {
                Event::Opened { pages } => {
                    *total = pages;
                    if let Some((_, doc)) = self.shared.lock().running_doc() {
                        doc.total = pages;
                    }
                    self.shared.report_running(converting(&self.shared, id));
                }
                Event::Page { page } => {
                    if !page_in_range(page.number.get(), *cursor, *total, last) {
                        return Outcome::Died(format!(
                            "worker sent page {} out of order",
                            page.number.get()
                        ));
                    }
                    *cursor = page.number.get().saturating_add(1);
                    *deaths = 0;
                    self.keep_page(id, page);
                }
                Event::PageFailed { page, reason } => {
                    // The worker refuses pages past MAX_PAGES itself, so allow those too.
                    if !page_in_range(page, *cursor, (*total).max(limits::MAX_PAGES + 1), last) {
                        return Outcome::Died(format!("worker failed page {page} out of order"));
                    }
                    *cursor = page.saturating_add(1);
                    self.fail_page(page, reason);
                }
                Event::Finished => return Outcome::Finished,
                Event::Fatal { reason } => return Outcome::Fatal(reason),
                Event::Rendered => {
                    return Outcome::Died("worker sent an unexpected event".into());
                }
            }
        }
    }

    fn keep_page(&self, id: DocumentId, page: Page) {
        if let Some((_, doc)) = self.shared.lock().running_doc() {
            doc.failed.remove(&page.number.get());
            doc.pages.insert(page.number, page.clone());
        } else {
            return;
        }
        (self.shared.callback)(LibraryEvent::Page { id, page });
        self.shared.report_running(converting(&self.shared, id));
    }
}

fn converting(shared: &Shared, id: DocumentId) -> JobState {
    let inner = shared.lock();
    inner
        .docs
        .get(&id)
        .map_or(JobState::Converting { done: 0, total: 0 }, |d| {
            JobState::Converting {
                done: d.pages.len() as u32,
                total: d.total,
            }
        })
}

/// Failed if any page failed (the first one is named); otherwise Check or Ready.
fn final_state(shared: &Shared, id: DocumentId) -> JobState {
    let inner = shared.lock();
    let Some(doc) = inner.docs.get(&id) else {
        return cancelled();
    };
    if let Some((page, reason)) = doc.failed.iter().next() {
        return JobState::Failed {
            page: Some(*page),
            reason: reason.clone(),
        };
    }
    JobState::finished(doc.open_blocks())
}

/// 0 when the system cannot be read: the cap is then not enforced, never a false kill.
/// A page event must move forward and stay inside the document (and the retry range).
/// Anything else is a confused worker; trusting it could loop forever.
fn page_in_range(page: u32, cursor: u32, total: u32, last: Option<u32>) -> bool {
    page >= cursor && page <= total && last.is_none_or(|l| page <= l)
}

/// One line of worker output, without its newline, or `None` at end of output.
/// Lines longer than [`limits::MAX_EVENT_BYTES`] are an error, so a worker cannot
/// make the app allocate without bound.
fn read_event_line(reader: &mut impl BufRead) -> Result<Option<Vec<u8>>, String> {
    let mut line = Vec::new();
    let limit = limits::MAX_EVENT_BYTES as u64 + 1;
    let read = reader
        .by_ref()
        .take(limit)
        .read_until(b'\n', &mut line)
        .map_err(|e| format!("worker output unreadable: {e}"))?;
    if read == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if read as u64 == limit {
        return Err("worker printed a line that is too long".into());
    }
    Ok(Some(line))
}

fn resident_bytes(system: &mut Option<System>, pid: Pid) -> u64 {
    let Some(system) = system else {
        return 0;
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    system.process(pid).map_or(0, |p| p.memory())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{CheckReason, PageSource};
    use std::io::Cursor;

    #[test]
    fn a_block_with_two_reasons_is_one_place_to_check() {
        let number = PageNumber::new(1).unwrap();
        let block = |index| BlockId {
            page: number,
            index,
        };
        let check = |index, reason| Check {
            block: block(index),
            reason,
        };
        let mut doc = DocState::new("a.pdf".into(), ConvertOptions::default());
        doc.pages.insert(
            number,
            Page {
                number,
                width_pt: 612.0,
                height_pt: 792.0,
                source: PageSource::TextLayer,
                blocks: vec![],
                checks: vec![
                    check(0, CheckReason::CurrencyGlyph),
                    check(0, CheckReason::GarbledText),
                    check(1, CheckReason::GarbledText),
                ],
            },
        );
        assert_eq!(doc.open_blocks(), 2);
        doc.confirmed.insert(block(0));
        assert_eq!(doc.open_blocks(), 1);
    }

    #[test]
    fn page_events_must_move_forward_and_stay_in_range() {
        assert!(page_in_range(3, 3, 10, None));
        assert!(!page_in_range(2, 3, 10, None), "backwards");
        assert!(!page_in_range(11, 3, 10, None), "past the end");
        assert!(!page_in_range(5, 3, 10, Some(4)), "past the retry range");
        assert!(!page_in_range(1, 1, 0, None), "before Opened");
    }

    #[test]
    fn event_lines_are_split_and_bounded() {
        let mut ok = Cursor::new(b"{\"a\":1}\nlast".to_vec());
        assert_eq!(read_event_line(&mut ok).unwrap().unwrap(), b"{\"a\":1}");
        assert_eq!(read_event_line(&mut ok).unwrap().unwrap(), b"last");
        assert_eq!(read_event_line(&mut ok).unwrap(), None);

        let mut huge = Cursor::new(vec![b'x'; limits::MAX_EVENT_BYTES + 10]);
        assert!(read_event_line(&mut huge).is_err());
    }
}
