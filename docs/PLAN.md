# Pagemelt architecture and build plan

Dec 27, 2026 · @Wins

Build Pagemelt with Tauri 2, a Rust core using LiteParse, and PP-OCRv6 as the default OCR engine. The stack is proven for digital PDFs and plain scanned text, but **tables in scans are not good enough yet**, so fix those before building the interface.

- **Product:** a free desktop app for Windows, macOS and Ubuntu that turns PDFs into Markdown people can check and trust.
- **Main difference:** the page and its Markdown sit side by side, and doubtful parts are easy to find and fix.
- **Biggest change from the first idea:** OCRia-nano and Indra OCR are optional engines, not the default, because their licences restrict competing products and need permission first.

## Tech stack

Tauri 2 is the right shell: Rust does all the work, and the interface uses the web skills you already have. It is the most used Rust desktop option, with [113.8K GitHub stars and 10.2M monthly downloads](https://exa.ai/exapedia/rust-desktop-gui-libraries).

| Layer | Choice | Why |
| --- | --- | --- |
| App shell | Tauri 2 (2.13) | One codebase for Windows, macOS and Ubuntu; built-in installers and updater |
| Interface | React, TypeScript, Vite, Tailwind, shadcn/ui | Largest contributor pool; accessible components to start from |
| Markdown editor | CodeMirror 6 | Handles long files and per-line highlights |
| PDF and Markdown engine | `liteparse` crate (2.26), Apache 2.0 | Rust library, so no Python or server; includes PDF page rendering |
| OCR runtime | ONNX Runtime, through `oar-ocr` | Runs on CPU on all three systems |
| Job history | SQLite with `rusqlite` | One local file, survives a crash or restart |
| Agent access | `rmcp` (3.17) | The official Rust SDK for MCP |
| Token estimates | `tiktoken-rs`, labelled as an estimate | Works offline, but it is OpenAI’s tokenizer, not Claude’s |
| Builds | GitHub Actions and `tauri-action` | Free for public repositories |

Crate versions were checked on crates.io on 27 December 2026.

### Rust frameworks not chosen

| Framework | Reason |
| --- | --- |
| GPUI | Built by the Zed editor team and fast, but [pre-1.0, with breaking releases and few ready-made widgets](https://gpui-starter.freeoxide.com/blog/rust-gui-frameworks-comparison-2026/) |
| Slint | Stable and truly native, but GPL, royalty-free with credit, or paid; fewer contributors know its markup |
| Dioxus | Desktop also uses a webview by default, with a smaller ecosystem than Tauri |
| egui, Iced | Good for internal tools; harder to give a polished document-review interface |

Tauri’s cost is that each system uses its own webview, so the interface must be tested on all three. Tauri apps are native programs with a web-drawn interface, not native widgets.

## OCR engines and licences

Pagemelt offers a choice of light CPU engines: PP-OCRv6 as the default, with Indra Tiny, Indra OCR and OCRia-nano as optional downloads. Indra OCR and OCRia-nano have licences that restrict competing products, so each needs written permission. Datalab has given it for Indra ([conditions](#datalabs-permission)); OCRia-nano still needs it.

| Engine | Weights licence | Limits | Role in Pagemelt |
| --- | --- | --- | --- |
| PDF text layer (PDFium) | None needed | Digital PDFs only | Always tried first |
| [PP-OCRv6](https://github.com/greatv/oar-ocr), through `oar-ocr` | Apache 2.0 (confirm for each file shipped) | No Indic scripts | **Default**, in the installer |
| [Tesseract](https://github.com/tesseract-ocr/tessdata) | Apache 2.0 | Slower and weaker on complex pages | Language packs, including Hindi and Gujarati |
| [Indra Tiny](https://github.com/datalab-to/indra) | Apache 2.0 | About 1 MB; printed Latin text only | Optional download (added) |
| [Indra OCR 1.2](https://github.com/datalab-to/indra/releases) | Modified OpenRAIL-M | Free for research, personal use and under $5M revenue and funding; no competing with Datalab | Optional download (added, with Datalab’s permission) |
| [OCRia-nano-1.5](https://huggingface.co/llamaindex/OCRia-nano/blob/main/LICENSE) | Modified OpenRAIL-M | Free under $2M; competing services barred at any size | Optional download, once LlamaIndex agrees |

### Credit and links to the paid services

- **Engine picker:** show each maker’s name with its licence, download size and a link to its page.
- **Consent:** download a restricted model only after the user reads and accepts its licence, including the revenue limit.
- **Hard pages:** when a page still looks wrong, offer “Need higher accuracy? Try LlamaParse or Datalab”, linking to their sites. Pagemelt never uploads the page itself.
- **About screen and README:** name every engine and state that Pagemelt is not affiliated with its maker.

The OCRia licence defines a competing service as software that does document parsing, OCR or extraction and competes with LlamaParse. It has no exception for free or open-source apps, and it does not define “competes with”. This is a reading of the text, not legal advice.

**Action:** email LlamaIndex, describe the app and its links to its paid services, and ask for written permission to offer OCRia-nano as an optional download. Credit alone does not replace permission. Benchmarking OCRia is allowed under its research terms.

**Indra as built:** the inference code is a Rust port of `indra-ocr` 1.3.1 (Apache 2.0) with math reading left out. No model is in the installer. Settings downloads a pinned Hugging Face revision when the user asks, checks each file's SHA-256, and keeps it in the app data folder:

| Variant | Repository and commit | Download | Weights licence |
| --- | --- | --- | --- |
| Indra OCR (v1.2.0) | `datalab-to/indra-ocr` `b49cce01` | 89 MB | Modified AI Pubs OpenRAIL-M: research, personal use and organisations under $5M gross revenue and $5M funding; not for products competing with Datalab; use restrictions, attribution and share-alike apply |
| Indra Tiny (v1) | `datalab-to/indra-tiny` `2b41efa3` | 1 MB | Apache 2.0 |

#### Datalab's permission

Datalab confirmed by email on 29 December 2026 that Pagemelt may offer Indra OCR. Wins holds the email. It covers Pagemelt as described to them, so these must stay true:

- Pagemelt is free and runs on the user's own computer.
- The weights come from Datalab's Hugging Face page.
- Pagemelt does not offer OCR to others as an API or hosted service.

What Datalab asked for, and where it is:

| Request | Where |
| --- | --- |
| "Powered by Datalab" where Indra OCR is chosen, linking to https://www.datalab.to | Settings, Advanced |
| Tell users that companies above $5M in revenue or funding are limited to personal use or research | Settings, beside the licence link; `TERMS.md` |
| Say that Attachment A's use restrictions apply to anyone who uses the model | `TERMS.md`, Settings, third-party notices |
| Keep the licence in the third-party notices | `THIRD_PARTY_NOTICES.md` |
| Do not suggest that Datalab endorses Pagemelt | `TERMS.md`, README, third-party notices |

Newer Indra models under the same licence are covered. For a model under a different licence, follow that one.

Ideas from Datalab, not started:

- **Build in Indra Tiny.** Its Apache 2.0 weights are about 1 MB and may be bundled. Benchmark it against PP-OCRv6 before it becomes a default for any page.
- **Datalab API as an option.** Users bring their own key ([documentation](https://documentation.datalab.to)). Pages would leave the computer, so it needs Wins's decision, must be off by default, must ask before anything is sent, and needs a new privacy policy.

LiteParse itself is Apache 2.0. OCRia-nano runs only inside LiteParse, as a build option that is on by default. Keep that option off in public builds until permission arrives.

### Languages

Pagemelt can aim for every language that has a free model, including Gujarati and Hindi. PP-OCRv6 covers Latin, Chinese and Japanese text; Tesseract packs fill the gaps, and Indra OCR adds a second option.

| Engine | Languages for scans | Hindi | Gujarati |
| --- | --- | --- | --- |
| PP-OCRv6 small | [50 languages](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec); its character list has Latin, Chinese, Japanese and Greek, but no Indic letters | No | No |
| PP-OCRv5 language models | [Separate models](https://github.com/greatv/oar-ocr) for Arabic, Cyrillic, Devanagari, Korean, Tamil, Telugu, Thai and others | Yes | No |
| Tesseract | Separate small pack for each language | **Yes** | **Yes** |
| Indra Tiny | Printed Latin text only | No | No |
| Indra OCR | [80+ languages](https://github.com/datalab-to/indra), including most Indic scripts | Yes | Yes |
| OCRia-nano-1.5 | [Latin, Chinese, Japanese, Korean, Arabic, Hebrew and about 17 other scripts](https://huggingface.co/llamaindex/OCRia-nano), not named | Not confirmed | Not confirmed |

Digital PDFs do not need OCR, so they can work in any language with a sound text layer.

#### Tesseract test, 27 December 2026

| Language | Characters correct | Mistake seen |
| --- | --- | --- |
| Gujarati | 99.6% | One word misread |
| Hindi | 99.1% | **13,500 became 3,500** |

This was one clean, computer-made image with four sentences per language. Real scans will be worse. The Hindi mistake shows why amounts and dates need checking even when most text is right.

#### How languages work in the app

1. The installer includes PP-OCRv6. Other languages are small packs downloaded once.
2. The user picks a document language, because Tesseract cannot be relied on to detect it.
3. Each language is labelled **Tested** or **Experimental**. A language becomes Tested only after it passes the benchmark.
4. English, Hindi and Gujarati are the first three to test.

## Architecture

Everything important lives in one Rust library, so the app, the command line and AI agents always give the same result.

*Diagram: One Rust core serves the app, the CLI and AI agents (system architecture · three entry points, one core)*

Desktop app · Tauri 2 with a React interface · Review, fix and export\
pagemelt CLI · Scripts and CI jobs · Runs the benchmark\
MCP server · Claude Code, Cursor and others · Only folders the user allows\
pagemelt-core: a plain Rust library with no interface code\
Job queue · Pause, resume, cancel, retry one page · Memory cap decides how many pages run\
Page router · Digital page: read the text layer · Scanned page: layout, tables, then OCR\
Document model · Blocks with page, position and confidence · User fixes are stored apart from OCR output\
Exporter · Markdown, JSON, or an AI bundle with images · Page references and token estimate\
LiteParse and PDFium · Text layer and page images · Headings and digital tables · Turns blocks into Markdown\
oar-ocr on ONNX Runtime · PP-OCRv6 reads the text · Layout and table models · Replaceable through one trait\
Local storage · SQLite: jobs, settings, fixes · Model files checked by hash · No document leaves the device

### What the test build showed

A small Rust program combining LiteParse 2.26, `oar-ocr` 0.12 and PP-OCRv6 small was built and run on 27 December 2026. It used Linux with two 2.1 GHz cores and a synthetic five-page report.

| Check | Result |
| --- | --- |
| Digital PDF, 5 pages | 86 ms in total; headings and table correct |
| Scanned copy, 5 pages | 5.8 seconds, about 1.2 seconds a page; text on the sample checked was correct |
| **Table in the scan** | **Broken:** row labels were separated from their numbers |
| Headings in the scan | Lost; they came out as plain text |
| Source positions | Available down to each table cell |
| Confidence | Available for each line of OCR text |

This is a clean test file, not proof of quality on real documents. Windows and macOS were not tested.

### Decisions that follow

1. **Write our own OCR adapter.** LiteParse 2.26’s built-in `oar-ocr` option did not compile. A 25-line adapter on its public `OcrEngine` interface did.
2. **Add a layout and table step for scans.** `oar-ocr` includes these models, but they have not been tested here yet.
3. **Pin exact versions** of LiteParse, `oar-ocr` and `ort`, which is still a release candidate. Update them one at a time, behind the benchmark.
4. **Bundle PDFium, ONNX Runtime and the default models** in the installer, so the first run works offline.
5. **Run conversion in a separate process.** A damaged PDF can then fail without closing the app.

### Repository layout

```
pagemelt/
  crates/
    pagemelt-core/     job queue, router, document model, export
    pagemelt-engines/  LiteParse and oar-ocr adapters
    pagemelt-worker/   isolated conversion process
    pagemelt-cli/      command line and MCP server
  apps/desktop/        Tauri shell and React interface
  bench/               test PDFs, expected output, scoring
  docs/
```

## UI and UX design

The design goal is that people can see what is wrong within seconds. Conversion should need no settings, and checking should be the main screen.

*Diagram: The review screen puts the page beside its Markdown (review screen wireframe · sample content)*

Pagemelt · Next to check · Export for AI\
Files · supplier-terms.pdf · 2 places to check · invoice-scan.pdf · Page 3 of 12 · report-q3.pdf · Ready\
Original, page 2\
Markdown, editable · # Booking summary · The supplier agreement covers room · bookings, transfers and meals. · \| Item \| Qty \| Total \| · \| Hotel room \| 3 \| 13,500 \| · Check this table against the page\
On this device · Estimated tokens: before and after

Clicking a paragraph or table cell highlights its source on the page, and the other way round.

### Main flow

1. **Drop:** the empty window is one large drop area. Conversion starts at once with safe defaults.
2. **Watch:** pages appear as they finish. The first page is readable while the rest run.
3. **Check:** “Next to check” jumps through doubtful text and tables. Files with nothing to check go straight to Ready.
4. **Export:** copy, save as `.md`, or “Export for AI”, which adds images of chart pages.

### Design rules

- **Four states only:** Waiting, Converting, Check, Ready. Each has a word and an icon, never colour alone.
- **Honest wording:** say “Check this table”, not “98% accurate”. Low confidence shows where to look; high confidence is not proof.
- **Quiet look:** system fonts, one accent colour, thin borders, light and dark themes. The document is the most colourful thing on screen.
- **Keyboard first:** open, next item, accept, search and export all work without a mouse.
- **Accessible:** WCAG 2.2 AA contrast, visible focus, screen-reader labels, and reduced motion.
- **Settings stay small:** output folder, language, memory use, theme and updates. Engine choice sits under Advanced.
- **Useful errors:** name the file and page, keep the finished pages, and offer Retry.

## Features by release

Version 0.1 does one job well: PDF in, checked Markdown out. Everything else waits.

| Feature | 0.1 | 0.2 | Later |
| --- | --- | --- | --- |
| Digital and scanned PDFs, offline, no Python | Yes |  |  |
| Files and folders, with pause, cancel and retry | Yes |  |  |
| Page beside Markdown, with linked highlights | Yes |  |  |
| Edit the Markdown and keep the fixes | Yes |  |  |
| “Next to check” for weak text and suspicious tables | Yes |  |  |
| Token estimate, before and after | Yes |  |  |
| Export for AI: Markdown plus chart images | Yes |  |  |
| Command line | Yes |  |  |
| MCP server for AI agents |  | Yes |  |
| Page references in the output |  | Yes |  |
| Watch folder |  | Yes |  |
| Language packs, starting with Hindi and Gujarati |  | Yes |  |
| Word, PowerPoint and image input |  |  | Yes |
| Compare two engines on one page |  |  | Yes |
| JSON field extraction |  |  | Yes |

OCR confidence alone cannot find broken tables: in the test build, the text was right and only the structure was wrong. Tables therefore need their own checks, such as uneven rows, empty label columns and text left just outside the table.

**Not planned:** accounts, cloud sync, document upload, a chat screen, or tracking by default.

## Build plan

Each phase must pass its exit test before the next begins. Durations assume one experienced full-time developer who is learning Rust; they are planning guesses. The work will run as Claude agent sessions instead, so measure phase 1 and then reset the later durations.

| Phase | Guess | Build | Exit test |
| --- | --- | --- | --- |
| 1. Prove quality | 2 weeks | 50 test PDFs with expected output; scoring script; layout and table models for scans; compare with MDFlux | Scanned tables keep rows and columns on at least 80% of test tables, and overall quality beats MDFlux |
| 2. Core and CLI | 3 weeks | Core library, adapters, router, queue, document model, separate worker process | A 500-page PDF finishes under 1.5 GB of memory; a damaged file cannot crash the app |
| 3. Desktop app | 4 weeks | Drop area, live progress, review screen, editing, export | Five people who have never seen it convert and fix a file without help |
| 4. Public beta | 2 weeks | Installers, updater, docs, accessibility pass, issue templates | A clean install works offline on Windows 11, macOS and Ubuntu |
| 5. Version 0.2 | 3 weeks | MCP server, watch folder, page references, Hindi and Gujarati packs | Claude Code converts a local PDF through MCP on the first try |

### First week

- [ ] Check the name on GitHub, domains and trademark registers
- [x] Email Datalab about model permission
- [ ] Email LlamaIndex about model permission
- [ ] Collect 50 PDFs that can legally be published: digital, scanned, tables, forms, two-column, Hindi and Gujarati
- [ ] Run `oar-ocr` layout and table models on the scanned set
- [ ] Build the same test program on Windows and macOS

**Exception, 31 Dec 2026:** Wins allowed public `0.1.0-beta.N` pre-releases before exit test 1 passes, with the table results stated in the README and release notes. `0.1.0` still needs the test to pass.

Stop or rethink if phase 1 fails. A better interface cannot rescue wrong tables.

## Open-source setup and launch

Use Apache 2.0 for the code. It matches the main dependencies, includes a patent grant, and meets the free Windows signing programme’s need for an approved licence.

### When the repository goes public

Keep one repository, `pagemelt`, private through phases 1–3. Make it public at the **start of phase 4** (public beta).

**Reminder:** when the phase 3 exit test passes, Claude tells Wins it is time to go public and walks through this checklist. The same rule is in `CLAUDE.md`, so Claude Code sessions pick it up.

- [ ] Scan the full history for secrets with gitleaks
- [ ] Confirm no private PDFs or client documents are in any commit
- [ ] OCRia is out of the public build unless written permission has arrived; no Indra weights are inside the installer
- [ ] LICENSE, README, model credits and third-party notices are in place
- [ ] Read the old Actions logs, which also become public
- [ ] Change visibility under Settings → General → Danger Zone, then turn on branch rules and secret scanning

### Code signing

| System | Route | Note |
| --- | --- | --- |
| Windows | [SignPath Foundation](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options), free | Needs an existing public release and automated builds; SignPath appears as the publisher |
| Windows | Microsoft Store as MSIX | Microsoft signs it for free, and users see no SmartScreen warning |
| macOS | Apple Developer Program | Paid yearly; needed to sign and notarise the app |
| Ubuntu | `.deb` and AppImage with checksums | No paid certificate |

Azure’s signing service is [not open to individual developers outside the US and Canada](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options), so it does not fit a developer in India. A signed Windows app can still show a warning until enough people have installed it.

### Project habits

- Add `README`, `CONTRIBUTING`, `SECURITY`, a code of conduct and a third-party licence list from day one.
- Run formatting, lint, tests, licence checks (`cargo-deny`) and the benchmark on every change.
- Publish the benchmark with its weak results, so claims can be checked.
- Label 10 small starter issues before launch. A new engine or export format should be a small, separate change.
- Report the broken `oar-ocr` option to LiteParse, ideally with a fix. It is a useful first contribution to a 13.8k-star project.

### Launch

Lead the README with a 10-second GIF: drop a scan, click a table cell, see its source. Then post to Show HN, r/LocalLLaMA, the Tauri community and LinkedIn once the download works on all three systems.

## Risks and decisions

| Risk | Impact | Response |
| --- | --- | --- |
| Tables in scans stay unreliable | High | Test first, in phase 1; always flag tables from scans for checking |
| Model licences change or block the app | High | Default to an Apache-licensed model; add restricted models only with written permission; keep engines replaceable |
| MDFlux ships Mac and MCP first | Medium | Compete on checking and scan quality, not on the feature list |
| Fast-moving or young dependencies | Medium | Exact versions, own adapters, benchmark before each update |
| The webview behaves differently per system | Medium | Test all three in CI and by hand before each release |
| Hostile PDFs | Medium | Separate worker process with limits; regular PDFium updates |

### Decisions made

1. **Name:** decided. The app is called Pagemelt, provided the GitHub, domain and trademark checks pass.
2. **Languages:** decided. Support every language that has a free model. English, Hindi and Gujarati are tested first; others are labelled Experimental until they pass the benchmark. PP-OCRv6 stays the default, and Tesseract packs add Hindi and Gujarati.
3. **Hours:** decided. Claude agents do most of the building, in autonomous sessions of 5–6 hours, as often as possible. Wins reviews and approves the work before each merge and at every phase exit test. Still to confirm: is that 5–6 hours a day or a week?

### Sources

- [LiteParse](https://github.com/run-llama/liteparse), [oar-ocr](https://github.com/greatv/oar-ocr) and [Indra](https://github.com/datalab-to/indra)
- [OCRia-nano licence](https://huggingface.co/llamaindex/OCRia-nano/blob/main/LICENSE)
- [Rust interface framework comparison](https://gpui-starter.freeoxide.com/blog/rust-gui-frameworks-comparison-2026/)
- [Microsoft code signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)
- [MDFlux](https://github.com/ibrahimqureshae/mdflux)
