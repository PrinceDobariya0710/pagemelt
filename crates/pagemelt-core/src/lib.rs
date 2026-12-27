//! Pagemelt core: document model, page routing, job queue, Markdown output
//! and quality checks.
//!
//! The desktop app, CLI and MCP server are thin callers of this crate.
//! Engines are reached only through the `OcrEngine` trait (added in phase 2).

#![forbid(unsafe_code)]
