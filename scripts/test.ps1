<#
.SYNOPSIS
    Runs the LAFLIX test suite: Rust workspace tests, frontend typecheck and Vitest.
.DESCRIPTION
    Runs, in order:
      1. cargo test --workspace --exclude laflix-desktop
      2. npm --prefix frontend run typecheck
      3. npm --prefix frontend test
    Stops at the first failing step and exits with its code.
    Compatible with Windows PowerShell 5.1 and PowerShell 7+.
#>
[CmdletBinding()]
param()

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
# Fall back to the default rustup install location when cargo is not on PATH yet.
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path (Join-Path $cargoBin "cargo.exe")) -and -not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:Path = "$cargoBin;$env:Path"
}

Write-Host "== Rust tests ==" -ForegroundColor Cyan
Write-Host "cargo test --workspace --exclude laflix-desktop"
& cargo test --workspace --exclude laflix-desktop
if ($LASTEXITCODE -ne 0) {
    Write-Host "Rust tests failed (exit code $LASTEXITCODE)." -ForegroundColor Red
    exit $LASTEXITCODE
}

Write-Host ""
Write-Host "== Frontend typecheck ==" -ForegroundColor Cyan
Write-Host "npm --prefix frontend run typecheck"
& npm --prefix frontend run typecheck
if ($LASTEXITCODE -ne 0) {
    Write-Host "Frontend typecheck failed (exit code $LASTEXITCODE)." -ForegroundColor Red
    exit $LASTEXITCODE
}

Write-Host ""
Write-Host "== Frontend tests ==" -ForegroundColor Cyan
Write-Host "npm --prefix frontend test"
& npm --prefix frontend test
if ($LASTEXITCODE -ne 0) {
    Write-Host "Frontend tests failed (exit code $LASTEXITCODE)." -ForegroundColor Red
    exit $LASTEXITCODE
}

Write-Host ""
Write-Host "All test suites passed." -ForegroundColor Green
