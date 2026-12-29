# Release plan

How Pagemelt reaches people as an open-source download. Going public and code signing are in [PLAN.md](PLAN.md#when-the-repository-goes-public); this file covers building, publishing and installing.

## Goal

Anyone can download Pagemelt from one page, install it in one step, and convert a PDF without a terminal, an account or a network connection.

## Gates before the first public release

1. Exit test 1 (quality benchmark) passes. `CLAUDE.md` requires it before any public release.
2. The go-public checklist in PLAN.md is done: secret scan, no private PDFs, OCRia out, notices in place.
3. Installers for each system have been installed and used on a clean machine by someone other than the developer.

## Where people download

| Channel | System | Install command or step | When |
| --- | --- | --- | --- |
| **GitHub Releases** (main channel) | All | Download the file for your system | First release |
| Homebrew cask (own tap first) | macOS | `brew install --cask pagemelt/tap/pagemelt` | First release |
| winget | Windows | `winget install Pagemelt.Pagemelt` | After the first signed Windows build |
| AppImage, `.deb` | Linux | Download and run, or `sudo apt install ./pagemelt.deb` | First release |
| Flathub | Linux | `flatpak install flathub dev.pagemelt.app` | After the beta |
| Microsoft Store (MSIX) | Windows | Store page | Optional; removes the SmartScreen warning for free |

The README and a small project page link to the latest GitHub Release, with one button per system that detects the visitor's OS.

## Files in each release

```
Pagemelt_<version>_aarch64.dmg        macOS, Apple silicon
Pagemelt_<version>_x64.dmg            macOS, Intel (once ONNX Runtime for x86_64 is solved)
Pagemelt_<version>_x64-setup.exe      Windows installer (NSIS), bootstraps WebView2
Pagemelt_<version>_x64_en-US.msi      Windows, for managed installs
Pagemelt_<version>_amd64.AppImage     Linux, any distribution
Pagemelt_<version>_amd64.deb          Ubuntu and Debian
SHA256SUMS.txt                        checksums of every file above
```

Every installer carries the light models, PDFium and the worker, so it works offline from the first launch. Indra stays an in-app download.

## How releases are built

All building happens in GitHub Actions, not on a laptop.

1. A tag `v0.1.0` starts `.github/workflows/release.yml`.
2. A matrix job runs on `macos-15` (arm64; GitHub has retired `macos-14`), `windows-latest` and `ubuntu-22.04`. Each job runs `apps/desktop/scripts/bundle-<system>`: `prepare-bundle.sh` fetches the models (SHA-256 checked), builds the worker and copies PDFium, then `pnpm tauri build` makes the installers. The version comes from the tag.
3. Ubuntu 22.04 is the oldest supported base, so the `.deb` and AppImage run on 22.04 and newer. The ONNX Runtime that `ort` downloads needs a newer glibc, so the Linux bundle carries Microsoft's build of the same version; change both together.
4. Each job smoke-tests its installers: install them, convert `apps/desktop/scripts/smoke/smoke.pdf` with the installed worker, models and PDFium, and compare the Markdown. It does not open the app's window.
5. The workflow creates a **draft** release with all files and `SHA256SUMS.txt`. Wins reviews it and publishes it.

Pull requests that touch packaging run the same build and keep the installers as workflow artifacts for five days, without a release.

Every action is pinned to a commit SHA.

## Microsoft Store package

`bundle-msix.ps1` packs the Windows build as an `.msix`, using the identity from Partner Center in `src-tauri/msix/AppxManifest.xml`. Each run keeps it as the workflow artifact `microsoft-store-package`. It is not part of the GitHub release, because Windows installs it only after the Store has signed it.

- **Version:** Store versions cannot start with 0 and must end in 0, so `0.1.0-beta.1` is `1.1.1.0` there and `0.1.0` is `1.1.999.0`.
- **Smoke test:** the workflow signs a copy with a throwaway certificate, installs it, checks that the app stays open, and converts the smoke PDF from an unpacked copy.
- **WebView2:** unlike the `-setup.exe`, an `.msix` cannot install it. Windows 11 includes it.
- **Submission:** Wins uploads the file in Partner Center by hand.

## Updates

Network use is opt-in, so the app never checks for updates by itself.

- Settings gets "Check for updates". When the user presses it, the app reads a signed `latest.json` from GitHub Releases (Tauri updater) and offers to download.
- Updates are signed with the Tauri updater key. The private key lives only in GitHub Actions secrets.
- Homebrew, winget and Flathub users update through their package manager.

## Versions

- `0.1.0-beta.N` for the public beta, `0.1.0` once the phase 4 exit test passes.
- Semantic versioning; the changelog comes from conventional commits.
- A model or engine upgrade is its own release note, with benchmark numbers before and after.

## Order of work

1. Done: `bundle-windows.ps1` and `bundle-linux.sh`, matching `bundle-macos.sh`.
2. `release.yml` producing draft releases with checksums. The builds pass; the draft step still needs its first try, on a `v0.1.0-beta.1` tag in the private repo.
3. Friends test the Windows and Linux files; fix what breaks.
4. Run exit test 1. Go public with the PLAN.md checklist.
5. Publish `v0.1.0-beta.1`; add the Homebrew tap.
6. Signing: Apple Developer ID and notarisation; SignPath or the Microsoft Store for Windows.
7. winget, then Flathub, once signed builds exist.
