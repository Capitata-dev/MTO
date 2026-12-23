# Builds the Windows installer, target\setup\Music.Take-Out_<version>_x64-setup.exe.
# The release workflow (.github/workflows/release.yml) runs the same script.
#
#   .\scripts\build-setup.ps1          # as released (smallest; packing takes a few minutes)
#   .\scripts\build-setup.ps1 -Fast    # quicker to pack, larger, for trying it out
#
# Needs FFmpeg (scripts\fetch-ffmpeg.ps1) and winusb-swap
# (cargo build --release --bin winusb-swap in third_party\winusb-swap).
# The installer is apps\mto-setup with the app appended to it; see
# apps\mto-setup\src\payload.rs for the layout.
param(
    [switch]$Fast
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Run($name, [scriptblock]$body) {
    Write-Host "== $name" -ForegroundColor Cyan
    $global:LASTEXITCODE = 0
    & $body
    if ($LASTEXITCODE -ne 0) { throw "FAILED: $name" }
}

$version = (Get-Content apps\mto-app\tauri.conf.json -Raw | ConvertFrom-Json).version
$files = [ordered]@{
    'target\release\music-take-out.exe'                         = 'music-take-out.exe'
    'LICENSE.md'                                                = 'LICENSE.md'
    'NOTICE'                                                    = 'NOTICE'
    'THIRD_PARTY_NOTICES.md'                                    = 'THIRD_PARTY_NOTICES.md'
    'target\setup\THIRD_PARTY_LICENSES.txt'                     = 'THIRD_PARTY_LICENSES.txt'
    'ffmpeg\ffmpeg.exe'                                         = 'ffmpeg/ffmpeg.exe'
    'ffmpeg\LICENSE.txt'                                        = 'ffmpeg/LICENSE.txt'
    'ffmpeg\GPL-3.0.txt'                                        = 'ffmpeg/GPL-3.0.txt'
    'ffmpeg\LIBRARIES.txt'                                      = 'ffmpeg/LIBRARIES.txt'
    'ffmpeg\SOURCE.txt'                                         = 'ffmpeg/SOURCE.txt'
    'third_party\winusb-swap\target\release\winusb-swap.exe'    = 'winusb-swap/winusb-swap.exe'
    'third_party\licenses\Apache-2.0.txt'                       = 'winusb-swap/LICENSE.txt'
}
foreach ($f in $files.Keys) {
    if ($f -notlike 'target\*' -and -not (Test-Path $f)) { throw "$f is missing" }
}

Run 'Window pages' {
    Push-Location apps\mto-app\ui
    try {
        if ($env:CI -or -not (Test-Path node_modules)) { npm ci --no-audit --no-fund }
        if ($LASTEXITCODE -eq 0) { npm run build }
    } finally { Pop-Location }
}
Run 'License texts' { .\scripts\license-texts.ps1 -Out target\setup\THIRD_PARTY_LICENSES.txt }
# tauri build puts the window's page into the program (a plain cargo build would load it from the dev server).
Run 'App' {
    Push-Location apps\mto-app
    try { .\ui\node_modules\.bin\tauri.cmd build --no-bundle } finally { Pop-Location }
}
Run 'Setup program' {
    $env:MTO_SETUP_REQUIRE_UI = '1'
    try { cargo build --release -p mto-setup } finally { Remove-Item Env:MTO_SETUP_REQUIRE_UI }
}

New-Item -ItemType Directory -Force target\setup | Out-Null
$out = "target\setup\Music.Take-Out_${version}_x64-setup.exe"
$quality = if ($Fast) { 5 } else { 11 }
$pairs = $files.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }
Run 'Pack' { .\target\release\mto-setup-pack.exe --stub target\release\mto-setup.exe --out $out --version $version --quality $quality @pairs }
