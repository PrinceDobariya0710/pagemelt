# Build the NSIS .exe and the .msi with the worker, the light models and PDFium inside.
# Both install the WebView2 runtime when it is missing (Tauri's default bootstrapper).
# Needs Git for Windows and the Visual Studio C++ tools.
# Options are environment variables, listed in prepare-bundle.sh.
#
# shortcut: x64 only and unsigned, so SmartScreen warns; signing is phase 4.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true # needs PowerShell 7.4

Set-Location "$PSScriptRoot/.."

# Plain `bash` can be WSL's; the scripts need the one that comes with Git.
$git = Split-Path (Split-Path (Get-Command git).Source)
& "$git/bin/bash.exe" scripts/prepare-bundle.sh

# ONNX Runtime needs the Visual C++ runtime, which a clean Windows does not have.
$vs = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products * -property installationPath
$crt = Get-ChildItem "$vs/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw "no Visual C++ runtime under $vs/VC/Redist" }
Copy-Item "$crt/*.dll" src-tauri/bundle-resources/

pnpm tauri build --config src-tauri/tauri.bundle.conf.json --config src-tauri/bundle-version.conf.json --bundles nsis,msi
