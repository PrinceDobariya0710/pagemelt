# Pagemelt build plan for Claude agents

27 Dec 2026. This turns `docs/PLAN.md` (what and why) and `docs/UI.md` (how it looks) into the order of work, who does it, and where Wins reviews. `PLAN.md` wins any conflict.

## 1. Corrections found while reading the kit

| # | Issue | Fix |
| --- | --- | --- |
| 1 | Docs lived in `artifcat-claude-kit/` (typo); `CLAUDE.md` points to `docs/`; root `PLAN.md` was empty | Moved to `docs/`; removed the empty file and the duplicate `CLAUDE.md` |
| 2 | Wireframe loads Geist from Google Fonts, which breaks the offline rule | Bundle Geist and Geist Mono (SIL OFL) in the app |
| 3 | Wireframe textareas use `field-sizing: content`: Chromium only. Tauri uses WebKit on macOS and Linux | Use CodeMirror 6, as `PLAN.md` says; never rely on Chromium-only CSS |
| 4 | Settings shows Language "Auto"; `PLAN.md` says the user must pick, because Tesseract cannot detect it | Decided: "Auto" means text layer or PP-OCRv6 only; Hindi and Gujarati are picked explicitly (section 6) |
| 5 | `canvas.json` lists 7 boards; only `Main.dc.html` exists (`support.js` too is missing) | Fine: all boards are one component with props. Treat `Main.dc.html` as the reference |
| 6 | Status icons, error states, drag-over, page navigation not designed (`UI.md` gaps) | Design them in phase 3, step 3.1, before coding the screens |
| 7 | Crate versions (Tauri 2.13, liteparse 2.26, rmcp 3.17, ort RC) are unverified here | Check each on crates.io when it is added, then pin with `=` |
| 8 | Hardcoded `#e2500f` outline on the page differs from the accent tokens | Use the accent token everywhere |

## 2. Models and agents

The aim: Opus thinks where a mistake is expensive, Sonnet writes code against a clear spec, Haiku does mechanical work. Each agent gets one task and only the files it needs, so it does not re-read the whole repo.

| Role | Model | Used for |
| --- | --- | --- |
| Lead (main session) | Opus | Breaks each phase into tasks, writes interfaces and acceptance tests first, merges results, decides |
| Implementer | Sonnet, `general-purpose`, `isolation: worktree` | One task each: a crate module, an adapter, a React component. Must pass fmt, clippy, tests |
| Reviewer | Opus, `tracedecay:change-risk-reviewer` or `/code-review` | Every branch before Wins sees it: correctness, leaks, unbounded loops, CLAUDE.md rules |
| Scout | Haiku, `Explore` / `web-fetch` | Read crate docs, check versions and licences, find public-domain test PDFs |
| Runner | Haiku | Run the benchmark and memory profiles, then report the numbers only |

Rules that keep tokens low:

- Lead writes the trait or type signatures and a failing test; the implementer only fills them in.
- Independent tasks run in parallel worktrees (for example: OCR adapter, Markdown exporter, table checks).
- Agents return a short report (files changed, test output, what was not tested), not file dumps.
- Opus reviews diffs, not whole files.

## 3. Memory, leaks and infinite loops: design rules

These are acceptance criteria for every phase, not later polish.

1. **Worker process isolation.** All PDF and OCR work runs in `pagemelt-worker`. The parent sets a memory limit (Unix `setrlimit`, Windows Job Object) and a per-page timeout. A stuck or oversized worker is killed; finished pages are kept; the page is marked failed with Retry.
2. **Recycle workers.** Restart the worker after N documents (start with 20, tune by measurement), so a leak inside PDFium or ONNX cannot grow without bound.
3. **Bounded everything.** `sync_channel` / bounded `tokio::mpsc` between queue, worker and UI; a fixed worker count derived from the memory setting; no unbounded `Vec` of page images. Pages stream: render, OCR, drop the image, emit the block.
4. **Load each model once** per worker, behind one `OcrEngine` instance. No model loading in loops.
5. **No unbounded loops.** Every loop over external input (PDF objects, retries, layout merging) has an explicit upper bound: max pages, max retries (3), max blocks per page. Exceeding a bound is a typed error, not a hang.
6. **UI side.** Progress events are throttled (at most ~10 a second). Every `listen()` returns an unlisten that runs on unmount. Long lists and long Markdown are virtualised. Page images are object URLs that are revoked when replaced.
7. **Proof, not hope.** Phase 2 exit: a 500-page PDF under 1.5 GB, measured. CI adds a soak test (convert the same file 200 times, memory must plateau), plus a hostile-PDF corpus that must not crash or hang the app.

