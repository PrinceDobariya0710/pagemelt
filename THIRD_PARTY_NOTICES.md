# Third-party notices

Pagemelt builds on the work below. Pagemelt is not affiliated with any of these projects or their makers.

This list is kept by hand until releases start. From phase 4 it is generated from `Cargo.lock` and `pnpm-lock.yaml`, and every bundled model file is listed with its licence and hash.

## Planned engines and models

| Component | Maker | Licence | Status |
| --- | --- | --- | --- |
| [LiteParse](https://github.com/run-llama/liteparse) | LlamaIndex | Apache 2.0 | Planned; built with `default-features = false` |
| PDFium | Google and contributors | BSD-3-Clause / Apache 2.0 | Planned, through LiteParse |
| [oar-ocr](https://github.com/greatv/oar-ocr) | greatv | Apache 2.0 | Planned |
| PP-OCRv6 models | PaddlePaddle | Apache 2.0 (confirmed per file before shipping) | Planned default OCR |
| ONNX Runtime | Microsoft | MIT | Planned |
| [Tesseract](https://github.com/tesseract-ocr/tesseract) and tessdata | Tesseract contributors | Apache 2.0 | Planned language packs |
| [ureq](https://github.com/algesten/ureq), url, base64 | their authors | MIT or Apache 2.0 | Used to reach a local Chandra server |

## Indra OCR

`crates/pagemelt-engines/src/indra.rs` and `crates/pagemelt-engines/src/indra/` are a Rust port of the inference code of [indra-ocr](https://github.com/datalab-to/indra) 1.3.1, Copyright Datalab, under the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). Changes from the original: translated to Rust, math reading and PDF text-layer reading left out, output escaped for Markdown and HTML.

The model weights are not bundled. When the user asks, Pagemelt downloads them from Hugging Face together with their licence file:

| Models | Maker | Licence |
| --- | --- | --- |
| [Indra OCR](https://huggingface.co/datalab-to/indra-ocr/blob/b49cce01a91d933d64b99554725185ae77b0a3ed/LICENSE) | Datalab | Modified AI Pubs OpenRAIL-M; offered with Datalab's permission |
| [Indra Tiny](https://huggingface.co/datalab-to/indra-tiny/blob/2b41efa372d795ef8e30eb1e44d3e23600dce3bf/LICENSE) | Datalab | Apache 2.0 |

The port also uses the `unicode-bidi`, `unicode-normalization`, `unicode-properties`, `unicode-script`, `crc32fast`, `flate2`, `sha2` (MIT or Apache 2.0) and `rustls` (Apache 2.0, ISC or MIT) crates.

## Engines you run yourself

[Chandra](https://github.com/datalab-to/chandra) by Datalab: code Apache 2.0, [model weights under a modified OpenRAIL-M licence](https://github.com/datalab-to/chandra/blob/master/MODEL_LICENSE). Not bundled or downloaded; Pagemelt sends page images to a server you run on this computer and includes Chandra's Apache 2.0 OCR prompt.

## Fonts

| Font | Maker | Licence |
| --- | --- | --- |
| Geist, Geist Mono | Vercel | SIL Open Font License 1.1 |

## Not included

OCRia-nano (LlamaIndex) is not part of public builds. It uses a modified OpenRAIL-M licence that restricts competing products, and it will be offered as an optional download only with written permission from its maker.
