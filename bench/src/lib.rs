//! Benchmark scoring for Pagemelt. A developer tool: never shipped in the app.
//!
//! Test sets come from olmOCR-bench and ParseBench, fetched by `bench/fetch.sh`
//! into `bench/data/` (ignored by git).

#![forbid(unsafe_code)]

pub mod convert;
pub mod olmocr_table;
