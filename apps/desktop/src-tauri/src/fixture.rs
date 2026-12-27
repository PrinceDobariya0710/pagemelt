//! Sample data and simulated progress, so the whole UI can be built and seen before the
//! real conversion library is wired in. Replaced by a `Backend` over `pagemelt_core::Library`.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pagemelt_core::document::{
    BBox, Block, BlockId, BlockKind, Check, CheckReason, Document, DocumentId, Engine, Fixes,
    JobState, Page, PageNumber, PageSource,
};

use crate::backend::{Backend, ProgressSink};
use crate::model::{AppError, DocumentSummary, JobProgress, Language, Settings, Theme};

const STOCK_PAGE_PNG: &[u8] = include_bytes!("../fixtures/stock-1.png");
const GENERIC_PAGE_PNG: &[u8] = include_bytes!("../fixtures/generic.png");
const TICK: Duration = Duration::from_millis(600);

struct Doc {
    id: DocumentId,
    name: String,
    full: Document,
    done: u32,
    state: JobState,
    fixes: Fixes,
    confirmed: BTreeSet<BlockId>,
    stock: bool,
}

impl Doc {
    fn total(&self) -> u32 {
        self.full.pages.len() as u32
    }

    fn open_checks(&self) -> Vec<Check> {
        self.full
            .pages
            .iter()
            .take(self.done as usize)
            .flat_map(|p| p.checks.iter().copied())
            .filter(|c| !self.confirmed.contains(&c.block))
            .collect()
    }

    fn summary(&self) -> DocumentSummary {
        DocumentSummary {
            id: self.id,
            name: self.name.clone(),
            pages: self.total(),
            state: self.state.clone(),
            check_pages: self
                .open_checks()
                .iter()
                .map(|c| c.block.page.get())
                .collect(),
        }
    }

    fn view(&self) -> Document {
        let mut doc = self.full.clone();
        doc.pages.truncate(self.done as usize);
        for page in &mut doc.pages {
            page.checks.retain(|c| !self.confirmed.contains(&c.block));
            for (index, block) in page.blocks.iter_mut().enumerate() {
                let id = BlockId {
                    page: page.number,
                    index: index as u32,
                };
                if let Some(fixed) = self.fixes.get(&id) {
                    block.markdown = fixed.clone();
                }
            }
        }
        doc
    }
}

pub struct FixtureBackend {
    docs: Mutex<Vec<Doc>>,
    settings: Mutex<Settings>,
    cache_dir: PathBuf,
    settings_file: PathBuf,
    sink: ProgressSink,
    stop: Arc<AtomicBool>,
}

