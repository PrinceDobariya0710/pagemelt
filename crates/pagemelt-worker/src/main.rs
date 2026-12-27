//! Pagemelt worker: runs parsing in its own process, so a damaged PDF
//! cannot crash the app. Built in phase 2.

#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    eprintln!("pagemelt-worker: not built yet (phase 2)");
    std::process::ExitCode::FAILURE
}
