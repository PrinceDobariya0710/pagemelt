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
| [Indra Tiny](https://github.com/datalab-to/indra) | Datalab | Apache 2.0 | Optional, planned |

## Engines you run yourself

[Chandra](https://github.com/datalab-to/chandra) by Datalab: code Apache 2.0, [model weights under a modified OpenRAIL-M licence](https://github.com/datalab-to/chandra/blob/master/MODEL_LICENSE). Not bundled or downloaded; Pagemelt sends page images to a server you run on this computer and includes Chandra's Apache 2.0 OCR prompt.

## Fonts

| Font | Maker | Licence |
| --- | --- | --- |
| Geist, Geist Mono | Vercel | SIL Open Font License 1.1 |

## Not included

OCRia-nano (LlamaIndex) and Indra OCR (Datalab) are not part of public builds. They use modified OpenRAIL-M licences that restrict competing products, and they will be offered as optional downloads only with written permission from their makers.
