#!/usr/bin/env bash
# Convert smoke/smoke.pdf with the worker, models and PDFium of an installed Pagemelt and compare
# the Markdown. Page 1 has a text layer; page 2 is a picture, so it needs OCR.
# Usage: smoke-test.sh <pagemelt command line> <folder with the worker> <folder with the resources>
set -euo pipefail

cli="$1" programs="$2" resources="$3"
here="$(cd "$(dirname "$0")" && pwd)"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT

# The command line starts the worker next to itself.
cp "$cli" "$programs/"
PDFIUM_LIB_PATH="$resources" "$programs/$(basename "$cli")" convert "$here/smoke/smoke.pdf" \
  --models "$resources/models" --output "$out/smoke.md"
diff "$here/smoke/smoke.md" "$out/smoke.md"
echo "smoke test passed: $programs"
