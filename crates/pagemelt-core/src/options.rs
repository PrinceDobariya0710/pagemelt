//! What the user chose for a conversion. It is taken when a document is added, so
//! changing a setting never alters a document already queued.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::indra::Variant;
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
    /// Text layer when it is good, Indra OCR (multilingual, handwriting) otherwise.
    Indra,
    /// Text layer when it is good, Indra OCR's tiny Latin-only models otherwise.
    IndraTiny,
}

impl EngineChoice {
    /// The Indra model set this choice reads pages with.
    pub fn indra(self) -> Option<Variant> {
        match self {
            Self::Indra => Some(Variant::Default),
            Self::IndraTiny => Some(Variant::Tiny),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertOptions {
    pub engine: EngineChoice,
    pub language: Language,
    /// The folder downloaded Indra models are kept in.
    pub indra_models: PathBuf,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            engine: EngineChoice::Auto,
            language: Language::default(),
            indra_models: PathBuf::new(),
        }
    }
}
