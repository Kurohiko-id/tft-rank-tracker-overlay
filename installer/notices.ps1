# Writes THIRD-PARTY-NOTICES.txt: every package compiled into the Windows build (from cargo tree,
# normal dependencies only), its licence text read from the package source, the three font licences
# and the Slint licence. Run again whenever Cargo.lock changes:
#   powershell -File installer\notices.ps1 [-Out <file>] [-Manifest <Cargo.toml>]
# The output is deterministic (sorted, LF, no dates): build.ps1 regenerates it on every build.
# Fails if the result holds a local path, or a package needs a licence text this script lacks.
param([string]$Out, [string]$Manifest)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Manifest) { $Manifest = Join-Path $root 'Cargo.toml' }
if (-not $Out) { $Out = Join-Path $root 'THIRD-PARTY-NOTICES.txt' }
$target = 'x86_64-pc-windows-msvc'

[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) # same bytes from cargo on every PC
# What is compiled: cargo tree for the target (cargo metadata's resolve mixes in other platforms).
$tree = cargo tree -e normal --target $target --prefix none --locked --manifest-path $Manifest
if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed' }
$json = cargo metadata --format-version 1 --filter-platform $target --locked --manifest-path $Manifest
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
Add-Type -AssemblyName System.Web.Extensions
$ser = New-Object System.Web.Script.Serialization.JavaScriptSerializer
$ser.MaxJsonLength = [int]::MaxValue
$meta = $ser.DeserializeObject(($json -join "`n"))

$byKey = @{}; foreach ($p in $meta['packages']) { $byKey["$($p['name']) $($p['version'])"] = $p }
$rootPkg = @($meta['packages'] | Where-Object { $_['id'] -eq $meta['resolve']['root'] })[0]
$rootKey = "$($rootPkg['name']) $($rootPkg['version'])"
$keys = @{}
foreach ($l in $tree) {
    if ($l -match '^(\S+) v(\S+)') {
        $k = "$($Matches[1]) $($Matches[2])"
        if ($k -ne $rootKey) { $keys[$k] = $true }
    }
}
# Ordinal sorts everywhere: the same Cargo.lock gives the same file on any PC.
$sorted = [string[]]@($keys.Keys)
[Array]::Sort($sorted, [StringComparer]::Ordinal)
$used = @($sorted | ForEach-Object {
        if (-not $byKey.ContainsKey($_)) { throw "not in cargo metadata: $_" }
        $byKey[$_]
    })

function Read-Text([string]$path) {
    ([IO.File]::ReadAllText($path)).Replace("`r`n", "`n").TrimEnd() + "`n"
}
# Same licence = same words, whatever the line wrapping. Apache-2.0 copies differ only in the
# optional appendix, so they are compared up to the end of the terms.
function Text-Key([string]$t) {
    $i = $t.IndexOf('END OF TERMS AND CONDITIONS')
    if ($t.Contains('Apache License') -and $i -ge 0) { $t = $t.Substring(0, $i) }
    ($t -replace '\s+', ' ').Trim()
}

# key -> @{ Text; Users }. Insertion order follows the sorted package list: deterministic.
$texts = [ordered]@{}
function Add-Text([string]$t, [string]$label) {
    $k = Text-Key $t
    if (-not $texts.Contains($k)) { $texts[$k] = @{ Text = $t; Users = New-Object System.Collections.ArrayList } }
    if (-not $texts[$k].Users.Contains($label)) { [void]$texts[$k].Users.Add($label) }
}

$nofile = @()
foreach ($p in $used) {
    $dir = Split-Path -Parent $p['manifest_path']
    $files = @(Get-ChildItem -LiteralPath $dir -File | Where-Object Name -match '^(LICEN[CS]E|COPYING|NOTICE)')
    $sub = Join-Path $dir 'LICENSES'
    if (Test-Path -LiteralPath $sub) { $files += @(Get-ChildItem -LiteralPath $sub -File) }
    if ($p['license_file']) {
        $lf = Join-Path $dir $p['license_file']
        if ((Test-Path -LiteralPath $lf) -and -not ($files.FullName -contains $lf)) { $files += Get-Item -LiteralPath $lf }
    }
    # Slint is used under its royalty-free licence: only that text, not the other choices.
    if ("$($p['license'])" -match 'LicenseRef-Slint-Royalty-free') {
        $files = @($files | Where-Object Name -like 'LicenseRef-Slint-Royalty-free*')
    }
    if ($files.Count -eq 0) { $nofile += $p; continue }
    $paths = [string[]]@($files | ForEach-Object FullName)
    [Array]::Sort($paths, [StringComparer]::Ordinal)
    foreach ($f in $paths) { Add-Text (Read-Text $f) "$($p['name']) $($p['version'])" }
}