impl FixtureBackend {
    /// Starts with four documents covering every state, and a thread that advances the
    /// converting ones until the backend is dropped.
    pub fn start(
        cache_dir: PathBuf,
        config_dir: PathBuf,
        home: PathBuf,
        sink: ProgressSink,
    ) -> Arc<Self> {
        let settings_file = config_dir.join("settings.json");
        let settings = std::fs::read(&settings_file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| Settings {
                theme: Theme::System,
                save_folder: home
                    .join("Documents")
                    .join("Pagemelt")
                    .display()
                    .to_string(),
                language: Language::Auto,
            });
        let docs = vec![
            doc(
                1,
                "stock-report.pdf",
                3,
                3,
                JobState::Check { count: 1 },
                Some(0),
                true,
            ),
            doc(
                2,
                "lease-agreement.pdf",
                12,
                3,
                JobState::Converting { done: 3, total: 12 },
                None,
                false,
            ),
            doc(3, "meeting-notes.pdf", 2, 2, JobState::Ready, None, false),
            doc(
                4,
                "scanned-form.pdf",
                5,
                0,
                JobState::Waiting,
                Some(2),
                false,
            ),
        ];
        let backend = Arc::new(Self {
            docs: Mutex::new(docs),
            settings: Mutex::new(settings),
            cache_dir,
            settings_file,
            sink,
            stop: Arc::new(AtomicBool::new(false)),
        });
        let weak = Arc::downgrade(&backend);
        let stop = backend.stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(TICK);
                match weak.upgrade() {
                    Some(b) => b.tick(),
                    None => break,
                }
            }
        });
        backend
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Doc>> {
        // A poisoned lock only means another thread panicked mid-update of sample data.
        self.docs.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Advances the first unfinished document by one page.
    fn tick(&self) {
        let progress = {
            let mut docs = self.lock();
            let Some(d) = docs
                .iter_mut()
                .find(|d| matches!(d.state, JobState::Waiting | JobState::Converting { .. }))
            else {
                return;
            };
            d.done += 1;
            d.state = if d.done >= d.total() {
                JobState::finished(d.open_checks().len())
            } else {
                JobState::Converting {
                    done: d.done,
                    total: d.total(),
                }
            };
            JobProgress {
                id: d.id,
                state: d.state.clone(),
            }
        };
        (self.sink)(progress);
    }

    fn with_doc<T>(&self, id: DocumentId, f: impl FnOnce(&mut Doc) -> T) -> Result<T, AppError> {
        let mut docs = self.lock();
        docs.iter_mut()
            .find(|d| d.id == id)
            .map(f)
            .ok_or(AppError::NotFound)
    }

    fn write_png(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, AppError> {
        let dir = self.cache_dir.join("pages");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(name);
        if !path.exists() {
            std::fs::write(&path, bytes)?;
        }
        Ok(path)
    }
}

impl Drop for FixtureBackend {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Backend for FixtureBackend {
    fn documents(&self) -> Vec<DocumentSummary> {
        self.lock().iter().map(Doc::summary).collect()
    }

    fn add_files(&self, paths: Vec<PathBuf>) -> Result<Vec<DocumentSummary>, AppError> {
        if let Some(bad) = paths.iter().find(|p| !is_pdf(p)) {
            return Err(AppError::Invalid(format!(
                "{} is not a PDF",
                file_name(bad)
            )));
        }
        let mut docs = self.lock();
        let mut added = Vec::new();
        for path in paths {
            let id = DocumentId(docs.iter().map(|d| d.id.0).max().unwrap_or(0) + 1);
            let mut d = doc(
                id.0,
                &file_name(&path),
                4,
                0,
                JobState::Waiting,
                None,
                false,
            );
            d.full.path = path;
            added.push(d.summary());
            docs.push(d);
        }
        Ok(added)
    }

    fn document(&self, id: DocumentId) -> Result<Document, AppError> {
        self.with_doc(id, |d| d.view())
    }

    fn page_image(&self, id: DocumentId, page: PageNumber) -> Result<PathBuf, AppError> {
        let stock = self.with_doc(id, |d| d.stock && page.get() == 1)?;
        if stock {
            self.write_png("stock-1.png", STOCK_PAGE_PNG)
        } else {
            self.write_png("generic.png", GENERIC_PAGE_PNG)
        }
    }

    fn save_fix(&self, id: DocumentId, block: BlockId, markdown: String) -> Result<(), AppError> {
        self.with_doc(id, |d| {
            d.fixes.insert(block, markdown);
        })
    }

    fn confirm_check(&self, id: DocumentId, block: BlockId) -> Result<(), AppError> {
        let progress = self.with_doc(id, |d| {
            d.confirmed.insert(block);
            if matches!(d.state, JobState::Check { .. } | JobState::Ready) {
                d.state = JobState::finished(d.open_checks().len());
            }
            JobProgress {
                id,
                state: d.state.clone(),
            }
        })?;
        (self.sink)(progress);
        Ok(())
    }

    fn settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn save_settings(&self, settings: Settings) -> Result<(), AppError> {
        if let Some(dir) = self.settings_file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(&settings).map_err(|e| AppError::Io(e.to_string()))?;
        std::fs::write(&self.settings_file, json)?;
        *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings;
        Ok(())
    }
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "document".into(), |n| n.to_string_lossy().into_owned())
}

fn block(kind: BlockKind, markdown: &str, bbox: [f32; 4], confidence: f32) -> Block {
    Block {
        kind,
        bbox: Some(BBox {
            x0: bbox[0],
            y0: bbox[1],
            x1: bbox[2],
            y1: bbox[3],
        }),
        markdown: markdown.into(),
        confidence: Some(confidence),
        engine: Engine::Ocr {
            name: "fixture".into(),
        },
    }
}

/// A page laid out like the fixture PNGs: heading, paragraph, table.
fn page(n: u32, texts: [&str; 3], flag_table: Option<CheckReason>) -> Page {
    let number = PageNumber::new(n).unwrap_or(PageNumber(std::num::NonZeroU32::MIN));
    Page {
        number,
        width_pt: 612.0,
        height_pt: 792.0,
        source: PageSource::Ocr,
        blocks: vec![
            block(
                BlockKind::Heading { level: 1 },
                texts[0],
                [0.09, 0.08, 0.71, 0.13],
                0.98,
            ),
            block(
                BlockKind::Paragraph,
                texts[1],
                [0.09, 0.16, 0.91, 0.20],
                0.97,
            ),
            block(BlockKind::Table, texts[2], [0.09, 0.23, 0.91, 0.41], 0.7),
        ],
        checks: flag_table
            .map(|reason| Check {
                block: BlockId {
                    page: number,
                    index: 2,
                },
                reason,
            })
            .into_iter()
            .collect(),
    }
}

const STOCK_TABLE: &str = "| Warehouse | Opening | Closing |\n|-----------|---------|---------|\n| North     | 1,200   | 1,350   |\n| East      | 980     | 910     |\n| West      | 3,500   | 14,020  |";
const GENERIC_TABLE: &str = "| Item    | Units | Pallets |\n|---------|-------|---------|\n| Pallets | 40    | 4       |\n| Crates  | 125   | 5       |\n| Drums   | 18    | 2       |";
const GENERIC_TEXTS: [&str; 3] = [
    "# Warehouse notes",
    "Deliveries arrived on time. Counts were taken on the last Friday of the month.",
    GENERIC_TABLE,
];

/// `flagged_pages` flags the table on the first N pages (only page 1 for the stock report).
fn doc(
    id: u64,
    name: &str,
    pages: u32,
    done: u32,
    state: JobState,
    flagged_pages: Option<u32>,
    stock: bool,
) -> Doc {
    let flagged: HashSet<u32> = match (flagged_pages, stock) {
        (Some(_), true) => HashSet::from([1]),
        (Some(n), false) => (1..=n).collect(),
        (None, _) => HashSet::new(),
    };
    let pages = (1..=pages)
        .map(|n| {
            let texts = if stock && n == 1 {
                [
                    "# Stock report, third quarter",
                    "Closing stock rose in two of the three warehouses. Figures are in units.",
                    STOCK_TABLE,
                ]
            } else {
                GENERIC_TEXTS
            };
            let reason = flagged.contains(&n).then_some(CheckReason::ScannedTable);
            page(n, texts, reason)
        })
        .collect();
    Doc {
        id: DocumentId(id),
        name: name.into(),
        full: Document {
            id: DocumentId(id),
            path: name.into(),
            pages,
        },
        done,
        state,
        fixes: Fixes::new(),
        confirmed: BTreeSet::new(),
        stock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backend() -> Arc<FixtureBackend> {
        let dir = std::env::temp_dir().join(format!("pagemelt-fixture-{}", std::process::id()));
        FixtureBackend::start(dir.clone(), dir, "/home".into(), Arc::new(|_| {}))
    }

    #[test]
    fn confirming_the_only_check_makes_the_document_ready() {
        let b = backend();
        let id = DocumentId(1);
        let block = BlockId {
            page: PageNumber::new(1).unwrap(),
            index: 2,
        };
        assert_eq!(b.documents()[0].state, JobState::Check { count: 1 });
        b.save_fix(id, block, "13,500".into()).unwrap();
        b.confirm_check(id, block).unwrap();
        assert_eq!(b.documents()[0].state, JobState::Ready);
        assert_eq!(
            b.document(id).unwrap().pages[0].blocks[2].markdown,
            "13,500"
        );
    }

    #[test]
    fn rejects_non_pdf_paths_and_unknown_documents() {
        let b = backend();
        assert!(b.add_files(vec!["notes.txt".into()]).is_err());
        assert!(b.document(DocumentId(99)).is_err());
    }
}
