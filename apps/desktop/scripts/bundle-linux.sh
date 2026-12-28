#!/usr/bin/env bash
# Build the .deb and the AppImage with the worker, the light models, PDFium and ONNX Runtime inside.
# Build on Ubuntu 22.04: the files run on the build system's glibc and newer.
# Options are environment variables, listed in prepare-bundle.sh.
#
# shortcut: x86_64 only; add arm64 when someone asks for it.
set -euo pipefail

cd "$(dirname "$0")/.."
scripts/prepare-bundle.sh
pnpm tauri build --config src-tauri/tauri.bundle.conf.json \
  --config src-tauri/bundle-version.conf.json --bundles deb,appimage