## 4. Phases

Each phase ends with an exit test that Wins approves. ⏸ marks the points where I stop and ask you.

### Phase 0: setup (about one session)

- Install Rust (rustup, stable, pinned in `rust-toolchain.toml`), pnpm, Tesseract.
- Cargo workspace with the four crates (empty), `cargo-deny` config, `.gitignore` for `bench/private/`, `.DS_Store`.
- GitHub Actions: fmt, clippy, test on macOS, Windows, Ubuntu.
- README, CONTRIBUTING, SECURITY, third-party notices.
- ⏸ **Review 0:** repo layout and CI green.

### Phase 1: prove quality (current phase, the gate)

1. Scout (Haiku): collect about 50 publishable PDFs: digital, scanned, tables, forms, two-column, Hindi, Gujarati. Licences recorded in `bench/SOURCES.md`. ⏸ You supply any private ones in `bench/private/`.
2. Lead (Opus): define the scoring: text accuracy (character error rate), heading recovery, **table structure** (rows and columns kept, scored per cell, like TEDS), runtime and peak memory.
3. Implementer (Sonnet): `bench/` runner that converts each file and scores it against expected Markdown.
4. Implementer (Sonnet): spike adapters in `pagemelt-engines`: LiteParse (`default-features = false`), `oar-ocr` PP-OCRv6 text, plus its layout and table models for scans.
5. Runner (Haiku): run the same on MDFlux for comparison.
6. Lead (Opus): table-repair experiments, iterating until results are 80% or more: rebuild rows from cell boxes, attach row labels by y-overlap, table checks (uneven rows, empty label column, text just outside the table).
7. ⏸ **Exit test 1 (Wins):** scanned tables keep structure on 80% or more of test tables and overall quality beats MDFlux. **If it fails, we stop and rethink; we do not build UI.**

### Phase 2: core and CLI

1. Lead: document model types (`DocumentId`, `PageNumber`, `Block { kind, bbox, text, confidence, engine }`, `JobState` enum: Waiting, Converting, Check, Ready), `OcrEngine` trait, errors.
2. Parallel Sonnet tasks: page router (text layer vs OCR); job queue (pause, resume, cancel, retry page; bounded); Markdown and JSON export; check finder (low confidence, table checks); token estimate (`tiktoken-rs`, labelled as an estimate); SQLite store for jobs, settings and user fixes kept apart from OCR output.
3. `pagemelt-worker`: IPC over stdin/stdout with length-prefixed messages; limits from section 3.
4. `pagemelt-cli`: `pagemelt convert in.pdf -o out.md`, `pagemelt bench`.
5. Opus review: leak and loop audit, `criterion` numbers.
6. ⏸ **Exit test 2:** 500-page PDF under 1.5 GB; a damaged or hostile file cannot crash the parent.

### Phase 3: desktop app

1. Lead plus `apple-design` / `design-critique` skills: finish the `UI.md` gaps (error, drag-over, multiple checks, page navigation, status icons). ⏸ You approve the designs.
2. Tauri shell: a few typed commands (`add_files`, `job_status`, `save_fix`, `export`), progress events; types generated from Rust with `specta` so TS cannot drift.
3. Parallel Sonnet tasks: drop area and first run; file list (virtualised); page view with block overlay; CodeMirror 6 Markdown pane with linked highlights; check card; Preview and JSON; settings panel; light and dark themes from `UI.md` tokens; keyboard map.
4. Opus review plus `accessibility-audit`: WCAG 2.2 AA, focus, screen reader, reduced motion.
5. ⏸ You test on your Mac; Windows and Ubuntu through CI artifacts or your machines.
6. ⏸ **Exit test 3:** five new people convert and fix a file without help. Then I remind you to make the repo public (go-public checklist in `PLAN.md`).

