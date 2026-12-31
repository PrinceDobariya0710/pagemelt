# Pagemelt

Turn PDFs into clean, AI-ready Markdown you can check and trust. A free, offline desktop app for Windows, macOS and Linux. No GPU, Python or Docker needed.

> **Status: public beta.** Always check tables, above all in scanned PDFs: in our tests, about a third to a half of the checks on scanned tables passed ([results](bench/RESULTS.md)). Pagemelt has been used on Macs and Windows 11 PCs. The Linux files install and convert a test PDF on GitHub's build machines, but have not been tried on everyday computers yet. Sections marked *planned* do not work yet.

## Install

### macOS

Needs Apple silicon (M1 or later) and macOS 13.4 or later. Open **Terminal**, paste this line and press Return:

```sh
curl -fsSL https://raw.githubusercontent.com/PrinceDobariya0710/pagemelt/main/install.sh | sh
```

It downloads the newest version from [GitHub Releases](https://github.com/PrinceDobariya0710/pagemelt/releases), checks that the file arrived undamaged and puts Pagemelt in Applications. Run it again to update. You can [read the script](install.sh) first.

Pagemelt is not checked ("notarised") by Apple, because that needs a paid developer account. Files downloaded this way skip Apple's check, so install it only if you trust this project. Newer macOS versions may warn you about pasting commands; that is a good habit to keep for any command you did not look up yourself.

**Without Terminal:** download the `.dmg` from [Releases](https://github.com/PrinceDobariya0710/pagemelt/releases), drag **Pagemelt** to **Applications** and open it. macOS blocks it the first time. Go to **System Settings → Privacy & Security** and choose **Open Anyway**.

### Windows

Needs a 64-bit Intel or AMD PC with Windows 10 (version 2004 or later) or 11. Download `Pagemelt_<version>_x64-setup.exe` from [Releases](https://github.com/PrinceDobariya0710/pagemelt/releases) and run it. If SmartScreen says "Windows protected your PC", choose **More info → Run anyway**: the file is not signed yet. For managed installs, use the `.msi`.

### Linux

Needs a 64-bit Intel or AMD PC. Download the file from [Releases](https://github.com/PrinceDobariya0710/pagemelt/releases):

- **Ubuntu 22.04 or later, Debian:** `Pagemelt_<version>_amd64.deb`. In the download folder, run `sudo apt install ./Pagemelt_*.deb`.
- **Other Linux (glibc 2.35 or later):** `Pagemelt_<version>_amd64.AppImage`. Run `chmod +x Pagemelt_*.AppImage`, then open the file.

### First start

Open Pagemelt and drop a PDF. The app works offline from the first start; on Windows 10, the installer may download Microsoft's WebView2 first.

Intel Macs are not supported yet: the ONNX Runtime build Pagemelt uses ships for Apple silicon only.

## What works today

- **Convert:** drag, choose (`O`) or paste (`⌘V`, or `Ctrl+V` on Windows and Linux) PDFs. Pages appear as they finish. A bad file cannot crash the app; parsing runs in a separate process.
- **Review side by side:** the original page, thumbnails and the Markdown. Drag the dividers to resize; hide the page or the Markdown (`⌘⇧1`, `⌘⇧2`; `Ctrl+Shift` on Windows and Linux).
- **Places to check:** "Next to check" (`N`) jumps through doubtful text, broken tables and currency signs the PDF lost (such as ₹), with "Fix all" for repeats.
- **Edit and export:** edit Markdown in place, preview it with tables, copy or export `.md`. Every page is marked `*Page N of T*` … `*End of page N of T*` so AI models know where pages start and end.
- **Library:** folders (move, copy, rename, delete), multi-select, and a summary with the tokens saved compared with sending the PDF to an AI model.
- **Engines:** pick an engine in the top bar and use "Convert again" on any document.


## Troubleshooting

**macOS says "Pagemelt is damaged" or "cannot be opened".** This happens with the `.dmg` from a browser, because the app is not notarised by Apple. Install it with the [Terminal line](#macos) instead, or open **System Settings → Privacy & Security** and choose **Open Anyway**.

**macOS says the app is not supported on this Mac.** This preview needs an Apple silicon Mac (M1 or later) with macOS 13.4 or later. Intel Macs are not supported yet.

**"This file could not be converted: worker exited unexpectedly".** The app's worker or models are missing, for example after copying a Mac app while it was still running from the installer. Quit Pagemelt and install it again; on a Mac, eject the installer first. If one PDF keeps failing, it may be damaged or password-protected; other files still work.

**Indra download fails or stops.** It needs an internet connection to Hugging Face (89 MB for Indra OCR, 1 MB for Indra Tiny). A proxy or firewall can block it. Try again from Settings; a partial or changed file fails its checksum and is never used.

**Scanned PDFs are slow.** Scanned pages run OCR on the CPU, a few seconds per page. Pages with a good text layer skip OCR. Close other heavy apps for large scans.

**Start over with an empty library.** Quit Pagemelt and delete the library folder. Your PDFs are not touched.

| System | Library folder |
| --- | --- |
| macOS | `~/Library/Application Support/dev.pagemelt.app/library` |
| Windows | `%APPDATA%\dev.pagemelt.app\library` |
| Linux | `~/.local/share/dev.pagemelt.app/library` |

### Windows and Linux

- **Windows: "Windows protected your PC".** Unsigned builds trigger SmartScreen. Choose **More info → Run anyway**.
- **Windows: blank window.** Pagemelt needs the Microsoft Edge WebView2 Runtime. It comes with Windows 11, and the installer adds it on Windows 10; otherwise install it from [Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/).
- **Linux: the AppImage does not start.** Ubuntu 22.04 and newer need FUSE 2: `sudo apt install libfuse2` (on 24.04: `libfuse2t64`). Then `chmod +x Pagemelt_*.AppImage`.
- **Linux: missing `libwebkit2gtk-4.1` or `libgtk-3`.** Install the `.deb` with `sudo apt install ./Pagemelt_*.deb`, which pulls them in, or install `libwebkit2gtk-4.1-0 libgtk-3-0` yourself.

Still stuck? [Open an issue](https://github.com/PrinceDobariya0710/pagemelt/issues) with your system, Pagemelt version and what you saw. Do not attach private PDFs.

## Why Pagemelt

Most PDF converters give you Markdown and hope it is right. Pagemelt puts the original page beside its Markdown and points you to the parts that may be wrong: a doubtful number, a table whose rows came apart. Click a paragraph or a table cell and its source lights up on the page.

- **Private:** documents never leave your computer. No account, no upload, no tracking. See the [privacy policy](docs/PRIVACY.md).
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

## Credits, licences and official services

Pagemelt stands on open models and libraries made by others. Each keeps its own licence, and using Pagemelt means accepting those terms too. Full notices: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md); the licence files also ship inside the app.

| Component | Maker | Licence | Official site |
| --- | --- | --- | --- |
| LiteParse (PDF text layer) | LlamaIndex | Apache 2.0 | [github.com/run-llama/liteparse](https://github.com/run-llama/liteparse) |
| PDFium | Google and contributors | BSD-3-Clause / Apache 2.0 | [pdfium.googlesource.com](https://pdfium.googlesource.com/pdfium/) |
| PP-OCRv6, PP-DocLayout, SLANet+ models | PaddlePaddle | Apache 2.0 | [github.com/PaddlePaddle/PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) |
| oar-ocr (Rust runner for the Paddle models) | greatv | Apache 2.0 | [github.com/greatv/oar-ocr](https://github.com/greatv/oar-ocr) |
| ONNX Runtime | Microsoft | MIT | [onnxruntime.ai](https://onnxruntime.ai) |
| Indra Tiny (optional download) | Datalab | Apache 2.0 | [huggingface.co/datalab-to/indra-tiny](https://huggingface.co/datalab-to/indra-tiny) |
| Indra OCR (optional download) | Datalab | Modified AI Pubs OpenRAIL-M, offered with Datalab's permission | [huggingface.co/datalab-to/indra-ocr](https://huggingface.co/datalab-to/indra-ocr) |
| Geist fonts | Vercel | SIL Open Font License 1.1 | [vercel.com/font](https://vercel.com/font) |

Indra OCR is powered by [Datalab](https://www.datalab.to). Its licence allows research, personal use and organisations under $5M gross revenue and $5M funding, and bars products that compete with Datalab. Companies above either limit may use the weights for personal use or research only. The use restrictions in Attachment A of the licence apply to everyone who uses the model; see the [terms of use](TERMS.md). Read [its licence](https://huggingface.co/datalab-to/indra-ocr/blob/b49cce01a91d933d64b99554725185ae77b0a3ed/LICENSE) before you rely on it.

**For heavier use or the best possible Markdown,** use the makers' own hosted services. They run larger models on GPUs and are supported by the teams who built them:

- **Datalab** (makers of Indra, Marker and Surya): [datalab.to](https://www.datalab.to)
- **LlamaIndex LlamaParse** (makers of LiteParse): [llamaindex.ai/llamaparse](https://www.llamaindex.ai/llamaparse)
- **PaddleOCR** (makers of the PP-OCR and layout models): [paddleocr.ai](https://www.paddleocr.ai)

Pagemelt is an independent project and is not affiliated with or endorsed by any of these makers.

## Command line

```sh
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

To build the installers, run the script for your system. The output is in `target/release/bundle/`.

| System | Script | Files |
| --- | --- | --- |
| macOS (Apple silicon) | `bash apps/desktop/scripts/bundle-macos.sh` | `.dmg` |
| Windows (x64) | `pwsh apps/desktop/scripts/bundle-windows.ps1` | `-setup.exe`, `.msi` |
| Ubuntu 22.04 (x64) | `bash apps/desktop/scripts/bundle-linux.sh` | `.deb`, `.AppImage` |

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
| 4. Public beta | Signed installers for all three systems, Intel Macs | Clean offline install everywhere |
| 5. Version 0.2 | MCP server, watch folder, Hindi and Gujarati | Claude Code converts a PDF via MCP |

Details: [docs/PLAN.md](docs/PLAN.md), [docs/RELEASE.md](docs/RELEASE.md), [docs/BUILD-PLAN.md](docs/BUILD-PLAN.md), [docs/UI.md](docs/UI.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md) and the [code of conduct](CODE_OF_CONDUCT.md). Credits for engines, models and fonts are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Licence

[Apache 2.0](LICENSE).
