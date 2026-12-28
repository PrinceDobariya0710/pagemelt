#!/usr/bin/env bash
# Build Pagemelt.app and its .dmg with the worker, the light models and PDFium inside.
# PAGEMELT_MODELS names a folder that already has the models; otherwise they are downloaded.
#
# shortcut: Apple silicon only, ad-hoc signed and not notarised; real signing,
# Intel, Linux and Windows packaging are phase 4.
# shortcut: entitlements.plist turns library validation off so the ad-hoc signed
# app can load libpdfium.dylib; sign with a Developer ID and drop the
# entitlement before public release.
set -euo pipefail

cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
tauri="src-tauri"
res="$tauri/bundle-resources"
target="${CARGO_TARGET_DIR:-$root/target}"

cargo build --release -p pagemelt-worker
mkdir -p "$tauri/binaries"
cp "$target/release/pagemelt-worker" "$tauri/binaries/pagemelt-worker-$(rustc --print host-tuple)"

rm -rf "$res"
mkdir -p "$res/models"
if [[ -n "${PAGEMELT_MODELS:-}" ]]; then
  for f in pp-ocrv6_small_det.onnx pp-ocrv6_small_rec.onnx ppocrv6_dict.txt pp-doclayout-s.onnx \
    pp-lcnet_x1_0_table_cls.onnx slanet_plus.onnx table_structure_dict_ch.txt; do
    cp "$PAGEMELT_MODELS/$f" "$res/models/"
  done
fi
# Checks every SHA-256 and downloads what is missing.
"$root/scripts/fetch-models.sh" "$res/models"

# PDFium is loaded at run time, from the folder the build script downloaded it to.
pdfium="$(grep -rh '^cargo:rustc-env=PDFIUM_LIB_DIR=' "$target"/release/build/liteparse-pdfium-sys* | tail -1 | cut -d= -f3-)"
cp "$pdfium/libpdfium.dylib" "$res/"
mkdir -p "$res/licences"
cp "$pdfium/../LICENSE" "$res/licences/pdfium-LICENSE"
cp -R "$pdfium/../licenses" "$res/licences/pdfium"
cp "$root/LICENSE" "$root/THIRD_PARTY_NOTICES.md" "$res/licences/"

pnpm tauri build --config "$tauri/tauri.bundle.conf.json" --bundles app,dmg
