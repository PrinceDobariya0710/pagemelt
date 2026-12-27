#!/usr/bin/env bash
# Fetch the Pagemelt benchmark subset into bench/data/ (ignored by git).
#
# Sources, pinned to exact revisions so scores stay comparable:
#   olmOCR-bench (allenai, ODC-BY-1.0): table tests and old scans
#   ParseBench   (llamaindex, Apache-2.0): table pages
# The PDFs keep their original sources' terms, so they are downloaded, never committed.
#
# Subset rule (deterministic): sort source PDFs by name, take the first N.
set -euo pipefail

OLMOCR_REV=54a96a6fb6a2bd3b297e59869491db4d3625b711
PARSEBENCH_REV=c09a5adbece6786e5c09eb7d9c012b22e83cadaa
N_OLMOCR_TABLES=${N_OLMOCR_TABLES:-30}
N_OLD_SCANS=${N_OLD_SCANS:-10}
N_PB_EASY=${N_PB_EASY:-14}
N_PB_HARD=${N_PB_HARD:-6}

DATA="$(cd "$(dirname "$0")" && pwd)/data"
OLMOCR="https://huggingface.co/datasets/allenai/olmOCR-bench/resolve/$OLMOCR_REV/bench_data"
PARSEBENCH="https://huggingface.co/datasets/llamaindex/ParseBench/resolve/$PARSEBENCH_REV"
mkdir -p "$DATA/olmocr/pdfs" "$DATA/parsebench"

fetch() { # url dest; skips files already present
    [ -s "$2" ] && return 0
    mkdir -p "$(dirname "$2")"
    # Some source names contain spaces; -g stops curl treating brackets as globs.
    curl -gsfL --retry 3 -o "$2.part" "${1// /%20}" || { echo "fetch failed: $1" >&2; return 1; }
    mv "$2.part" "$2"
}

fetch "$OLMOCR/table_tests.jsonl" "$DATA/olmocr/table_tests.jsonl"
fetch "$OLMOCR/old_scans.jsonl" "$DATA/olmocr/old_scans.jsonl"
fetch "$PARSEBENCH/table.jsonl" "$DATA/parsebench/table.jsonl"

# Pick the subset with jq-free parsing: every line has a "pdf" field.
pdf_names() { grep -o '"pdf": *"[^"]*"' "$1" | sed 's/.*"pdf": *"//; s/"$//' | sort -u; }

pdf_names "$DATA/olmocr/table_tests.jsonl" | head -n "$N_OLMOCR_TABLES" > "$DATA/olmocr/subset.txt"
pdf_names "$DATA/olmocr/old_scans.jsonl" | head -n "$N_OLD_SCANS" >> "$DATA/olmocr/subset.txt"
grep '"easy"' "$DATA/parsebench/table.jsonl" | pdf_names /dev/stdin | head -n "$N_PB_EASY" > "$DATA/parsebench/subset.txt"
grep '"hard"' "$DATA/parsebench/table.jsonl" | pdf_names /dev/stdin | head -n "$N_PB_HARD" >> "$DATA/parsebench/subset.txt"

while read -r pdf; do fetch "$OLMOCR/pdfs/$pdf" "$DATA/olmocr/pdfs/$pdf"; done < "$DATA/olmocr/subset.txt"
while read -r pdf; do fetch "$PARSEBENCH/$pdf" "$DATA/parsebench/$pdf"; done < "$DATA/parsebench/subset.txt"

echo "olmOCR-bench: $(wc -l < "$DATA/olmocr/subset.txt") PDFs; ParseBench: $(wc -l < "$DATA/parsebench/subset.txt") PDFs; in $DATA"
