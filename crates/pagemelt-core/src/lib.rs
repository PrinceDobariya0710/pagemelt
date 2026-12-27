//! Pagemelt core: document model, page routing, quality checks and Markdown output.
//!
//! The desktop app, CLI and MCP server are thin callers of this crate. Engines are
//! reached only through the traits in [`engine`]; their types never leak in here.

#![forbid(unsafe_code)]

pub mod checks;
pub mod convert;
pub mod document;
pub mod engine;
pub mod indra;
pub mod language;
pub mod limits;
pub mod options;
pub mod supervisor;
pub mod worker;
