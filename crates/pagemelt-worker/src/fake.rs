//! A scripted stand-in for the real engines, so the supervisor can be tested
//! without models or PDFs. Enabled by `PAGEMELT_FAKE`; never set it in production.
//!
//! The fake document has 3 text-layer pages. The chosen misbehaviour happens at
//! page 2 and only there. `PAGEMELT_FAKE_LOG` (a file) gets one line per
//! worker start with its pid; `PAGEMELT_FAKE_ONCE` (a file) limits the
//! misbehaviour to the first time.
//! The `rupee` mode puts a rupee sign stored as `C` in two blocks of every page.
//! `PAGEMELT_FAKE_CHILD` gets the pid of a
//! grandchild that `hang_with_child` leaves running.

use std::io::Write;
use std::path::Path;

use pagemelt_core::document::{Block, BlockKind, Engine, PageNumber};
use pagemelt_core::engine::{EngineError, OcrEngine, PageImage, PdfReader, TextLayer};

#[derive(Debug, Clone, Copy)]
pub enum Mode {
    Ok,
    Hang,
    HangWithChild,
    Crash,
    Garbage,
    Bloat,
}

impl Mode {
    pub fn from_env() -> Option<Self> {
        Some(match std::env::var("PAGEMELT_FAKE").ok()?.as_str() {
            "hang" => Self::Hang,
            "hang_with_child" => Self::HangWithChild,
            "crash" => Self::Crash,
            "garbage" => Self::Garbage,
            "bloat" => Self::Bloat,
            _ => Self::Ok,
        })
    }
}

pub fn log_start() {
    if let Ok(log) = std::env::var("PAGEMELT_FAKE_LOG")
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
    {
        let _ = writeln!(file, "{}", std::process::id());
    }
}

pub fn misbehave(mode: Mode, page: u32) {
    if page != 2 {
        return;
    }
    // `PAGEMELT_FAKE_ONCE` (a file) makes the misbehaviour happen only the first time.
    if let Ok(marker) = std::env::var("PAGEMELT_FAKE_ONCE") {
        if Path::new(&marker).exists() {
            return;
        }
        let _ = std::fs::write(marker, "");
    }
    match mode {
        Mode::Ok => {}
        Mode::Hang => sleep_forever(),
        Mode::HangWithChild => {
            if let Ok(child) = std::process::Command::new("sleep").arg("300").spawn()
                && let Ok(file) = std::env::var("PAGEMELT_FAKE_CHILD")
            {
                let _ = std::fs::write(file, child.id().to_string());
            }
            sleep_forever();
        }
        Mode::Crash => std::process::exit(3),
        Mode::Garbage => {
            println!("this is not json");
            sleep_forever();
        }
        Mode::Bloat => {
            let hog = vec![1u8; 300 * 1024 * 1024];
            std::hint::black_box(&hog);
            sleep_forever();
        }
    }
}

fn sleep_forever() -> ! {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

struct FakeReader;

impl PdfReader for FakeReader {
    fn page_count(&self) -> u32 {
        3
    }
    fn page_size(&self, _: PageNumber) -> Result<(f32, f32), EngineError> {
        Ok((612.0, 792.0))
    }
    fn text_layer(&self, page: PageNumber) -> Result<TextLayer, EngineError> {
        let text = format!(
            "Fake page {} with enough real text to be trusted.",
            page.get()
        );
        let block = |kind, markdown| Block {
            kind,
            bbox: None,
            markdown,
            confidence: None,
            engine: Engine::TextLayer,
        };
        let mut blocks = vec![block(BlockKind::Paragraph, text.clone())];
        if std::env::var("PAGEMELT_FAKE").is_ok_and(|mode| mode == "rupee") {
            blocks[0].markdown = format!("{text} (C in crore)");
            // Uneven rows too, so a second reason shares the block.
            let table = "| Total | C 1,234 |\n|---|---|\n| Room | 3 | 9 |";
            blocks.push(block(BlockKind::Table, table.into()));
        }
        Ok(TextLayer {
            chars: text.chars().filter(|c| !c.is_whitespace()).count(),
            replacement_chars: 0,
            blocks,
        })
    }
    fn render(&self, _: PageNumber, dpi: f32) -> Result<PageImage, EngineError> {
        // A white letter page, so tests can see the size asked for.
        let (width, height) = ((8.5 * dpi) as u32, (11.0 * dpi) as u32);
        Ok(PageImage {
            width,
            height,
            rgb: vec![255; (width * height * 3) as usize],
        })
    }
}

pub fn reader() -> Box<dyn PdfReader> {
    Box::new(FakeReader)
}

pub fn load_ocr(_: &Path) -> Result<Box<dyn OcrEngine>, EngineError> {
    Err(EngineError::Ocr("fake mode has no OCR".into()))
}