# Packages that ship no licence file still get the text their licence asks for.
$mit = @'
Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
'@.Replace("`r`n", "`n")
# The Apache-2.0 text used by the most packages (first one on a tie).
$apache = $null
foreach ($k in $texts.Keys) {
    if ($k -match '^.{0,200}Apache License,? Version 2\.0' -and (-not $apache -or $texts[$k].Users.Count -gt $texts[$apache].Users.Count)) { $apache = $k }
}
$bare = @()
foreach ($p in $nofile) {
    $label = "$($p['name']) $($p['version'])"
    $lic = "$($p['license'])"
    if ($lic -match '\bApache-2\.0\b') {
        if (-not $apache) { throw "no Apache-2.0 text to attach $label to" }
        [void]$texts[$apache].Users.Add($label)
    } elseif ($lic -eq 'MIT') {
        $who = (@($p['authors']) | ForEach-Object { $_ -replace '\s*<[^>]*>', '' }) -join ', '
        if (-not $who) { $who = "the $($p['name']) authors" }
        Add-Text ("MIT License`n`nCopyright (c) $who`n`n" + $mit + "`n") $label
    } elseif ($lic -eq 'BSL-1.0') {
        $bare += $p
    } else {
        throw "no licence text for $label [$lic]: add a case to this script"
    }
}

$sb = New-Object System.Text.StringBuilder
function Line([string]$s = '') { [void]$sb.Append($s + "`n") }
function Rule([string]$title) { Line; Line ('=' * 78); Line $title; Line ('=' * 78); Line }

Line 'TFT Rank Tracker Overlay - third-party notices'
Line
Line 'TFT Rank Tracker Overlay is built with the open-source Rust packages listed below, the fonts'
Line 'Cinzel, Lusitana and Cabin, and Slint. Each is used under its own licence, reproduced in this file.'

Rule "Rust packages ($($used.Count))"
foreach ($p in $used) {
    $lic = if ($p['license']) { $p['license'] } else { 'see licence file' }
    $repo = if ($p['repository']) { "  $($p['repository'])" } else { '' }
    Line "$($p['name']) $($p['version'])  [$lic]$repo"
}

Rule 'Licence texts'
foreach ($k in $texts.Keys) {
    Line ('-' * 78)
    $users = [string[]]$texts[$k].Users
    [Array]::Sort($users, [StringComparer]::Ordinal)
    Line "Used by: $($users -join ', ')"
    Line ('-' * 78)
    Line
    [void]$sb.Append($texts[$k].Text)
    Line
}

if ($bare.Count -gt 0) {
    Rule 'Boost Software License 1.0 packages (no notice required in binary form)'
    foreach ($p in $bare) { Line "$($p['name']) $($p['version'])  [$($p['license'])]" }
}

Rule 'Fonts'
foreach ($f in @(@('Cinzel', 'OFL-cinzel.txt'), @('Lusitana', 'OFL-lusitana.txt'), @('Cabin', 'OFL-cabin.txt'))) {
    Line ('-' * 78)
    Line $f[0]
    Line ('-' * 78)
    Line
    [void]$sb.Append((Read-Text (Join-Path $root "fonts\$($f[1])")))
    Line
}

Rule 'Slint'
Line 'The window is made with Slint (https://slint.dev), used under the Slint'
Line 'Royalty-free Desktop, Mobile, and Web Applications License. Its text is above, with'
Line 'the Slint packages.'

$text = $sb.ToString()
# No local path may reach the file (it ships with the installer and the public source).
$bad = @($env:USERPROFILE, $env:CARGO_HOME, $env:RUSTUP_HOME, $root) | Where-Object { $_ }
foreach ($b in $bad) {
    if ($text.IndexOf($b, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "local path in notices: $b" }
}
if ($text -match '(?i)\b[a-z]:[\\/]') { throw "drive path in notices: $($Matches[0])" }
[IO.File]::WriteAllText($Out, $text, (New-Object System.Text.UTF8Encoding $false))
Write-Host "$($used.Count) packages, $($texts.Count) licence texts, $($nofile.Count) without a file: $Out"
