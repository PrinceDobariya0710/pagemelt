//! Types that only the app shell needs. Document types come from `pagemelt-core`.

use pagemelt_core::document::{DocumentId, JobState};
use pagemelt_core::language::Language;
use std::path::PathBuf;

use pagemelt_core::options::{ConvertOptions, DEFAULT_CHANDRA_ENDPOINT, EngineChoice};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

/// One row in the files column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct DocumentSummary {
    pub id: DocumentId,
    pub name: String,
    pub pages: u32,
    pub state: JobState,
    /// 1-based pages that still have an open check, for the page strip.
    pub check_pages: Vec<u32>,
}

/// Emitted whenever a document changes state. At most 10 per second per document.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct JobProgress {
    pub id: DocumentId,
    pub state: JobState,
}

/// Whether an Indra model set is on this computer, and what downloading it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct IndraStatus {
    pub installed: bool,
    pub bytes: u64,
}

/// How far an Indra model download has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
pub struct IndraDownload {
    pub engine: EngineChoice,
    pub percent: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum ExportFormat {
    Markdown,
    Json,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Json => "json",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::Json => "JSON",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Settings {
    pub theme: Theme,
    pub save_folder: String,
    pub language: Language,
    /// Missing in files saved by earlier versions.
    #[serde(default)]
    pub engine: EngineChoice,
    /// The user's own Chandra server; only addresses on this computer are used.
    #[serde(default = "default_chandra_endpoint")]
    pub chandra_endpoint: String,
}

pub fn default_chandra_endpoint() -> String {
    DEFAULT_CHANDRA_ENDPOINT.into()
}

impl Settings {
    pub fn convert_options(&self, indra_models: PathBuf) -> ConvertOptions {
        ConvertOptions {
            engine: self.engine,
            language: self.language.clone(),
            chandra_endpoint: self.chandra_endpoint.clone(),
            indra_models,
        }
    }
}

#[derive(Debug, thiserror::Error, Serialize, Type)]
#[serde(tag = "kind", content = "message")]
pub enum AppError {
    #[error("document not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Io(String),
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}
