# Contributing to Pagemelt

Thanks for helping. Pagemelt is early, so read [docs/PLAN.md](docs/PLAN.md) and [docs/BUILD-PLAN.md](docs/BUILD-PLAN.md) before larger changes, and open an issue first to agree on the approach.

## Setup

1. Install Rust with [rustup](https://rustup.rs). The toolchain version is pinned in `rust-toolchain.toml` and installs itself on the first `cargo` command.
2. Install [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) for licence checks.
3. For the desktop app (from phase 3): Node.js 20+ and pnpm.

## Before you open a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

A change to parsing or an engine also runs the benchmark in `bench/`. Scanned tables must not get worse; put the numbers in the pull request.

## Rules that matter most

- **Documents stay on the user's machine.** No telemetry, no uploads.
- **Permissive licences only** for code and models in public builds (see `deny.toml`).
- **Pin engine, model and `ort` versions exactly.** Upgrade them in a separate pull request with benchmark results before and after.
- **Only publishable test files.** Never commit private or client PDFs; keep them in `bench/private/` (ignored by git).
- **Behaviour lives in `pagemelt-core`.** The app and CLI are thin callers.
- **`unsafe`** only in `pagemelt-engines`, with a `// SAFETY:` comment.

## Style

- One small branch and pull request per task.
- [Conventional commits](https://www.conventionalcommits.org): `feat:`, `fix:`, `docs:`, `chore:`, `test:`, `perf:`.
- Name things in the domain's words: document, page, block, engine, check.
- Fix a bug by writing the failing test first.

The full engineering guide is in [CLAUDE.md](CLAUDE.md).

## Licence

By contributing you agree that your work is licensed under [Apache 2.0](LICENSE).
