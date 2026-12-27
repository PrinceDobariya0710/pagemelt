# Spike models

Throwaway phase-1 experiment: which models keep rows and columns of scanned tables. Fetch with `bench/models.sh light|full` (SHA-256 checked, stored in `bench/data/models/`, git-ignored). Files are mirrored by the oar-ocr project at <https://github.com/GreatV/oar-ocr/releases> and converted to ONNX from PaddlePaddle's models. Licences below were read from each Hugging Face model card on 2026-12-27 (metadata line `License: apache-2.0`).

Evidence for every row: the card URL in "Upstream" shows `License: apache-2.0`; re-verified on 2026-12-27 through the Hugging Face API (`cardData.license` = `apache-2.0` for all nine model cards). oar-ocr itself states no licence for these weights. Cards were read through a page summariser, so re-check the card before shipping any file.

| File | Set | Size | Download (tag) | Upstream (PaddleX model) | Licence |
| --- | --- | --- | --- | --- | --- |
| pp-ocrv6_small_det.onnx | light | 9.4 MiB | v0.7.0 | [PP-OCRv6_small_det](https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det) | Apache-2.0 (card) |
| pp-ocrv6_small_rec.onnx | light | 20.2 MiB | v0.7.0 | [PP-OCRv6_small_rec](https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec) | Apache-2.0 (card) |
| ppocrv6_dict.txt | light | 73 KiB | v0.7.0 | Character list shipped with PP-OCRv6 in [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) | Apache-2.0 (repo licence; no separate card) |
| pp-doclayout-s.onnx | light | 4.7 MiB | v0.3.0 | [PP-DocLayout-S](https://huggingface.co/PaddlePaddle/PP-DocLayout-S) | Apache-2.0 (card) |
| pp-lcnet_x1_0_table_cls.onnx | light | 6.5 MiB | v0.3.0 | [PP-LCNet_x1_0_table_cls](https://huggingface.co/PaddlePaddle/PP-LCNet_x1_0_table_cls) | Apache-2.0 (card) |
| slanet_plus.onnx | light | 7.4 MiB | v0.3.0 | [SLANet_plus](https://huggingface.co/PaddlePaddle/SLANet_plus) | Apache-2.0 (card) |
| table_structure_dict_ch.txt | light | 578 B | v0.3.0 | Token list from PaddleOCR (`ppocr/utils/dict/table_structure_dict_ch.txt`) | Apache-2.0 (repo licence; no separate card) |
| pp-doclayoutv4.onnx | full | 130.5 MiB | v0.11.2 | [PP-DocLayoutV4](https://huggingface.co/PaddlePaddle/PP-DocLayoutV4) | Apache-2.0 (card) |
| slanext_wired.onnx | full | 350.7 MiB | v0.3.0 | [SLANeXt_wired](https://huggingface.co/PaddlePaddle/SLANeXt_wired) | Apache-2.0 (card) |
| rt-detr-l_wired_table_cell_det.onnx | full | 123.3 MiB | v0.3.0 | [RT-DETR-L_wired_table_cell_det](https://huggingface.co/PaddlePaddle/RT-DETR-L_wired_table_cell_det) | Apache-2.0 (card) |
| rt-detr-l_wireless_table_cell_det.onnx | full | 123.3 MiB | v0.3.0 | [RT-DETR-L_wireless_table_cell_det](https://huggingface.co/PaddlePaddle/RT-DETR-L_wireless_table_cell_det) | Apache-2.0 (card) |

Two caveats before any file ships in an installer: the ONNX conversions are third-party builds of Apache-2.0 weights (keep the NOTICE and attribution), and the two dictionary files have no model card of their own, so their Apache-2.0 status rests on the PaddleOCR repository licence. No file is marked UNCONFIRMED, but the dictionaries are the weakest evidence.

## Runtime libraries

- **PDFium**: statically linked. `liteparse-pdfium-sys` downloads a prebuilt PDFium at build time into `~/Library/Caches/pdfium-rs/chromium_<n>/pdfium-<os>-<arch>/lib` (macOS path seen in the linker line). Nothing to install at runtime on macOS.
- **ONNX Runtime**: `oar-ocr` feature `download-binaries` (`ort` 2.0.0-rc.15) fetches ONNX Runtime at build time into `~/Library/Caches/ort.pyke.io/`; also static. Network at build time only. The shipped app will need a vetted, pinned source instead.
- **macOS link fix**: `bench/build.rs` links clang's `libclang_rt.osx.a` because ONNX Runtime's CoreML code needs `___isPlatformVersionAtLeast`. Requires Xcode command line tools.
