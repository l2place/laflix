<#
.SYNOPSIS
    Checks LAFLIX prerequisites and installs frontend dependencies.
.DESCRIPTION
    Compatible with Windows PowerShell 5.1 and PowerShell 7+.
    Checks rustc, cargo, Node.js >= 20 and npm. Runs `npm --prefix frontend install`
    unless -SkipFrontend is passed. Does not install mpv (optional, needed only for playback).
#>
[CmdletBinding()]
param(
    [switch]$SkipFrontend
)

$ErrorActionPreference = 'Continue'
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

Write-Host "LAFLIX setup" -ForegroundColor Cyan
Write-Host "Repository: $Root"
Write-Host ""

# --- Rust -------------------------------------------------------------------
$rustc = Get-Command rustc -ErrorAction SilentlyContinue
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $rustc -or -not $cargo) {
    Fail "Rust (rustc/cargo) was not found on PATH. Install it from https://rustup.rs/ and reopen your terminal."
}
Write-Host ("rustc: " + (& rustc --version))
Write-Host ("cargo: " + (& cargo --version))

# --- Node / npm -------------------------------------------------------------
$node = Get-Command node -ErrorAction SilentlyContinue
if (-not $node) {
    Fail "Node.js was not found on PATH. Install Node.js 20 or newer from https://nodejs.org/."
}
$nodeVersion = (& node --version).Trim()
$nodeMajorRaw = (& node -p "process.versions.node.split('.')[0]")
$nodeMajor = 0
[void][int]::TryParse($nodeMajorRaw.Trim(), [ref]$nodeMajor)
if ($nodeMajor -lt 20) {
    Fail "Node.js 20 or newer is required (found $nodeVersion)."
}
Write-Host "node:  $nodeVersion"

$npm = Get-Command npm -ErrorAction SilentlyContinue
if (-not $npm) {
    Fail "npm was not found on PATH. It normally ships with Node.js."
}
Write-Host ("npm:   " + (& npm --version))

# --- mpv (optional) ---------------------------------------------------------
$mpvOverride = $env:LAFLIX_MPV_PATH
$mpv = $null
if ($mpvOverride -and (Test-Path -LiteralPath $mpvOverride -PathType Leaf)) {
    $mpv = $mpvOverride
} else {
    $mpvCmd = Get-Command mpv -ErrorAction SilentlyContinue
    if ($mpvCmd) { $mpv = $mpvCmd.Source }
}
if ($mpv) {
    Write-Host "mpv:   found ($mpv)"
} else {
    Write-Host "mpv:   NOT FOUND (optional for building/tests; required for playback)" -ForegroundColor Yellow
    Write-Host "       Install it with 'winget install mpv' or set LAFLIX_MPV_PATH."
}
Write-Host ""

# --- Frontend dependencies --------------------------------------------------
if ($SkipFrontend) {
    Write-Host "Skipping frontend dependency install (-SkipFrontend)."
} else {
    Write-Host "Installing frontend dependencies (npm --prefix frontend install)..."
    & npm --prefix frontend install
    if ($LASTEXITCODE -ne 0) {
        Fail "npm --prefix frontend install failed with exit code $LASTEXITCODE."
    }
    Write-Host "Frontend dependencies installed."
}

Write-Host ""
Write-Host "Next steps:" -ForegroundColor Cyan
Write-Host "  1. Install mpv 0.37+ if you have not (winget install mpv), or set LAFLIX_MPV_PATH."
Write-Host "  2. Run the dev stack:    .\scripts\dev.ps1"
Write-Host "     or manually:"
Write-Host "       Terminal 1: cargo run -p laflix-api --bin laflix-server"
Write-Host "       Terminal 2: npm --prefix frontend run dev"
Write-Host "     (set LAFLIX_DATA_DIR to the same folder for both when running manually;"
Write-Host "      scripts\dev.ps1 uses <repo>\.laflix-dev by default)"
Write-Host "  3. Open http://127.0.0.1:5173, then install Cinemeta under Add-ons -> Browse."
Write-Host "  4. Desktop shell: cd apps\desktop; npx @tauri-apps/cli@2 dev"
Write-Host "  5. Tests: .\scripts\test.ps1"
Write-Host ""
Write-Host "Setup checks complete."
