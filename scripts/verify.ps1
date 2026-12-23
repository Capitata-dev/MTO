# Checks everything before a commit: formatting, lints, the build, the tests,
# the window's page and the rules in CONTRIBUTING.md. The same script runs in
# CI (.github/workflows/checks.yml).
#
#   .\scripts\verify.ps1             # Debug
#   .\scripts\verify.ps1 -Release    # Release as well
param(
    [switch]$Release
)

$ErrorActionPreference = 'Stop'
# cargo writes UTF-8; read it as such whatever the console's code page is.
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# libFLAC (C) is built with CMake. When it is not on PATH, use the one that
# comes with Visual Studio (or its Build Tools), found with vswhere.
if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $vs = & $vswhere -latest -products * -property installationPath
        $cmakeBin = if ($vs) { Join-Path $vs 'Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin' }
        if ($cmakeBin -and (Test-Path (Join-Path $cmakeBin 'cmake.exe'))) {
            $env:PATH = "$env:PATH;$cmakeBin"
        }
    }
    if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) {
        Write-Host 'CMake was not found. Install CMake, or the "C++ CMake tools" of Visual Studio.' -ForegroundColor Red
        exit 1
    }
}

function Step($name, [scriptblock]$body) {
    Write-Host "== $name" -ForegroundColor Cyan
    & $body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAILED: $name" -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

# The window's page: the Rust build embeds ui/dist, so build it first.
# A clean install (npm ci) on CI or when node_modules is missing; locally it is
# skipped, because it deletes node_modules and fails while the dev app is open.
Step 'Window page (type check, build)' {
    Push-Location apps\mto-app\ui
    try {
        $global:LASTEXITCODE = 0
        if ($env:CI -or -not (Test-Path node_modules)) { npm ci --no-audit --no-fund }
        if ($LASTEXITCODE -eq 0) { npm run build }
    } finally { Pop-Location }
}
Step 'Format (cargo fmt --check)' { cargo fmt --all -- --check }
Step 'Lints (cargo clippy)' { cargo clippy --workspace --all-targets -- -D warnings }
Step 'Build' { cargo build --workspace --all-targets }
Step 'Tests' { cargo test --workspace }
if ($Release) {
    Step 'Build (Release)' { cargo build --workspace --release }
    Step 'Tests (Release)' { cargo test --workspace --release }
}

# Rules (CONTRIBUTING.md#rules).
Write-Host '== Rules' -ForegroundColor Cyan
$failed = $false

# No GPL code: every component offers at least one license that is not GPL / AGPL / LGPL.
function Test-License($what, $name, $lic) {
    $choices = "$lic" -split '\s+OR\s+|/' | ForEach-Object { $_.Trim('() ') }
    $ok = $choices | Where-Object { $_ -and $_ -notmatch '^(A?GPL|LGPL)' }
    if (-not $lic -or -not $ok) {
        Write-Host "  $what $name`: license '$lic' is not allowed" -ForegroundColor Red
        return $false
    }
    return $true
}
$meta = cargo metadata --format-version 1 --locked 2>$null | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { Write-Host 'cargo metadata failed' -ForegroundColor Red; exit 1 }
foreach ($p in $meta.packages | Where-Object { $_.source }) {
    if (-not (Test-License 'crate' "$($p.name) $($p.version)" $p.license)) { $failed = $true }
}
$lock = Get-Content apps\mto-app\ui\package-lock.json -Raw | ConvertFrom-Json -AsHashTable
foreach ($key in $lock['packages'].Keys) {
    $v = $lock['packages'][$key]
    if (-not $key.StartsWith('node_modules/') -or $v['dev'] -or $v['devOptional']) { continue }
    if (-not (Test-License 'npm package' "$key $($v['version'])" $v['license'])) { $failed = $true }
}

# The inventory in third_party/ matches the lock files.
& (Join-Path $PSScriptRoot 'third-party.ps1') -Check
if ($LASTEXITCODE -ne 0) { $failed = $true }

# Every component in the programs we ship has a license text to go with it.
try { & (Join-Path $PSScriptRoot 'license-texts.ps1') -Out 'target\THIRD_PARTY_LICENSES.txt' }
catch { Write-Host "  $_" -ForegroundColor Red; $failed = $true }

if ($failed) { Write-Host 'FAILED: Rules' -ForegroundColor Red; exit 1 }
Write-Host 'All checks passed.' -ForegroundColor Green
