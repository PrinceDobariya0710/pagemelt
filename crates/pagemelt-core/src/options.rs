//! What the user chose for a conversion. It is taken when a document is added, so
//! changing a setting never alters a document already queued.

use serde::{Deserialize, Serialize};

use crate::language::Language;

/// Where Chandra's own server (`vllm serve`) listens by default.
pub const DEFAULT_CHANDRA_ENDPOINT: &str = "http://127.0.0.1:8000/v1";

/// Which engine reads the pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum EngineChoice {
    /// Text layer when it is good, OCR otherwise.
    #[default]
    Auto,
    /// Never OCR; pages without a good text layer are flagged.
    TextLayerOnly,
    /// OCR every page, whatever its text layer says.
    OcrEveryPage,
    /// Every page is read by a Chandra server the user runs on this computer.
    Chandra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertOptions {
    pub engine: EngineChoice,
    pub language: Language,
    /// Used only by [`EngineChoice::Chandra`].
    pub chandra_endpoint: String,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            engine: EngineChoice::Auto,
            language: Language::default(),
            chandra_endpoint: DEFAULT_CHANDRA_ENDPOINT.into(),
        }
    }
}
