# Pagemelt

Free, offline desktop app (Windows, macOS, Ubuntu) that turns PDFs into Markdown a person can check. Rust core, Tauri 2, React and TypeScript. Full plan: `docs/PLAN.md`; read it before changing scope, engines, UI or architecture. UI: `docs/UI.md`, with reference markup in `docs/wireframes/`. Where the plan and the UI spec disagree, ask Wins. Claude Code handoff: https://claude.ai/artifact/DFaRqDCrKwT9Q3j7qdC9Gm

**Current phase: 2–3 (core, CLI and desktop app).** Wins chose on 27 Dec 2026 to build the app before finishing the phase 1 benchmark; the bench tools in `bench/` stay, and exit test 1 must pass before `0.1.0`. On 31 Dec 2026 Wins allowed public `0.1.0-beta.N` pre-releases before that, with the table results stated openly. Update this line when an exit test passes.

**Go-public reminder:** when the phase 3 exit test passes, tell Wins it is time to make the repository public, then walk through "When the repository goes public" in `docs/PLAN.md`. Wins changes the visibility himself.

## Hard rules

- Documents stay on the user's machine. Network use is limited to downloads and links the user approves; no telemetry by default.
- Public builds ship only permissively licensed models. Build `liteparse` with `default-features = false` (its default includes OCRia-nano). OCRia needs written permission first. Indra OCR has it, on the conditions in `docs/PLAN.md` ("Datalab's permission"): check them before changing how Indra is offered.
- Commit only publishable test files. Private PDFs live in `bench/private/`. No secrets in git.
- Pin engine, model and `ort` versions exactly. Upgrade them in a separate change with benchmark results before and after.
- Wins reviews every merge and every phase exit test.

## Architecture

```
crates/pagemelt-core     document model, routing, queue, Markdown output, quality checks
crates/pagemelt-engines  one adapter per OCR/parse engine
crates/pagemelt-worker   separate process that runs parsing, so a bad file cannot crash the app
crates/pagemelt-cli      thin shell over core
apps/desktop             Tauri shell and React UI
bench/                   test set and scoring
```

- App, CLI and MCP server are thin callers of `pagemelt-core`. Behaviour lives in core, once.
- Core knows engines only through its `OcrEngine` trait. Engine types stay inside their adapter.
- One document model carries page, block, bounding box, confidence and engine. Markdown and every export derive from it.
- UI calls a few typed Tauri commands and receives progress events. It holds view state only.

## Design

- Deep modules: much behaviour behind a small interface. If deleting a module removes complexity rather than spreading it to callers, delete it.
- Add a trait or generic layer only when two real implementations exist. Engines qualify.
- Pass dependencies in (engine, clock, storage); return values and keep I/O at the edges.
- Make invalid states unrepresentable: enums for states (Waiting, Converting, Check, Ready), newtypes for ids and page numbers.
- Extending means adding: a new engine is a new adapter plus one registry line; a new export is a new function over the document model.
- Write the simplest code that passes the test. Change only what the task needs.

## Readability

- Name things in the domain's words: document, page, block, engine, check.
- Small functions, early returns, one level of abstraction each. Split a file when it holds two concepts.
- Comments explain why, not what. Public items in core get a doc comment with their errors and invariants.

## Rust

- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` pass before every commit.
- Libraries return typed errors (`thiserror`); binaries add context (`anyhow`). `unwrap`/`expect` only in tests or for a stated invariant.
- `unsafe` needs a `// SAFETY:` comment and stays in the engines crate.

## TypeScript and UI

- `strict` on; no `any`. Generate or share command types with Rust so they cannot drift.
- Function components; state close to where it is used; effects only to sync with outside systems.
- Every action works by keyboard; text meets WCAG AA contrast; long lists are virtualised.

## Performance

- Measure first (`criterion`, `bench/`), then optimise; put numbers in the change description.
- Use the PDF's text layer when it is good; OCR only pages that need it.
- Stream page by page. Load each model once. Bound queues and worker threads.
- Budget: a 500-page PDF stays under 1.5 GB of memory.
- Parsing never runs on the UI thread.

## Testing and workflow

- Test through public interfaces. Fix a bug by writing the failing test first.
- A change to parsing or an engine runs the benchmark; scanned tables must not get worse.
- One small branch and pull request per task, with conventional commit messages.
- Done means fmt, clippy and tests pass and you have run the changed behaviour. Report what you did not test.