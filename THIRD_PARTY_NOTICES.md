# Third-party notices

Pagemelt builds on the work below. Pagemelt is not affiliated with any of these projects or their makers.

This list is kept by hand until releases start. From phase 4 it is generated from `Cargo.lock` and `pnpm-lock.yaml`, and every bundled model file is listed with its licence and hash.

## Engines and models in the desktop app

| Component | Maker | Licence | Status |
| --- | --- | --- | --- |
| [LiteParse](https://github.com/run-llama/liteparse) =2.26.0 | LlamaIndex | Apache 2.0 | Included; built with `default-features = false` |
| [PDFium](https://pdfium.googlesource.com/pdfium/) | Google and contributors | BSD-3-Clause / Apache 2.0 | Included, through LiteParse; its licence files ship in the app |
| [oar-ocr](https://github.com/greatv/oar-ocr) 0.12 | greatv | Apache 2.0 | Included |
| PP-OCRv6 small (detection, recognition), PP-DocLayout-S, PP-LCNet table classifier, SLANet+ | [PaddlePaddle](https://github.com/PaddlePaddle/PaddleOCR) | Apache 2.0 | Included, default OCR, layout and table models |
| [ONNX Runtime](https://onnxruntime.ai) (through `ort` 2.0.0-rc.15) | Microsoft | MIT | Included; the Linux files carry Microsoft's own build with its notices |
| [Visual C++ runtime](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist) | Microsoft | Visual Studio redistributable terms | Windows installers only |
| [Tesseract](https://github.com/tesseract-ocr/tesseract) and tessdata | Tesseract contributors | Apache 2.0 | Planned language packs |
| [ureq](https://github.com/algesten/ureq) | its authors | MIT or Apache 2.0 | Used to download models the user asks for |

## Indra OCR

`crates/pagemelt-engines/src/indra.rs` and `crates/pagemelt-engines/src/indra/` are a Rust port of the inference code of [indra-ocr](https://github.com/datalab-to/indra) 1.3.1, Copyright Datalab, under the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). Changes from the original: translated to Rust, math reading and PDF text-layer reading left out, output escaped for Markdown and HTML.

The model weights are not bundled. When the user asks, Pagemelt downloads them from Hugging Face together with their licence file:

| Models | Maker | Licence |
| --- | --- | --- |
| [Indra OCR](https://huggingface.co/datalab-to/indra-ocr/blob/b49cce01a91d933d64b99554725185ae77b0a3ed/LICENSE) | Datalab | Modified AI Pubs OpenRAIL-M; offered with Datalab's permission |
| [Indra Tiny](https://huggingface.co/datalab-to/indra-tiny/blob/2b41efa372d795ef8e30eb1e44d3e23600dce3bf/LICENSE) | Datalab | Apache 2.0 |

Powered by [Datalab](https://www.datalab.to). This credit does not mean that Datalab endorses Pagemelt.

The use restrictions in Attachment A of the Indra OCR licence apply to anyone who uses the model. Companies above $5M in revenue or in funding may use its weights for personal use or research only. See the [terms of use](https://github.com/PrinceDobariya0710/pagemelt/blob/main/TERMS.md).

The port also uses the `unicode-bidi`, `unicode-normalization`, `unicode-properties`, `unicode-script`, `crc32fast`, `flate2`, `sha2` (MIT or Apache 2.0) and `rustls` (Apache 2.0, ISC or MIT) crates.

## Fonts

| Font | Maker | Licence |
| --- | --- | --- |
| Geist, Geist Mono | Vercel | SIL Open Font License 1.1 |

## Not included

OCRia-nano (LlamaIndex) is not part of public builds. It uses a modified OpenRAIL-M licence that restricts competing products, and it will be offered as an optional download only with written permission from its maker.
