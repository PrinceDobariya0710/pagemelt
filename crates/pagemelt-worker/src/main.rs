//! Pagemelt worker: converts one document per request in its own process, so a
//! damaged PDF cannot crash the app. Protocol: `pagemelt_core::worker`.
//! stdout carries events only; logs go to stderr.

#![forbid(unsafe_code)]

mod fake;

use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

use pagemelt_core::convert::convert_page;
use pagemelt_core::document::PageNumber;
use pagemelt_core::engine::{EngineError, OcrEngine, PageImage, PdfReader};
use pagemelt_core::indra::Variant;
use pagemelt_core::limits;
use pagemelt_core::options::{ConvertOptions, EngineChoice};
use pagemelt_core::worker::{Event, ImageSize, Request};

type Loader = fn(&Path) -> Result<Box<dyn OcrEngine>, EngineError>;

/// Loads the OCR models on the first page that needs them, then keeps them for
/// the life of the process. A text-layer-only document never loads models.
struct LazyOcr<'a> {
    models: &'a Path,
    dpi: f32,
    load: Loader,
    engine: RefCell<Option<Box<dyn OcrEngine>>>,
}

impl OcrEngine for LazyOcr<'_> {
    fn name(&self) -> &str {
        "pagemelt"
    }

    fn dpi(&self) -> f32 {
        self.dpi
    }

    fn read(&self, page: &PageImage) -> Result<Vec<pagemelt_core::document::Block>, EngineError> {
        let mut engine = self.engine.borrow_mut();
        if engine.is_none() {
            *engine = Some((self.load)(self.models)?);
        }
        match engine.as_ref() {
            Some(engine) => engine.read(page),
            None => Err(EngineError::Ocr("OCR engine missing".into())),
        }
    }
}

fn emit(event: &Event) -> anyhow::Result<()> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, event)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pagemelt-worker: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    let fake = fake::Mode::from_env();
    fake::log_start();
    let mut ocr_slot: Option<(PathBuf, Box<dyn OcrEngine>)> = None;
    let mut rendering: Option<Rendering> = None;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Request>(&line) {
            Ok(Request::Convert {
                path,
                models,
                first_page,
                last_page,
                options,
            }) => convert(
                &path,
                &models,
                first_page..=last_page.unwrap_or(u32::MAX),
                &options,
                fake,
                &mut ocr_slot,
            )?,
            Ok(Request::Render {
                path,
                page,
                out,
                size,
            }) => emit(
                &match render(&mut rendering, path, page, size, &out, fake) {
                    Ok(()) => Event::Rendered,
                    Err(e) => Event::Fatal {
                        reason: e.to_string(),
                    },
                },
            )?,
            Err(e) => emit(&Event::Fatal {
                reason: format!("bad request: {e}"),
            })?,
        }
    }
    Ok(())
}

fn open(path: &Path, fake: Option<fake::Mode>) -> Result<Box<dyn PdfReader>, EngineError> {
    match fake {
        Some(_) => Ok(fake::reader()),
        None => pagemelt_engines::open_pdf(path),
    }
}

/// The document last rendered from, so its next page needs no second parse.
struct Rendering {
    path: PathBuf,
    modified: Option<SystemTime>,
    reader: Box<dyn PdfReader>,
}

fn render(
    kept: &mut Option<Rendering>,
    path: PathBuf,
    page: PageNumber,
    size: ImageSize,
    out: &Path,
    fake: Option<fake::Mode>,
) -> Result<(), EngineError> {
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let current = match kept.take() {
        Some(r) if r.path == path && r.modified == modified => r,
        _ => Rendering {
            reader: open(&path, fake)?,
            modified,
            path,
        },
    };
    let reader = &kept.insert(current).reader;
    if let Some(mode) = fake {
        fake::misbehave(mode, page.get());
    }
    let dpi = match size {
        ImageSize::Page => limits::PREVIEW_DPI,
        ImageSize::Thumbnail => {
            let (width, height) = reader.page_size(page)?;
            limits::thumbnail_dpi(width, height)
        }
    };
    let image = reader.render(page, dpi)?;
    pagemelt_engines::save_png(&image, out)
}

fn convert(
    path: &Path,
    models: &Path,
    pages: RangeInclusive<u32>,
    options: &ConvertOptions,
    fake: Option<fake::Mode>,
    ocr_slot: &mut Option<(PathBuf, Box<dyn OcrEngine>)>,
) -> anyhow::Result<()> {
    let reader = match open(path, fake) {
        Ok(r) => r,
        Err(e) => {
            return emit(&Event::Fatal {
                reason: e.to_string(),
            });
        }
    };
    let count = reader.page_count();
    emit(&Event::Opened {
        pages: count.min(limits::MAX_PAGES),
    })?;
    // The engine is kept across requests: take it out of the slot, put it back after.
    let indra = options.engine.indra();
    let load: Loader = match indra {
        _ if fake.is_some() => fake::load_ocr,
        Some(Variant::Default) => |dir| pagemelt_engines::load_indra(dir, Variant::Default),
        Some(Variant::Tiny) => |dir| pagemelt_engines::load_indra(dir, Variant::Tiny),
        None => pagemelt_engines::load_ocr,
    };
    let indra_dir = indra.map(|v| v.dir(&options.indra_models));
    let models = indra_dir.as_deref().unwrap_or(models);
    // Another engine's models are dropped before these load, so only one set is in memory.
    let kept = ocr_slot.take().filter(|(dir, _)| dir == models);
    let ocr = LazyOcr {
        models,
        dpi: indra.map_or(limits::OCR_DPI, |_| pagemelt_engines::INDRA_DPI),
        load,
        engine: RefCell::new(kept.map(|(_, e)| e)),
    };
    // Chandra lives in the user's server, so there is nothing to load or keep.
    let chandra = (options.engine == EngineChoice::Chandra).then(|| {
        pagemelt_engines::connect_chandra(&options.chandra_endpoint).map_err(|e| match e {
            EngineError::Ocr(reason) => reason,
            other => other.to_string(),
        })
    });
    for number in (*pages.start()).max(1)..=(*pages.end()).min(count) {
        if number > limits::MAX_PAGES {
            emit(&Event::PageFailed {
                page: limits::MAX_PAGES + 1,
                reason: format!(
                    "more than {} pages; the rest are not converted",
                    limits::MAX_PAGES
                ),
            })?;
            break;
        }
        let Some(page) = PageNumber::new(number) else {
            continue;
        };
        if let Some(mode) = fake {
            fake::misbehave(mode, number);
        }
        // shortcut: `options.language` changes nothing while one PP-OCRv6 model reads
        // every offered language; a language pack picks its model in `load_ocr`.
        let converted = match &chandra {
            None => convert_page(reader.as_ref(), &ocr, page, options.engine),
            Some(Ok(chandra)) => {
                convert_page(reader.as_ref(), chandra.as_ref(), page, options.engine)
            }
            Some(Err(reason)) => Err(EngineError::Ocr(reason.clone())),
        };
        match converted {
            Ok(page) => emit(&Event::Page { page })?,
            Err(e) => emit(&Event::PageFailed {
                page: number,
                reason: e.to_string(),
            })?,
        }
    }
    *ocr_slot = ocr.engine.into_inner().map(|e| (models.to_owned(), e));
    emit(&Event::Finished)
}
