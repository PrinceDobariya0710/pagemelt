# Exit test 1 results

Run `bench/fetch.sh`, `scripts/fetch-models.sh`, then `bench/run.sh`. Tests are from olmOCR-bench: 30 pages with tables (183 checks) and 10 old scans (58 checks). "Scanned" is the same 30 table pages rendered at 200 dpi with mild scan damage and no text layer.

## 28 Dec 2026, lost tables rebuilt from their lines (Apple silicon): **not passed**

A table the layout model calls a picture, or the table model returns nothing for, is now rebuilt from the positions of the lines already read.

| Test | Before | After |
| --- | --- | --- |
| **Scanned tables** (30 pages) | 41 of 183 (22%) | 95 of 183 (52%) |
| Pages fully right | 3 of 30 | 8 of 30 |
| **Unseen scanned tables** (pages 31 to 60 of the same list) | 37 of 154 (24%) | 55 of 154 (36%) |
| Pages fully right | 3 of 30 | 3 of 30 |
| Same tables, digital PDF | 86 of 183 (47%) | unchanged |
| Old scans | 20 of 58 (34%) | unchanged |

No check that passed before fails now, and the 30 scans still take 54 seconds. On 4 of the first 30 scans the layout model marks no table area at all, so those are still lost.

## 28 Dec 2026, Pagemelt 0.1.0-beta.1 (Apple silicon): **not passed**

The target is structure kept on at least 80% of scanned tables, and better overall quality than MDFlux.

| Test | Checks passed | Pages fully right |
| --- | --- | --- |
| **Scanned tables** | 41 of 183 (22%) | 3 of 30 (10%) |
| Same tables, digital PDF | 86 of 183 (47%) | 9 of 30 (30%) |
| Old scans | 20 of 58 (34%) | 0 of 10 |

MDFlux has not been run yet.

Why checks on scanned tables fail:

| Cause | Shipping models | Larger models |
| --- | --- | --- |
| Table not found | 82 | 0 |
| Text read, but cells merged or split | 26 | 56 |
| Cell found, wrong neighbours | 22 | 27 |
| Text misread or missing | 12 | 40 |
| **Checks passed** | **41 (22%)** | **60 (33%)** |

The larger set is PP-DocLayoutV4, SLANeXt wired and RT-DETR-L cell detection (`bench/models.sh full`), run through the bench converter, where the shipping models score 38 of 183. It took 69 seconds for the 30 pages, against 54.

On 12 of the 30 scans the whole table came out as an empty `![Figure]()`.
