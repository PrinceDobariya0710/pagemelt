#!/usr/bin/env bash
# Test install.sh on a Mac with a tiny made-up app and a fake curl, so it needs no network.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export SERVED="$work/served" PAGEMELT_DIR="$work/apps"
mkdir -p "$SERVED" "$PAGEMELT_DIR" "$work/bin"

cat > "$work/bin/curl" <<'FAKE'
#!/bin/sh
for url; do :; done # the URL is the last argument
case $url in *api.github.com*) file=releases.json ;; *) file=${url##*/} ;; esac
while [ $# -gt 1 ]; do [ "$1" = -o ] && out=$2; shift; done
cat "$SERVED/$file" > "${out:-/dev/stdout}"
FAKE
chmod +x "$work/bin/curl"
export PATH="$work/bin:$PATH"

release() { # version
  local app="$work/src/Pagemelt.app/Contents" dmg="Pagemelt_$1_aarch64.dmg"
  rm -rf "$work/src" && mkdir -p "$app/MacOS"
  cp /usr/bin/true "$app/MacOS/pagemelt"
  /usr/libexec/PlistBuddy -c "Add :CFBundleExecutable string pagemelt" \
    -c "Add :CFBundleIdentifier string dev.pagemelt.test" \
    -c "Add :CFBundleShortVersionString string $1" "$app/Info.plist" >/dev/null
  codesign --force --sign - "$work/src/Pagemelt.app" 2>/dev/null
  hdiutil create -quiet -srcfolder "$work/src" -volname Pagemelt "$SERVED/$dmg"
  (cd "$SERVED" && shasum -a 256 "$dmg" > SHA256SUMS.txt)
  printf '[\n  {\n    "tag_name": "v%s",\n    "name": "x"\n  }\n]\n' "$1" > "$SERVED/releases.json"
}
installed() { /usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$PAGEMELT_DIR/Pagemelt.app/Contents/Info.plist"; }
expect() { [ "$2" = "$3" ] || { echo "FAILED: $1: expected '$3', got '$2'" >&2; exit 1; }; echo "ok: $1"; }

release 1.0.0-beta.1
sh "$root/install.sh" >/dev/null 2>&1
expect "installs the newest release" "$(installed)" 1.0.0-beta.1

release 1.0.0-beta.2
sh "$root/install.sh" >/dev/null 2>&1
expect "replaces an older version" "$(installed)" 1.0.0-beta.2

release 1.0.0-beta.3
echo changed >> "$SERVED/Pagemelt_1.0.0-beta.3_aarch64.dmg"
if message="$(sh "$root/install.sh" 2>&1)"; then message="no error"; fi
case $message in *"the download is damaged"*) message=refused ;; esac
expect "refuses a damaged download" "$message" refused
expect "keeps the installed version after a failure" "$(installed)" 1.0.0-beta.2

sed '$d' "$root/install.sh" | PAGEMELT_VERSION=none sh
expect "a cut-off script does nothing" "$(installed)" 1.0.0-beta.2
expect "leaves only the app behind" "$(ls -A "$PAGEMELT_DIR")" Pagemelt.app
# Making the images above can leave some of them open for a while; those are in served/.
expect "leaves no disk image open" \
  "$(hdiutil info | grep "Pagemelt_1.0.0-beta" | grep -vc /served/ || true)" 0
