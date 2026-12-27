# Pagemelt

Turn PDFs into clean, AI-ready Markdown you can check and trust. A free, offline desktop app for Windows, macOS and Linux. No GPU, Python or Docker needed.

> **Status: early development (phase 1 of 5, proving quality).** There is no download yet. This README describes the goal; sections marked *planned* do not work yet.

## Why Pagemelt

Most PDF converters give you Markdown and hope it is right. Pagemelt puts the original page beside its Markdown and points you to the parts that may be wrong: a doubtful number, a table whose rows came apart. Click a paragraph or a table cell and its source lights up on the page.

- **Private:** documents never leave your computer. No account, no upload, no tracking.
- **Light:** runs on an ordinary CPU with small open models.
- **Honest:** says "Check this table" instead of claiming "98% accurate".

## How it works

1. **Drop** a PDF or a folder. Conversion starts at once.
2. **Watch** pages appear as they finish.
3. **Check:** "Next to check" jumps through weak text and suspicious tables.
4. **Export:** copy, save as `.md`, or "Export for AI" with images of chart pages.

Digital PDFs are read from their text layer. Scanned pages go through layout detection, table recognition and OCR.

## Engines

| Engine | Licence | Role |
| --- | --- | --- |
| PDF text layer (PDFium, through [LiteParse](https://github.com/run-llama/liteparse)) | Apache 2.0 | Always tried first |
| [PP-OCRv6](https://github.com/greatv/oar-ocr) on ONNX Runtime | Apache 2.0 | Default OCR, included |
| [Tesseract](https://github.com/tesseract-ocr/tessdata) language packs | Apache 2.0 | Hindi, Gujarati and more (*planned*) |
| [Indra Tiny](https://github.com/datalab-to/indra) | Apache 2.0 | Optional download |
| [Indra OCR](https://github.com/datalab-to/indra) | Modified OpenRAIL-M | Optional download, with Datalab's permission; [licence limits](docs/PLAN.md#ocr-engines-and-licences) apply |

Public builds include only permissively licensed models; other models are downloaded only when you ask. Pagemelt is not affiliated with the makers of these engines.

## Planned usage

```sh
# Desktop app: open Pagemelt and drop a PDF.

# Command line
pagemelt convert report.pdf -o report.md
```

## Building from source

Requirements: Rust (stable, pinned in `rust-toolchain.toml`), Node.js 20+ and pnpm.

```sh
cargo build --workspace          # core, engines, worker, CLI
cargo test --workspace
pnpm -C apps/desktop install
pnpm -C apps/desktop tauri dev   # desktop app
```

*The Rust workspace builds today; the crates are empty until phases 1–2. The desktop app arrives in phase 3.*

## Repository layout

```
crates/pagemelt-core     document model, routing, queue, Markdown output, quality checks
crates/pagemelt-engines  one adapter per OCR/parse engine
crates/pagemelt-worker   separate process, so a bad file cannot crash the app
crates/pagemelt-cli      command line (MCP server in 0.2)
apps/desktop             Tauri 2 shell and React interface
bench/                   test PDFs, expected output, scoring
docs/                    plan, UI spec, wireframes, build plan
```

## Roadmap

| Phase | Goal | Exit test |
| --- | --- | --- |
| 1. Prove quality | Benchmark, table recognition for scans | Scanned tables keep structure on 80% of tests |
| 2. Core and CLI | Library, worker process, CLI | 500-page PDF under 1.5 GB; bad files cannot crash it |
| 3. Desktop app | Review screen, editing, export | Five new users convert and fix a file unaided |
| 4. Public beta | Installers for all three systems | Clean offline install everywhere |
| 5. Version 0.2 | MCP server, watch folder, Hindi and Gujarati | Claude Code converts a PDF via MCP |

Details: [docs/PLAN.md](docs/PLAN.md), [docs/BUILD-PLAN.md](docs/BUILD-PLAN.md), [docs/UI.md](docs/UI.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md) and the [code of conduct](CODE_OF_CONDUCT.md). Credits for engines, models and fonts are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Licence

[Apache 2.0](LICENSE).
