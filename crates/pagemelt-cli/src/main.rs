//! Pagemelt command line: a thin shell over `pagemelt-core`.

#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    eprintln!(
        "pagemelt {}: conversion is not built yet (phase 1, proving quality)",
        env!("CARGO_PKG_VERSION")
    );
    std::process::ExitCode::FAILURE
}
