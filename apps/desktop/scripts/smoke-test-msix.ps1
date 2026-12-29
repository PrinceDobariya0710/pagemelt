# Install a Microsoft Store package the way Windows would, open it, and convert smoke/smoke.pdf
# with its files. For a build machine only: Windows installs signed packages only, so this
# trusts a throwaway certificate on the whole computer. Needs administrator rights.
param([Parameter(Mandatory)][string]$msix, [Parameter(Mandatory)][string]$cli)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true # needs PowerShell 7.4

$kit = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/10.*/x64/signtool.exe" |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 | Split-Path
$copy = "$env:RUNNER_TEMP\test.msix"
Copy-Item $msix $copy
[xml]$manifest = Get-Content "$PSScriptRoot/../src-tauri/msix/AppxManifest.xml" -Raw
$id = $manifest.Package.Identity
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $id.Publisher -CertStoreLocation Cert:\CurrentUser\My
$people = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPeople', 'LocalMachine')
$people.Open('ReadWrite')
$people.Add((Get-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)"))
$people.Close()
& "$kit/signtool.exe" sign /fd SHA256 /sha1 $cert.Thumbprint $copy
# PowerShell 7 cannot always load the Appx module itself.
Import-Module Appx -UseWindowsPowerShell -WarningAction Ignore
Add-AppxPackage $copy
$package = Get-AppxPackage $id.Name
if (-not $package) { throw 'the package did not install' }
"installed $($package.PackageFullName)"

Start-Process "shell:AppsFolder\$($package.PackageFamilyName)!Pagemelt"
Start-Sleep 15
$app = Get-Process pagemelt-desktop -ErrorAction Ignore
if (-not $app) { throw 'the installed app did not stay open' }
if ($app.Path -notlike "$($package.InstallLocation)*") { throw "started the wrong copy: $($app.Path)" }
$app | Stop-Process

# The install folder is read-only, so the conversion runs from an unpacked copy.
& "$kit/makeappx.exe" unpack /p $copy /d "$env:RUNNER_TEMP\msix" | Out-Null
$here = $PSScriptRoot -replace '\\', '/'
$dir = "$env:RUNNER_TEMP\msix" -replace '\\', '/'
& "$env:ProgramFiles/Git/bin/bash.exe" "$here/smoke-test.sh" $cli $dir $dir
