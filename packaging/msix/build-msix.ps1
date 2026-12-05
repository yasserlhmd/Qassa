# Packs an already built Qassa (pnpm tauri build on Windows) into an unsigned
# .msix for the Microsoft Store. Run from the repository root:
#   pwsh packaging/msix/build-msix.ps1 -Version 0.2.0 -OutDir dist
# Needs the Windows 10/11 SDK (makeappx.exe; GitHub's windows-latest has it) and
# the Partner Center identity in these environment variables:
#   MSIX_IDENTITY_NAME, MSIX_PUBLISHER, MSIX_PUBLISHER_DISPLAY_NAME
# release.yml runs this only when those are set as repository variables.
param(
  [Parameter(Mandatory = $true)][string]$Version,
  [string]$OutDir = "dist"
)
$ErrorActionPreference = "Stop"

foreach ($v in "MSIX_IDENTITY_NAME", "MSIX_PUBLISHER", "MSIX_PUBLISHER_DISPLAY_NAME") {
  if (-not [Environment]::GetEnvironmentVariable($v)) { throw "$v is not set (see packaging/README.md, Microsoft Store)" }
}

$tauri = "apps/desktop/src-tauri"
$stage = Join-Path ([IO.Path]::GetTempPath()) "qassa-msix"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$stage/Assets" | Out-Null

# The program (named like the installed one), its AI helpers and the FFmpeg DLLs,
# laid out as Tauri's installer lays them out.
Copy-Item "target/release/qassa-desktop.exe" "$stage/Qassa.exe"
Get-ChildItem "$tauri/binaries" -Filter "qassa-think*.exe" | ForEach-Object {
  Copy-Item $_.FullName (Join-Path $stage ($_.Name -replace '-x86_64-pc-windows-msvc', ''))
}
Copy-Item "$tauri/ffmpeg/*.dll" $stage

Copy-Item "$tauri/icons/StoreLogo.png" "$stage/Assets/StoreLogo.png"
Copy-Item "$tauri/icons/Square150x150Logo.png" "$stage/Assets/Square150x150Logo.png"
Copy-Item "$tauri/icons/Square44x44Logo.png" "$stage/Assets/Square44x44Logo.png"

$v4 = ($Version -split '-')[0] + ".0"
$manifest = Get-Content "packaging/msix/AppxManifest.xml" -Raw
$manifest = $manifest.Replace("{{VERSION_4}}", $v4).
  Replace("{{MSIX_IDENTITY_NAME}}", $env:MSIX_IDENTITY_NAME).
  Replace("{{MSIX_PUBLISHER}}", $env:MSIX_PUBLISHER).
  Replace("{{MSIX_PUBLISHER_DISPLAY_NAME}}", $env:MSIX_PUBLISHER_DISPLAY_NAME)
Set-Content -Path "$stage/AppxManifest.xml" -Value $manifest -Encoding utf8

$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
  Sort-Object FullName | Select-Object -Last 1
if (-not $makeappx) { throw "makeappx.exe not found: install the Windows 10/11 SDK" }

New-Item -ItemType Directory -Force $OutDir | Out-Null
$out = Join-Path $OutDir "Qassa_${Version}_x64.msix"
& $makeappx.FullName pack /o /d $stage /p $out
if ($LASTEXITCODE -ne 0) { throw "makeappx failed" }
Write-Host "Wrote $out (unsigned; upload it in Partner Center)"
