# Pack the program bundle-windows.ps1 has just built as an .msix for the Microsoft Store.
# The Store signs it, so it is unsigned here and Windows will not install it directly.
#
# shortcut: an .msix cannot install the WebView2 runtime. Windows 11 has it, and so do
# updated copies of Windows 10; show a message in the app if testers hit a PC without it.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true # needs PowerShell 7.4

Set-Location "$PSScriptRoot/.."
$release = "$($env:CARGO_TARGET_DIR ?? '../../target')/release"

# Store versions cannot start with 0 and must end in .0, so 0.1.0-beta.2 becomes 1.1.2.0 and
# 0.1.0 becomes 1.1.999.0: always higher than its betas.
# shortcut: alpha.1 and beta.1 get the same number; use one pre-release label per version.
$version = $env:PAGEMELT_VERSION ? $env:PAGEMELT_VERSION : '0.0.0'
if ($version -notmatch '^(\d+)\.(\d+)\.(\d+)(-[a-z]+\.(\d+))?$') { throw "unexpected version: $version" }
$pre = $Matches[5] ? [int]$Matches[5] : 999
if ($Matches[5] -and $pre -ge 999) { throw "pre-release number too high: $version" }
$store = "$([int]$Matches[1] + 1).$($Matches[2]).$([int]$Matches[3] * 1000 + $pre).0"

$out = "$release/bundle/msix"
$layout = "$out/layout"
Remove-Item $out -Recurse -Force -ErrorAction Ignore
New-Item "$layout/Assets" -ItemType Directory | Out-Null
Copy-Item "$release/pagemelt-desktop.exe", "$release/pagemelt-worker.exe" $layout
Copy-Item src-tauri/bundle-resources/* $layout -Recurse
foreach ($logo in 'StoreLogo', 'Square44x44Logo', 'Square150x150Logo') {
  Copy-Item "src-tauri/icons/$logo.png" "$layout/Assets/"
}
[xml]$manifest = Get-Content src-tauri/msix/AppxManifest.xml -Raw
$manifest.Package.Identity.Version = $store
$manifest.Save("$(Resolve-Path $layout)/AppxManifest.xml")

$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/10.*/x64/makeappx.exe" |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $makeappx) { throw 'makeappx.exe not found: install the Windows SDK' }
& $makeappx pack /o /d $layout /p "$out/Pagemelt_${version}_x64.msix"
Remove-Item $layout -Recurse -Force
