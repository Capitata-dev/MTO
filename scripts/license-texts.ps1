# Collects the license texts of the third-party software inside the programs that
# Music Take-Out ships, into one file that the installer puts next to them. MIT,
# BSD, ISC, OFL and similar licenses ask for their text to go with every copy.
#
#   .\scripts\license-texts.ps1 -Out target\setup\THIRD_PARTY_LICENSES.txt
#
# The texts come from the sources of the exact versions in the lock files, so the
# npm packages must be installed (npm ci in apps\mto-app\ui). A component without a
# text of its own is named in $noText below; a new one fails here until it is added.
param(
    [Parameter(Mandatory)][string]$Out
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$texts = Join-Path $root 'third_party\licenses'

# Packages published without a license file: the text to use instead. For a package
# under "MIT OR Apache-2.0" we take the Apache License 2.0.
$noText = @{
    'dasp_sample'             = 'Apache-2.0.txt'
    'lofty'                   = 'Apache-2.0.txt'
    'lofty_attr'              = 'Apache-2.0.txt'
    'ogg_pager'               = 'Apache-2.0.txt'
    'selectors'               = 'MPL-2.0.txt'
    'webview2-com'            = 'webview2-rs-MIT.txt'
    'webview2-com-macros'     = 'webview2-rs-MIT.txt'
    'webview2-com-sys'        = 'webview2-rs-MIT.txt'
    '@tauri-apps/plugin-dialog' = 'Apache-2.0.txt'
}
# Published without a file, but from the same repository as another crate that has one.
$sameAs = @{ 'alloc-stdlib' = 'alloc-no-stdlib' }

$items = [Collections.Generic.List[object]]::new()
function Add-Item($name, $version, $license, $source, $files) {
    $items.Add([pscustomobject]@{ Title = "$name $version".Trim(); License = $license; Source = $source; Files = @($files) })
}
function Find-Texts($dir) {
    Get-ChildItem $dir -File |
        Where-Object { $_.Name -match '^(licen[sc]e|copying|copyright|notice|unlicense)' -and $_.Extension -ne '.spdx' } |
        Sort-Object Name | ForEach-Object FullName
}
function Resolve-Texts($name, $dir) {
    $found = @(Find-Texts $dir)
    if (-not $found -and $noText[$name]) { $found = @(Join-Path $texts $noText[$name]) }
    if (-not $found) { throw "$name has no license text: add it to `$noText in scripts\license-texts.ps1" }
    $found
}

# The crates linked into the programs: normal dependencies on Windows, not build or test tools.
function Add-Crates($manifest, $programs) {
    $meta = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc --manifest-path $manifest 2>$null | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed for $manifest" }
    $pkgs = @{}; foreach ($p in $meta.packages) { $pkgs[$p.id] = $p }
    $nodes = @{}; foreach ($n in $meta.resolve.nodes) { $nodes[$n.id] = $n }
    $seen = [Collections.Generic.HashSet[string]]::new()
    $todo = [Collections.Generic.Stack[string]]::new()
    foreach ($p in $meta.packages) { if (-not $p.source -and $p.name -in $programs) { $todo.Push($p.id) } }
    if ($todo.Count -ne $programs.Count) { throw "$manifest does not have all of: $programs" }
    while ($todo.Count) {
        $id = $todo.Pop()
        if (-not $seen.Add($id)) { continue }
        foreach ($d in $nodes[$id].deps) {
            if ($d.dep_kinds | Where-Object { $null -eq $_.kind }) { $todo.Push($d.pkg) }
        }
    }
    $dirs = @{}; foreach ($p in $meta.packages) { $dirs[$p.name] = Split-Path $p.manifest_path }
    foreach ($id in $seen) {
        $p = $pkgs[$id]
        if (-not $p.source) { continue }   # our own
        $dir = Split-Path $p.manifest_path
        if ($sameAs[$p.name]) { $dir = $dirs[$sameAs[$p.name]] }
        $files = @(Resolve-Texts $p.name $dir)
        # libflac-sys builds the C libraries inside it; their own texts are in their folders.
        if ($p.name -eq 'libflac-sys') { $files += (Join-Path $dir 'flac\COPYING.Xiph'), (Join-Path $dir 'ogg\COPYING') }
        $src = if ($p.repository) { $p.repository } else { "https://crates.io/crates/$($p.name)" }
        Add-Item $p.name $p.version $p.license $src $files
    }
}
Add-Crates 'Cargo.toml' @('mto-app', 'mto-setup')
Add-Crates 'third_party\winusb-swap\Cargo.toml' @('winusb-swap')

# The npm packages bundled into the window (the same choice as third-party.ps1).
$ui = Join-Path $root 'apps\mto-app\ui'
$lock = Get-Content (Join-Path $ui 'package-lock.json') -Raw | ConvertFrom-Json -AsHashTable
foreach ($key in $lock['packages'].Keys) {
    $v = $lock['packages'][$key]
    if (-not $key.StartsWith('node_modules/') -or $v['dev'] -or $v['devOptional']) { continue }
    $name = $key.Substring($key.LastIndexOf('node_modules/') + 'node_modules/'.Length)
    Add-Item $name $v['version'] $v['license'] "https://www.npmjs.com/package/$name" (Resolve-Texts $name (Join-Path $ui $key))
}

$apache = Join-Path $texts 'Apache-2.0.txt'
Add-Item 'Material Symbols' '' 'Apache-2.0' 'https://fonts.google.com/icons' $apache
Add-Item 'The Rust standard library' '' 'MIT OR Apache-2.0' 'https://github.com/rust-lang/rust' $apache
Add-Item 'aoa-link and winusb-swap (by Capitata)' '' 'Apache-2.0' 'https://github.com/Capitata-dev' $apache

# Many components carry the very same text: print each text once, under everything it covers.
$groups = [ordered]@{}
foreach ($i in ($items | Sort-Object Title -Unique)) {
    foreach ($f in $i.Files) {
        $t = ([IO.File]::ReadAllText($f) -replace "`r`n?", "`n").Trim("`n", ' ', [char]0xFEFF)
        $k = $t -replace '\s+', ' '
        if (-not $groups.Contains($k)) { $groups[$k] = @{ Text = $t; For = [Collections.Generic.List[string]]::new() } }
        $line = "  $($i.Title) ($($i.License)) - $($i.Source)"
        if (-not $groups[$k].For.Contains($line)) { $groups[$k].For.Add($line) }
    }
}
$bar = '=' * 80
$o = [Text.StringBuilder]::new()
[void]$o.Append("Third-party licenses`n`nThe programs of Music Take-Out include the components below, each under its own`nlicense. THIRD_PARTY_NOTICES.md says what they are used for. FFmpeg is a separate`nprogram; its license is in the ffmpeg folder.`n")
foreach ($g in $groups.Values) {
    [void]$o.Append("`n$bar`n$($g.For -join "`n")`n$('-' * 80)`n`n$($g.Text)`n")
}
$path = [IO.Path]::GetFullPath($Out, $root)
New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
[IO.File]::WriteAllText($path, $o.ToString(), [Text.UTF8Encoding]::new($false))
Write-Host "wrote $Out ($(@($items | Sort-Object Title -Unique).Count) components, $($groups.Count) texts)"
