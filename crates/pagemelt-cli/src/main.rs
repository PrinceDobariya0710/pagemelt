//! Pagemelt command line: a thin shell over `pagemelt-core`.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use pagemelt_core::document::{Fixes, JobState, to_markdown};
use pagemelt_core::supervisor::{Library, LibraryConfig, LibraryEvent};

#[derive(Parser)]
#[command(version, about = "Turn PDFs into Markdown a person can check")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert a PDF to Markdown.
    Convert {
        input: PathBuf,
        /// Markdown output file (default: the input name with .md).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Also write the document model as JSON.
        #[arg(long)]
        json: Option<PathBuf>,
        /// Folder with the OCR models (default: $PAGEMELT_MODELS or `models` next to this program).
        #[arg(long)]
        models: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let Command::Convert {
        input,
        output,
        json,
        models,
    } = Cli::parse().command;
    match convert(&input, output, json, models) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("pagemelt: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Returns whether every page converted. Finished pages are written either way.
fn convert(
    input: &Path,
    output: Option<PathBuf>,
    json: Option<PathBuf>,
    models: Option<PathBuf>,
) -> Result<bool> {
    let exe = std::env::current_exe().context("cannot find this program's folder")?;
    let dir = exe.parent().context("this program has no folder")?;
    let worker_exe = dir.join(format!("pagemelt-worker{}", std::env::consts::EXE_SUFFIX));
    let models = models
        .or_else(|| std::env::var_os("PAGEMELT_MODELS").map(PathBuf::from))
        .unwrap_or_else(|| dir.join("models"));

    let (tx, events) = mpsc::channel();
    let library = Library::new(LibraryConfig::new(worker_exe, models), move |e| {
        let _ = tx.send(e);
    });
    let id = library.add(input)?;

    let mut total = 0;
    let final_state = loop {
        match events.recv().context("the converter stopped")? {
            LibraryEvent::Page { page, .. } => eprintln!("page {} of {total}", page.number.get()),
            LibraryEvent::State { state, .. } => match state {
                JobState::Converting { total: t, .. } => total = t,
                JobState::Waiting => {}
                done => break done,
            },
        }
    };

    let doc = library.document(id).context("document missing")?;
    let output = output.unwrap_or_else(|| input.with_extension("md"));
    std::fs::write(&output, to_markdown(&doc, &Fixes::new()))
        .with_context(|| format!("cannot write {}", output.display()))?;
    if let Some(json) = json {
        std::fs::write(&json, serde_json::to_vec_pretty(&doc)?)
            .with_context(|| format!("cannot write {}", json.display()))?;
    }

    let checks: usize = doc.pages.iter().map(|p| p.checks.len()).sum();
    eprintln!(
        "{} of {total} pages converted, {checks} places to check. Wrote {}",
        doc.pages.len(),
        output.display()
    );
    if let JobState::Failed { page, reason } = &final_state {
        match page {
            Some(page) => eprintln!("Page {page} failed: {reason}"),
            None => eprintln!("Failed: {reason}"),
        }
    }
    Ok(!matches!(final_state, JobState::Failed { .. }))
}
