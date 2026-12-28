#!/usr/bin/env bash
# Download the light OCR/layout/table model set (~50 MB) into a directory ($1, default ./models).
# Every file is checked against the SHA-256 below; files already present and correct are skipped.
# Origins and licences: bench/MODELS.md. Same files as `bench/models.sh light`.
set -euo pipefail

DEST="${1:-./models}"
REL=https://github.com/GreatV/oar-ocr/releases/download

# name|release tag|sha256
FILES=(
  "pp-ocrv6_small_det.onnx|v0.7.0|d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e"
  "pp-ocrv6_small_rec.onnx|v0.7.0|5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634"
  "ppocrv6_dict.txt|v0.7.0|b5f2bfe2bdd9448429e3e82b51c789775d9b42f2403d082b00662eb77e401c5d"
  "pp-doclayout-s.onnx|v0.3.0|c2336493a0a13cd9b9b457ca68aea370b327c362a4a7da4917c2bba96029bceb"
  "pp-lcnet_x1_0_table_cls.onnx|v0.3.0|61ed75151cadba903ec5182f1ffc59e961e52de501c61c5ffeb466346fc65040"
  "slanet_plus.onnx|v0.3.0|3a96a71719247c5d94992fca31266b598c54740388de371f0c75077e2a9e0b55"
  "table_structure_dict_ch.txt|v0.3.0|68d344a84b726e043f390122240ff2b2ced2949b2a80ce9b61ae955054d190ef"
)

# Git Bash on Windows has only sha256sum; older macOS has only shasum.
sha() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -d' ' -f1; }
mkdir -p "$DEST"
for entry in "${FILES[@]}"; do
  IFS='|' read -r name tag want <<<"$entry"
  path="$DEST/$name"
  if [[ -f "$path" && "$(sha "$path")" == "$want" ]]; then
    echo "ok       $name"; continue
  fi
  echo "download $name"
  curl -fL --retry 3 -o "$path.part" "$REL/$tag/$name"
  got="$(sha "$path.part")"
  if [[ "$got" != "$want" ]]; then
    rm -f "$path.part"
    echo "SHA-256 mismatch for $name: got $got, want $want" >&2
    exit 1
  fi
  mv "$path.part" "$path"
done
echo "done: light models in $DEST"
