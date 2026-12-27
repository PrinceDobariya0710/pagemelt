//! What the user chose for a conversion. It is taken when a document is added, so
//! changing a setting never alters a document already queued.

use serde::{Deserialize, Serialize};

use crate::language::Language;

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
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertOptions {
    pub engine: EngineChoice,
    pub language: Language,
}
