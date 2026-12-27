//! Pagemelt engines: one adapter per OCR or parse engine.
//!
//! Engine types stay inside their adapter. This is the only crate allowed
//! `unsafe`, and every use needs a `// SAFETY:` comment.
