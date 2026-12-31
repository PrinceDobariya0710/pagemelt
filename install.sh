#!/bin/sh
# Install the newest Pagemelt release on an Apple silicon Mac:
#   curl -fsSL https://raw.githubusercontent.com/PrinceDobariya0710/pagemelt/main/install.sh | sh
#
# It downloads the .dmg from GitHub Releases, checks it, and copies Pagemelt.app to Applications.
# It never asks for a password. The preview is not notarised by Apple: a file that curl downloads
# is not marked as quarantined, so macOS opens the app without its usual check of the developer.
# To install another version or folder, set PAGEMELT_VERSION or PAGEMELT_DIR.
set -eu

repo=PrinceDobariya0710/pagemelt
releases="https://github.com/$repo/releases"
tmp=

fail() {
  echo "Pagemelt was not installed: $1" >&2
  exit 1
}

clean_up() {
  [ -n "$tmp" ] || return 0
  if [ -d "$tmp/dmg/Pagemelt.app" ]; then hdiutil detach -quiet -force "$tmp/dmg" || return 0; fi
  rm -rf "$tmp"
}

check_mac() {
  [ "$(uname -s)" = Darwin ] || fail "this script is for macOS. Windows and Linux files: $releases"
  # uname says x86_64 in a Rosetta terminal, so ask for the chip itself.
  [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = 1 ] ||
    fail "it needs an Apple silicon Mac (M1 or later)."
  sw_vers -productVersion | awk -F. '{ exit !($1 > 13 || ($1 == 13 && $2 >= 4)) }' ||
    fail "it needs macOS 13.4 or later."
  if pgrep -x pagemelt-desktop >/dev/null; then fail "quit Pagemelt first, then run this again."; fi
}

# The newest published release, previews included ("releases/latest" leaves previews out).
newest_version() {
  list=$(curl -fsSL "https://api.github.com/repos/$repo/releases?per_page=1") ||
    fail "could not reach GitHub. Try again later, or download it from $releases"
  echo "$list" | sed -n 's/.*"tag_name": *"v\([^"]*\)".*/\1/p' | head -n 1
}

main() {
  check_mac
  version=${PAGEMELT_VERSION:-$(newest_version)}
  [ -n "$version" ] || fail "no release found at $releases"
  dir=${PAGEMELT_DIR:-/Applications}
  if [ ! -w "$dir" ]; then
    dir="$HOME/Applications"
    mkdir -p "$dir"
  fi

  tmp=$(mktemp -d)
  trap clean_up EXIT
  trap 'exit 1' HUP INT TERM

  file="Pagemelt_${version}_aarch64.dmg"
  echo "Downloading Pagemelt $version"
  curl -fL --progress-bar -o "$tmp/$file" "$releases/download/v$version/$file" ||
    fail "the download failed. Check your connection and try again."
  curl -fsSL -o "$tmp/SHA256SUMS.txt" "$releases/download/v$version/SHA256SUMS.txt" ||
    fail "the checksum file could not be downloaded."
  # Catches a damaged download only: whoever can change the release can change this list too.
  (cd "$tmp" && grep -F "  $file" SHA256SUMS.txt | shasum -a 256 -c - >/dev/null 2>&1) ||
    fail "the download is damaged. Try again."

  mkdir "$tmp/dmg"
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/dmg" "$tmp/$file" ||
    fail "the disk image could not be opened."
  # Copy and check the new app before touching an installed one.
  ditto "$tmp/dmg/Pagemelt.app" "$tmp/Pagemelt.app" || fail "the app could not be copied."
  codesign --verify --deep --strict "$tmp/Pagemelt.app" || fail "the app is damaged."

  app="$dir/Pagemelt.app"
  if [ -e "$app" ]; then
    mv "$app" "$tmp/old.app" || fail "the old version in $dir could not be replaced."
  fi
  if ! mv "$tmp/Pagemelt.app" "$app"; then
    rm -rf "$app"
    if [ -e "$tmp/old.app" ]; then mv "$tmp/old.app" "$app"; fi
    fail "could not write to $dir."
  fi
  echo "Installed Pagemelt $version in $dir. Open it from there or with Spotlight."
}

# Last line on purpose: a script cut off while downloading runs nothing.
main