### Phase 4: public beta

Installers through `tauri-action` (dmg, msi/MSIX, deb, AppImage); bundle PDFium, ONNX Runtime and default models with hash checks; updater; signing routes from `PLAN.md`; issue templates; 10 starter issues. ⏸ **Exit test 4:** clean offline install on Windows 11, macOS and Ubuntu.

### Phase 5: version 0.2

MCP server (`rmcp`, only folders the user allows), watch folder, page references, Hindi and Gujarati packs. ⏸ **Exit test 5:** Claude Code converts a local PDF through MCP on the first try.

## 5. Where I need you

| When | What |
| --- | --- |
| Before phase 1 | Decisions in section 6; private PDFs, if any |
| End of every phase | Exit test review and merge approval |
| Phase 3 | Design approval; hands-on test; finding five testers |
| Windows and Ubuntu | A machine or VM for manual checks, or approval to spend CI minutes (private repo) |
| Ongoing | Email to LlamaIndex (only you can send it) |

## 6. Decisions

Decided 27 Dec 2026:

1. **Phase order:** first decided strict; **changed the same day**: build the app (phases 2–3) now, finish the phase 1 benchmark later. Exit test 1 must pass before `0.1.0`; public betas may come first (31 Dec 2026).
2. **Language:** "Auto" uses the text layer or PP-OCRv6 (Latin, Chinese, Japanese). Hindi, Gujarati and other Tesseract languages are picked explicitly and download their pack.
3. **Fonts:** bundle Geist and Geist Mono (SIL OFL) in the app.

Still open: hours, 5–6 a day or a week (from `PLAN.md`).

## 8. App design for version 0.1 (phases 2–3, built together)

### Data flow

```
UI (React) ──typed commands──▶ Tauri shell ──▶ pagemelt-core::Library
                ◀──progress events──              │ bounded queue, one job at a time
                                                  ▼
                                   pagemelt-worker (child process, stdin/stdout JSON lines)
                                     │ limits: memory cap, 120 s per page, killed as a process group
                                     ▼
                       pagemelt-core::convert_page(reader, ocr, page)
                         ├─ text layer good? ─▶ PdfReader::text_blocks   (LiteParse)
                         └─ else ─▶ PdfReader::render ─▶ OcrEngine::read (oar-ocr structure, Light set)
                                     ▼
                              checks::find(page) ─▶ Page { blocks, checks }
```

### Core types (`pagemelt-core`)

- `DocumentId(u64)`, `PageNumber(NonZeroU32)`, `BlockId { page, index }`.
- `BBox { x0, y0, x1, y1 }` as fractions of the page (0–1), so the UI scales it to any zoom.
- `Block { kind: BlockKind, bbox: Option<BBox>, markdown: String, confidence: Option<f32>, engine: Engine }`; `BlockKind` = Heading(level), Paragraph, ListItem, Table, Figure, Caption, Formula, PageHeader, PageFooter.
- `Check { block: BlockId, reason: CheckReason }`; reasons: LowConfidence, ScannedTable, UnevenTableRows, EmptyLabelColumn. Wording in the UI says "Check this table", never a percentage.
- `Page { number, width_pt, height_pt, blocks, checks, source: PageSource }`; `PageSource` = TextLayer or Ocr.
- `Document { id, path, pages }`. User fixes are stored apart: `Fixes = BTreeMap<BlockId, String>`; `to_markdown(&Document, &Fixes)` applies them.
- `JobState` = Waiting, Converting { done, total }, Check { count }, Ready, Failed { page, reason }. Finished pages are kept on failure.

