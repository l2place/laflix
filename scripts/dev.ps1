<#
.SYNOPSIS
    Starts the LAFLIX standalone API and the Vite dev server together.
.DESCRIPTION
    - Uses LAFLIX_DATA_DIR if already set, otherwise <repo>\.laflix-dev.
    - Starts `cargo run -p laflix-api --bin laflix-server`, waits until the API
      has written dev-port / dev-token (up to 120 seconds), then starts
      `npm --prefix frontend run dev`.
    - Stops both process trees when the script exits (Ctrl+C or Vite exiting).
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

function Stop-Tree([int]$ProcessId) {
    if ($ProcessId -le 0) { return }
    try {
        & taskkill.exe /PID $ProcessId /T /F 2>$null | Out-Null
    } catch {
        # process already gone
    }
    try {
        $p = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
        if ($p) { Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue }
    } catch {
        # process already gone
    }
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "ERROR: cargo was not found on PATH. Install Rust from https://rustup.rs/ first." -ForegroundColor Red
    exit 1
}
if (-not (Get-Command npm -ErrorAction SilentlyContinue)) {
    Write-Host "ERROR: npm was not found on PATH. Install Node.js 20+ first." -ForegroundColor Red
    exit 1
}

if ([string]::IsNullOrWhiteSpace($env:LAFLIX_DATA_DIR)) {
    $env:LAFLIX_DATA_DIR = Join-Path $Root ".laflix-dev"
}
$dataDir = $env:LAFLIX_DATA_DIR
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null

$portFile = Join-Path $dataDir "dev-port"
$tokenFile = Join-Path $dataDir "dev-token"
# Remove stale discovery files so we never pick up a previous run's port.
Remove-Item -Force -ErrorAction SilentlyContinue $portFile
Remove-Item -Force -ErrorAction SilentlyContinue $tokenFile

$apiPid = 0
$webPid = 0

try {
    Write-Host "Starting LAFLIX API (cargo run -p laflix-api --bin laflix-server)..." -ForegroundColor Cyan
    Write-Host "  LAFLIX_DATA_DIR = $dataDir"
    $apiProc = Start-Process -FilePath "cargo" -ArgumentList @("run", "-p", "laflix-api", "--bin", "laflix-server") -WorkingDirectory $Root -PassThru -NoNewWindow
    $apiPid = $apiProc.Id

    $ready = $false
    $deadline = (Get-Date).AddSeconds(120)
    while ((Get-Date) -lt $deadline) {
        if ($apiProc.HasExited) {
            throw "The API process exited before becoming ready (exit code $($apiProc.ExitCode))."
        }
        if ((Test-Path -LiteralPath $portFile) -and (Test-Path -LiteralPath $tokenFile)) {
            $portText = ""
            try { $portText = (Get-Content -Raw -LiteralPath $portFile).Trim() } catch { $portText = "" }
            if ($portText -match '^\d+$') {
                $ready = $true
                break
            }
        }
        Start-Sleep -Milliseconds 500
    }
    if (-not $ready) {
        throw "Timed out after 120 seconds waiting for the API to write $portFile and $tokenFile."
    }

    $apiPort = (Get-Content -Raw -LiteralPath $portFile).Trim()
    Write-Host ""
    Write-Host "  Frontend:  http://127.0.0.1:5173"
    Write-Host "  API:       http://127.0.0.1:$apiPort (token in $tokenFile)"
    Write-Host "  Press Ctrl+C to stop both processes."
    Write-Host ""

    Write-Host "Starting Vite dev server (npm --prefix frontend run dev)..." -ForegroundColor Cyan
    $nodeCmd = Get-Command node -ErrorAction SilentlyContinue
    if (-not $nodeCmd) {
        throw "node was not found on PATH."
    }
    $nodeExe = $nodeCmd.Source
    $npmCli = Join-Path (Split-Path -Parent $nodeExe) "node_modules\npm\bin\npm-cli.js"
    if (Test-Path -LiteralPath $npmCli) {
        $webProc = Start-Process -FilePath $nodeExe -ArgumentList @($npmCli, "--prefix", "frontend", "run", "dev") -WorkingDirectory $Root -PassThru -NoNewWindow
    } else {
        $npmCmd = Get-Command npm.cmd -ErrorAction SilentlyContinue
        if (-not $npmCmd) {
            throw "npm.cmd was not found on PATH."
        }
        $webProc = Start-Process -FilePath $npmCmd.Source -ArgumentList @("--prefix", "frontend", "run", "dev") -WorkingDirectory $Root -PassThru -NoNewWindow
    }
    $webPid = $webProc.Id

    # Block until Vite exits (or Ctrl+C stops the script).
    $webProc.WaitForExit()
    if ($webProc.ExitCode -ne 0) {
        Write-Host "Vite exited with code $($webProc.ExitCode)." -ForegroundColor Yellow
    }
} catch {
    Write-Host "ERROR: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
} finally {
    Write-Host ""
    Write-Host "Stopping LAFLIX dev processes..." -ForegroundColor Cyan
    if ($webPid -gt 0) { Stop-Tree $webPid }
    if ($apiPid -gt 0) { Stop-Tree $apiPid }
    Write-Host "Stopped."
}
