# Fetches the FFmpeg that Music Take-Out ships with, into ffmpeg\ at the top of
# the repository (not committed). The build of the window copies it next to
# the program, where Music Take-Out looks for it first.
#
#   .\scripts\fetch-ffmpeg.ps1
#
# The build is pinned: a month-end build of BtbN/FFmpeg-Builds, which keeps
# those for about two years, checked against its SHA-256. It is an LGPL build
# (no --enable-gpl, no --enable-nonfree); the script refuses any other.
param(
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

# To move to a newer FFmpeg, change these four lines together, then run
# scripts\ffmpeg-licenses.py for the licenses of the libraries inside it.
$tag = 'autobuild-2026-11-30-12-45'
$zip = 'ffmpeg-n9.1-7-gb19b76de55-win64-lgpl-9.1.zip'
$sha256 = 'b6542fbb6d391bab3c52f77210e2403b3804b90241c3099f8497d8f4ca772536'
$commit = 'b19b76de55'   # the FFmpeg source it was built from (release/9.1)

$url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/$tag/$zip"
$dest = Join-Path $root 'ffmpeg'
$exe = Join-Path $dest 'ffmpeg.exe'
$stamp = Join-Path $dest 'SOURCE.txt'

$licenses = Join-Path $root 'third_party\licenses'
$libraries = Join-Path $licenses 'ffmpeg-libraries.txt'
if ((Get-Content $libraries -TotalCount 5) -notcontains "Build: $zip") {
    throw "$libraries is not for ${zip}: run python -I scripts\ffmpeg-licenses.py"
}
function Copy-Licenses {
    Copy-Item (Join-Path $licenses 'GPL-3.0.txt') (Join-Path $dest 'GPL-3.0.txt') -Force
    Copy-Item $libraries (Join-Path $dest 'LIBRARIES.txt') -Force
}

if (-not $Force -and (Test-Path $exe) -and (Test-Path $stamp) -and
    ((Get-Content $stamp -Raw) -match [regex]::Escape($zip))) {
    Copy-Licenses
    Write-Host "FFmpeg is already there: $exe"
    exit 0
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("mto-ffmpeg-" + [guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
    $file = Join-Path $tmp $zip
    Write-Host "Downloading $url"
    $ProgressPreference = 'SilentlyContinue'   # much faster download
    Invoke-WebRequest $url -OutFile $file -UseBasicParsing

    $got = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($got -ne $sha256) {
        throw "SHA-256 does not match: expected $sha256, got $got"
    }

    Expand-Archive $file -DestinationPath $tmp
    $top = Join-Path $tmp ([IO.Path]::GetFileNameWithoutExtension($zip))

    $version = & (Join-Path $top 'bin\ffmpeg.exe') -hide_banner -version
    if ($LASTEXITCODE -ne 0) { throw 'ffmpeg.exe did not run' }
    if (($version -join "`n") -match '--enable-(gpl|nonfree)') {
        throw 'This FFmpeg is not an LGPL build'
    }

    New-Item -ItemType Directory -Force $dest | Out-Null
    Copy-Item (Join-Path $top 'bin\ffmpeg.exe') $exe -Force
    Copy-Item (Join-Path $top 'LICENSE.txt') (Join-Path $dest 'LICENSE.txt') -Force
    Copy-Licenses
    @"
FFmpeg (https://ffmpeg.org), shipped with Music Take-Out as a separate program.
It is licensed under the GNU Lesser General Public License 3.0 or later; see
LICENSE.txt, and GPL-3.0.txt for the GPL that it refers to. The licenses of the
libraries inside it are in LIBRARIES.txt. Music Take-Out does not link to it, and
you may replace ffmpeg.exe with your own build.

Build:  $zip
From:   https://github.com/BtbN/FFmpeg-Builds/releases/tag/$tag
Source: https://github.com/FFmpeg/FFmpeg/commit/$commit
        Build scripts: https://github.com/BtbN/FFmpeg-Builds
$($version[0])
"@ | Set-Content $stamp -Encoding utf8
    Write-Host "FFmpeg is ready: $exe"
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
