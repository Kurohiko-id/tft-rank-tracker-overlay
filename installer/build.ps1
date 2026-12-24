# Release build + TFT Rank Tracker Overlay installer. Run from anywhere: powershell -File installer\build.ps1
# Output: installer\Output\TFTRankTrackerOverlay-Setup-<version>.exe
#
# Panic messages and generated (Slint) code carry paths from the build PC. They are mapped to neutral names with
# --remap-path-prefix (computed at run time), then the exe is checked: no user, repo or toolchain folder may be left.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$version = (Select-String -Path 'Cargo.toml' -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "version must be X.Y.Z: $version" }

& (Join-Path $PSScriptRoot 'notices.ps1')

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$env:CARGO_TARGET_DIR = $target
# crt-static: the exe must start on a PC without the Visual C++ runtime. rustc uses the last matching prefix.
$flags = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=user", "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustupHome=rustup", "--remap-path-prefix=$target=target", "--remap-path-prefix=$root=app")
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1F
cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
$exe = Join-Path $target 'release\tft-rank-tracker.exe'

$latin = [Text.Encoding]::GetEncoding(28591)
$text = $latin.GetString([IO.File]::ReadAllBytes($exe))
$words = @('C:\Users\', 'C:/Users/', '\AppData\', "\$env:USERNAME\")
foreach ($dir in @($root, $cargoHome, $rustupHome, $target)) { $words += $dir, $dir.Replace('\', '/') }
foreach ($word in $words) {
    foreach ($enc in @([Text.Encoding]::ASCII, [Text.Encoding]::Unicode)) {
        if ($text.IndexOf($latin.GetString($enc.GetBytes($word)), [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "exe still contains '$word'" }
    }
}
Write-Host 'binary check: no build path left'

$iscc = @("$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles) | ForEach-Object { Join-Path $_ 'Inno Setup 6\ISCC.exe' } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'ISCC.exe (Inno Setup 6) not found' }
# An antivirus can hold the half-written setup for a moment: try again before giving up.
foreach ($try in 1..3) {
    & $iscc /Q "/DMyAppVersion=$version" "/DExePath=$exe" (Join-Path $PSScriptRoot 'tft-rank-tracker.iss')
    if ($LASTEXITCODE -eq 0) { break }
    Start-Sleep 3
}
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
Write-Host "done: installer\Output\TFTRankTrackerOverlay-Setup-$version.exe"
