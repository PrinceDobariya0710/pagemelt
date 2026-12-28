#!/usr/bin/env bash
# Build Pagemelt.app and its .dmg with the worker, the light models and PDFium inside.
# Options are environment variables, listed in prepare-bundle.sh.
#
# shortcut: Apple silicon only, ad-hoc signed and not notarised; real signing and
# Intel are phase 4.
# shortcut: entitlements.plist turns library validation off so the ad-hoc signed
# app can load libpdfium.dylib; sign with a Developer ID and drop the
# entitlement before public release.
set -euo pipefail

cd "$(dirname "$0")/.."
scripts/prepare-bundle.sh
pnpm tauri build --config src-tauri/tauri.bundle.conf.json \
  --config src-tauri/bundle-version.conf.json --bundles app,dmg
