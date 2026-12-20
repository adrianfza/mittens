# Builds the release exe and the installer (target\installer\mittens-setup-<version>.exe).
#
# Needs Rust and Inno Setup 6.3 or newer (https://jrsoftware.org/isdl.php; or
# `winget install JRSoftware.InnoSetup`). Run from any folder:
#   powershell -ExecutionPolicy Bypass -File .\scripts\build-installer.ps1
#
# The version comes from Cargo.toml, so the installer and `mittens --version` agree.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'could not read the version from Cargo.toml' }

# Inno Setup installs per user or for all users; look in the usual places.
$iscc = Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $iscc) {
    $iscc = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw 'Inno Setup 6 (ISCC.exe) was not found. Install it first.' }

Write-Host "Building mittens $version ..."
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

Write-Host "Building the installer with $iscc ..."
& $iscc "installer\mittens.iss" "/DAppVersion=$version"
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }

Write-Host "Done: target\installer\mittens-setup-$version.exe"
