#!/usr/bin/env bash
# Fill src-tauri/binaries and src-tauri/bundle-resources for the installers: the worker, the
# light models, PDFium and licences. Called by the bundle-* scripts; on Windows it runs in Git Bash.
# PAGEMELT_MODELS names a folder that already has the models; otherwise they are downloaded.
# PAGEMELT_VERSION (such as 0.1.0-beta.1) overrides the version in tauri.conf.json.
set -euo pipefail

cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
tauri="src-tauri"
# Everything in here lands in the app's resource folder (tauri.bundle.conf.json).
res="$tauri/bundle-resources"
target="${CARGO_TARGET_DIR:-$root/target}"

version="${PAGEMELT_VERSION:-}"
if [[ -z "$version" ]]; then
  echo '{}' >"$tauri/bundle-version.conf.json"
elif [[ "$version" =~ ^([0-9]+\.[0-9]+\.[0-9]+)(-[a-z]+\.([0-9]+))?$ ]]; then
  # MSI versions are numbers only, so 0.1.0-beta.2 becomes 0.1.0.2 there.
  msi="${BASH_REMATCH[1]}.${BASH_REMATCH[3]:-0}"
  printf '{"version":"%s","bundle":{"windows":{"wix":{"version":"%s"}}}}\n' "$version" "$msi" \
    >"$tauri/bundle-version.conf.json"
else
  echo "PAGEMELT_VERSION must look like 0.1.0 or 0.1.0-beta.1, got: $version" >&2
  exit 1
fi

rm -rf "$res"
mkdir -p "$res/models" "$res/licences" "$tauri/binaries"

exe=""
link_args=()
case "$(uname -s)" in
  Darwin) pdfium_lib=lib/libpdfium.dylib ;;
  Linux)
    pdfium_lib=lib/libpdfium.so
    # The static ONNX Runtime that `ort` downloads needs glibc 2.38. Microsoft's build of the
    # same version needs 2.28, so the app also runs on Ubuntu 22.04. Keep in step with `ort`.
    ort=onnxruntime-linux-x64-1.31.0
    ort_sha=cc5c72baf5ae5c8238a6841f0897227be2d02826b9cf98eaf02fdefaeeb03a57
    mkdir -p "$target"
    curl -fL --retry 3 -o "$target/$ort.tgz" \
      "https://github.com/microsoft/onnxruntime/releases/download/v1.31.0/$ort.tgz"
    echo "$ort_sha  $target/$ort.tgz" | sha256sum -c -
    tar -xzf "$target/$ort.tgz" -C "$target"
    cp "$target/$ort/lib/libonnxruntime.so.1" "$res/"
    cp "$target/$ort/LICENSE" "$res/licences/onnxruntime-LICENSE"
    cp "$target/$ort/ThirdPartyNotices.txt" "$res/licences/onnxruntime-ThirdPartyNotices.txt"
    export ORT_LIB_PATH="$target/$ort/lib" ORT_PREFER_DYNAMIC_LINK=1
    # From usr/bin to the resource folder, in both the .deb and the AppImage.
    link_args=(-C 'link-arg=-Wl,-rpath,$ORIGIN/../lib/Pagemelt')
    ;;
  MINGW* | MSYS*)
    pdfium_lib=bin/pdfium.dll
    exe=.exe
    ;;
  *) echo "unsupported system: $(uname -s)" >&2; exit 1 ;;
esac

# ${a[@]+...}: macOS ships bash 3.2, where an empty array counts as unset.
cargo rustc --release -p pagemelt-worker --bin pagemelt-worker -- ${link_args[@]+"${link_args[@]}"}
cp "$target/release/pagemelt-worker$exe" "$tauri/binaries/pagemelt-worker-$(rustc --print host-tuple)$exe"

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
if [[ -n "$exe" ]]; then
  pdfium="$(cygpath -u "${pdfium#'\\?\'}")"
fi
cp "$pdfium/../$pdfium_lib" "$res/"
cp "$pdfium/../LICENSE" "$res/licences/pdfium-LICENSE"
cp -R "$pdfium/../licenses" "$res/licences/pdfium"
cp "$root/LICENSE" "$root/THIRD_PARTY_NOTICES.md" "$res/licences/"
