param(
    [switch]$Quiet
)

$ErrorActionPreference = "Stop"

# Removes the current-user LAFLIX installation created by install-windows.ps1.
# User library data under %APPDATA%\LAFLIX is kept.

$installDir = Join-Path $env:LOCALAPPDATA "Programs\LAFLIX"
$startMenuPath = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\LAFLIX.lnk"
$desktopPath = Join-Path ([Environment]::GetFolderPath("Desktop")) "LAFLIX.lnk"
$appPathKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\laflix.exe"
$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\LAFLIX"

Get-Process -Name "laflix" -ErrorAction SilentlyContinue | ForEach-Object {
    $path = $null
    try { $path = $_.Path } catch { }
    if (-not $path -or $path.StartsWith($installDir, [System.StringComparison]::OrdinalIgnoreCase)) {
        Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
    }
}

foreach ($link in @($startMenuPath, $desktopPath)) {
    if (Test-Path -LiteralPath $link) { Remove-Item -LiteralPath $link -Force }
}
foreach ($key in @($appPathKey, $uninstallKey)) {
    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Recurse -Force }
}
if (Test-Path -LiteralPath $installDir) {
    Remove-Item -LiteralPath $installDir -Recurse -Force
}

$shellCode = @'
using System;
using System.Runtime.InteropServices;
public static class LaflixShellNotify {
    [DllImport("shell32.dll")]
    static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
    public static void Notify() { SHChangeNotify(0x08000000, 0, IntPtr.Zero, IntPtr.Zero); }
}
'@
try {
    Add-Type -TypeDefinition $shellCode
    [LaflixShellNotify]::Notify()
} catch { }

if (-not $Quiet) {
    Write-Host "LAFLIX uninstalled."
    $dataDir = Join-Path $env:APPDATA "LAFLIX"
    if (Test-Path -LiteralPath $dataDir) {
        Write-Host "Your library data was kept at: $dataDir"
        Write-Host "Delete that folder if you also want to remove the local database."
    }
}
