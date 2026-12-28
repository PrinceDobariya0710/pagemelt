#!/usr/bin/env bash
# Exit test 1: convert the benchmark PDFs with the shipping command line and score the Markdown.
# Needs bench/fetch.sh and scripts/fetch-models.sh first. Results go to bench/data/results/.
set -euo pipefail

cd "$(dirname "$0")/.."
export PAGEMELT_MODELS="${PAGEMELT_MODELS:-$PWD/models}"
bin="${CARGO_TARGET_DIR:-target}/release"
data=bench/data
out="$data/results/pagemelt"

cargo build --release -p pagemelt-cli -p pagemelt-worker -p pagemelt-bench
rm -rf "$out"
"$bin/score" scans "$data/scans"

convert() { # input folder, output name
  mkdir -p "$out/$2"
  local start=$SECONDS f
  for f in "$1"/*.pdf; do
    # A failed file scores zero; the run goes on.
    "$bin/pagemelt" convert "$f" -o "$out/$2/$(basename "$f" .pdf).md" 2>>"$out/$2.log" ||
      echo "failed: $f"
  done
  echo "$2: $((SECONDS - start)) s"
}
convert "$data/scans" scanned
convert "$data/olmocr/pdfs/tables" digital
convert "$data/olmocr/pdfs/old_scans" old_scans

"$bin/score" check "$out/scanned" tables >"$out/scanned.txt"
"$bin/score" check "$out/digital" tables >"$out/digital.txt"
"$bin/score" check "$out/old_scans" old_scans >"$out/old_scans.txt"
for r in scanned digital old_scans; do echo "$r | $(tail -1 "$out/$r.txt")"; done
