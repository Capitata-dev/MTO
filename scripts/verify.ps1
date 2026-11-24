# Checks everything before a commit: formatting, lints, the build, the tests
# and the rules in CONTRIBUTING.md. The same script runs in CI (.github/workflows/checks.yml).
#
#   .\scripts\verify.ps1             # Debug
#   .\scripts\verify.ps1 -Release    # Release as well
param(
    [switch]$Release
)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

function Step($name, [scriptblock]$body) {
    Write-Host "== $name" -ForegroundColor Cyan
    & $body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAILED: $name" -ForegroundColor Red
        exit $LASTEXITCODE
    }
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

# No GPL code: only dependencies whose license allows it (see THIRD_PARTY_NOTICES.md).
$meta = cargo metadata --format-version 1 --locked 2>$null | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { Write-Host 'cargo metadata failed' -ForegroundColor Red; exit 1 }
foreach ($p in $meta.packages) {
    if ($p.source -eq $null) { continue }  # our own crates
    $lic = "$($p.license)"
    # A dependency is fine when at least one choice it offers is not GPL / AGPL.
    $choices = $lic -split '\s+OR\s+|/' | ForEach-Object { $_.Trim('() ') }
    $ok = $choices | Where-Object { $_ -and $_ -notmatch '^(A?GPL|LGPL)' }
    if (-not $lic -or -not $ok) {
        Write-Host "  dependency $($p.name) $($p.version): license '$lic' is not allowed" -ForegroundColor Red
        $failed = $true
    }
}

# Every dependency is listed in THIRD_PARTY_NOTICES.md.
$notices = Get-Content THIRD_PARTY_NOTICES.md -Raw
foreach ($p in $meta.packages) {
    if ($p.source -eq $null) { continue }
    if ($notices -notmatch "\b$([regex]::Escape($p.name))\b") {
        Write-Host "  dependency $($p.name) is missing from THIRD_PARTY_NOTICES.md" -ForegroundColor Red
        $failed = $true
    }
}

if ($failed) { Write-Host 'FAILED: Rules' -ForegroundColor Red; exit 1 }
Write-Host 'All checks passed.' -ForegroundColor Green
