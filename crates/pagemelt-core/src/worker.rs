//! The JSON-lines protocol between the supervisor and `pagemelt-worker`.
//! One JSON object per line; requests go to the worker's stdin, events come
//! back on its stdout. Logs never use stdout.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::document::{Page, PageNumber};
use crate::options::ConvertOptions;

fn first_page_default() -> u32 {
    1
}

/// How large a page image to render.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ImageSize {
    /// The page shown beside the Markdown.
    #[default]
    Page,
    /// A small image for the thumbnail strip.
    Thumbnail,
}

/// What the supervisor asks of a worker. End of input means exit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// Convert pages `first_page..=last_page` (to the end when `last_page` is absent)
    /// of one document, then reply with [`Event::Finished`].
    Convert {
        path: PathBuf,
        models: PathBuf,
        #[serde(default = "first_page_default")]
        first_page: u32,
        #[serde(default)]
        last_page: Option<u32>,
        #[serde(default)]
        options: ConvertOptions,
    },
    /// Write one page as a PNG to `out`, then reply with [`Event::Rendered`].
    Render {
        path: PathBuf,
        page: PageNumber,
        out: PathBuf,
        #[serde(default)]
        size: ImageSize,
    },
}

/// What a worker reports, in order: `Opened`, then a `Page` or `PageFailed` per
/// page, then `Finished`. `Fatal` replaces all of that when the document cannot
/// be opened at all. A [`Request::Render`] gets one `Rendered` or `Fatal`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// The document is open. `pages` is capped at `limits::MAX_PAGES`.
    Opened {
        pages: u32,
    },
    Page {
        page: Page,
    },
    PageFailed {
        page: u32,
        reason: String,
    },
    Finished,
    Rendered,
    Fatal {
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_wire_format_has_defaults() {
        let r: Request =
            serde_json::from_str(r#"{"convert":{"path":"a.pdf","models":"m"}}"#).unwrap();
        assert_eq!(
            r,
            Request::Convert {
                path: "a.pdf".into(),
                models: "m".into(),
                first_page: 1,
                last_page: None,
                options: ConvertOptions::default()
            }
        );
    }

    #[test]
    fn event_round_trips() {
        let e = Event::PageFailed {
            page: 2,
            reason: "x".into(),
        };
        let line = serde_json::to_string(&e).unwrap();
        assert_eq!(line, r#"{"page_failed":{"page":2,"reason":"x"}}"#);
        assert_eq!(serde_json::from_str::<Event>(&line).unwrap(), e);
    }
}