### Engine traits (two real implementations each: the product adapter and a test fake)

- `PdfReader`: `page_count`, `page_size`, `text_blocks(page) -> TextLayer { blocks, chars }`, `render(page, dpi) -> PageImage { width, height, rgb }`.
- `OcrEngine`: `name`, `read(&PageImage) -> Vec<Block>`.
- Router rule: use the text layer when it has at least 20 characters and less than 5% replacement characters; otherwise OCR. Tables from OCR are always flagged ScannedTable.

### Safety limits (section 3 applied)

Max 2,000 pages per document, max 4,000 px on a rendered side, max 1,000 table span, queue length 1,000 documents, worker restarted after 20 documents, per-page timeout 120 s. Each limit is a constant with a test.

### Tauri commands (types generated with `tauri-specta`)

`add_files(paths) -> Vec<DocumentSummary>`, `document(id) -> Document`, `page_image(id, page) -> path to a cached PNG`, `save_fix(id, block, markdown)`, `confirm_check(id, block)`, `export(id, format: Markdown | Json, path)`, `settings()` / `save_settings(s)`. Event: `job-progress { id, state }`, throttled to 10 per second.

### UI (from `docs/UI.md` and `docs/wireframes/Main.dc.html`)

First run drop area → review screen: files column (status word + icon + page strip), original page with block outlines, CodeMirror 6 Markdown with linked highlights, check card, Preview and JSON views, settings panel, status bar. Geist fonts bundled. Keyboard: `O` open, `N` next to check, `Enter` confirm, `Cmd/Ctrl+F` search, `Cmd/Ctrl+E` export.

### Build order

1. Opus: core types and traits (this section, in code), with tests for `to_markdown` and the router.
2. Parallel Sonnet agents: (a) engines adapters, (b) worker, supervisor and CLI, (c) Tauri shell and React UI against a fake core.
3. Opus: integration, review for leaks and loops, run on real PDFs; then Wins tests the app.

## 7. Phase 1 findings (27 Dec 2026)

- **Test set:** a 60-PDF subset of [olmOCR-bench](https://huggingface.co/datasets/allenai/olmOCR-bench) (ODC-BY) and [ParseBench](https://huggingface.co/datasets/llamaindex/ParseBench) (Apache 2.0), pinned to exact revisions in `bench/fetch.sh`. PDFs are downloaded, never committed, because they keep their original sources' terms. Their answer keys replace hand-written expected output.
- **Scanned tables:** each table PDF is also rendered and lightly damaged (rotation, noise, blur, JPEG), so one answer key tests both the digital and the scanned path.
- **Published model scores pick the models;** we only test our own pipeline, because the known failure (labels split from numbers) is in table assembly, not in reading text.
- **LiteParse's table model is OCRia's.** `config.table_model` loads TableNet weights from the OCRia-nano package (restricted licence). Hard rule: never set it in Pagemelt.
- **Why scanned tables broke:** LiteParse's `OcrEngine` hook returns only text lines, so structure is gone before LiteParse sees it. Decision under test: scanned pages skip LiteParse OCR; LiteParse renders the page, and oar-ocr's structure pipeline (layout, table cells, OCR stitched into cells) builds the tables. Digital pages keep LiteParse's Markdown.
- **Model sizes:** the accurate table models are large (wired table structure 351 MB, cell detectors 123 MB each, layout 131 MB); the light set is under 50 MB. Phase 1 measures both for quality, memory and installer size.
- **MDFlux comparison:** MDFlux (v0.3.1, MIT) is a Windows/Linux GUI with no CLI and no macOS build. It is built on MarkItDown and RapidOCR, so the benchmark runs those engines through `uv` as "MDFlux engines (approximation)". A hand check against the real app on Windows is optional.
- **Build-time downloads:** `ort` (through `oar-ocr`'s `download-binaries`) and probably PDFium fetch native libraries at build time. Acceptable for the benchmark; phase 4 bundles pinned copies.
