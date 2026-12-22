<#
.SYNOPSIS
    Builds the LAFLIX frontend and the release desktop binary (and optionally bundles).
.DESCRIPTION
    1. npm --prefix frontend run build          (frontend/dist)
    2. cargo build --release -p laflix-desktop  (binary: target\release\laflix.exe)
    3. With -Bundle: npx @tauri-apps/cli@2 build inside apps\desktop
       (installers: NSIS/MSI on Windows, .app/.dmg on macOS, .deb/.rpm/.AppImage on Linux).
    Compatible with Windows PowerShell 5.1 and PowerShell 7+.
#>
[CmdletBinding()]
param(
    [switch]$Bundle
)

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
# Fall back to the default rustup install location when cargo is not on PATH yet.
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path (Join-Path $cargoBin "cargo.exe")) -and -not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:Path = "$cargoBin;$env:Path"
}

function Fail([string]$Message) {
    Write-Host "ERROR: $Message" -ForegroundColor Red
    exit 1
}

Write-Host "Building LAFLIX frontend..." -ForegroundColor Cyan
& npm --prefix frontend run build
if ($LASTEXITCODE -ne 0) {
    Fail "Frontend build failed with exit code $LASTEXITCODE."
}

Write-Host ""
Write-Host "Building desktop binary (cargo build --release -p laflix-desktop)..." -ForegroundColor Cyan
& cargo build --release -p laflix-desktop
if ($LASTEXITCODE -ne 0) {
    Fail "Desktop build failed with exit code $LASTEXITCODE."
}
Write-Host "Desktop binary: target\release\laflix.exe"

if ($Bundle) {
    Write-Host ""
    Write-Host "Bundling installers (npx @tauri-apps/cli@2 build in apps\desktop)..." -ForegroundColor Cyan
    Push-Location (Join-Path $Root "apps\desktop")
    try {
        & npx "@tauri-apps/cli@2" build
        if ($LASTEXITCODE -ne 0) {
            Fail "Tauri bundle failed with exit code $LASTEXITCODE."
        }
    } finally {
        Pop-Location
    }
    Write-Host "Bundles are under target\release\bundle (workspace cargo target directory)."
} else {
    Write-Host ""
    Write-Host "Skipped installer bundling. Re-run with -Bundle to build installers."
}
