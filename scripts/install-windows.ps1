param(
    [string]$Binary = "",
    [switch]$DesktopShortcut,
    [switch]$Launch
)

$ErrorActionPreference = "Stop"

# Installs LAFLIX for the current user as a normal Windows desktop app:
# - copies the release binary to %LOCALAPPDATA%\Programs\LAFLIX
# - creates a Start Menu shortcut (indexed by Windows Search / Start)
# - tags the shortcut and process with one AppUserModelID
# - registers App Paths (Win+R "laflix") and an Apps & features uninstall entry

$repoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($Binary)) {
    $Binary = Join-Path $repoRoot "target\release\laflix.exe"
}
if (-not (Test-Path -LiteralPath $Binary)) {
    Write-Host "Release binary not found; building laflix-app..."
    Push-Location $repoRoot
    try {
        & cargo build --release -p laflix-app
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p laflix-app failed" }
    }
    finally {
        Pop-Location
    }
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$iconSource = Join-Path $repoRoot "crates\laflix-app\assets\icon.ico"
$uninstallSource = Join-Path $PSScriptRoot "uninstall-windows.ps1"

$installDir = Join-Path $env:LOCALAPPDATA "Programs\LAFLIX"
$exePath = Join-Path $installDir "laflix.exe"
$iconPath = Join-Path $installDir "icon.ico"
$uninstallPath = Join-Path $installDir "uninstall.ps1"
New-Item -ItemType Directory -Path $installDir -Force | Out-Null

Get-Process -Name "laflix" -ErrorAction SilentlyContinue | ForEach-Object {
    $path = $null
    try { $path = $_.Path } catch { }
    if ($path -and ($path.StartsWith($installDir, [System.StringComparison]::OrdinalIgnoreCase))) {
        Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
    }
}

if ($Binary -ne $exePath) {
    Copy-Item -LiteralPath $Binary -Destination $exePath -Force
}
if (Test-Path -LiteralPath $iconSource) {
    Copy-Item -LiteralPath $iconSource -Destination $iconPath -Force
}
if (Test-Path -LiteralPath $uninstallSource) {
    Copy-Item -LiteralPath $uninstallSource -Destination $uninstallPath -Force
}

$version = (Get-Item -LiteralPath $exePath).VersionInfo.ProductVersion
if ([string]::IsNullOrWhiteSpace($version)) { $version = "0.7.0" }
$version = ($version -split "\+")[0].Trim()

$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
New-Item -ItemType Directory -Path $startMenu -Force | Out-Null
$shortcutPath = Join-Path $startMenu "LAFLIX.lnk"

$wsh = New-Object -ComObject WScript.Shell
$shortcut = $wsh.CreateShortcut($shortcutPath)
$shortcut.TargetPath = $exePath
$shortcut.WorkingDirectory = $installDir
$shortcut.Description = "LAFLIX - local-first cinematic streaming shell"
$shortcut.IconLocation = "$iconPath,0"
$shortcut.WindowStyle = 1
$shortcut.Save()

$shellCode = @'
using System;
using System.Runtime.InteropServices;

public static class LaflixShell {
    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    public struct PROPERTYKEY { public Guid fmtid; public uint pid; }

    [StructLayout(LayoutKind.Sequential)]
    public struct PROPVARIANT {
        public ushort vt;
        public ushort r1;
        public ushort r2;
        public ushort r3;
        public IntPtr p;
        public IntPtr p2;
    }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore {
        [PreserveSig] int GetCount(out uint cProps);
        [PreserveSig] int GetAt(uint iProp, out PROPERTYKEY pkey);
        [PreserveSig] int GetValue(ref PROPERTYKEY key, out PROPVARIANT pv);
        [PreserveSig] int SetValue(ref PROPERTYKEY key, ref PROPVARIANT pv);
        [PreserveSig] int Commit();
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHGetPropertyStoreFromParsingName(string pszPath, IntPtr pbc, int flags, ref Guid riid, out IPropertyStore ppv);

    [DllImport("shell32.dll")]
    static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    static extern void SHChangeNotify(int wEventId, uint uFlags, string dwItem1, IntPtr dwItem2);

    public static void SetAppUserModelId(string path, string appId) {
        Guid iid = new Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99");
        IPropertyStore store;
        SHGetPropertyStoreFromParsingName(path, IntPtr.Zero, 2, ref iid, out store);
        PROPERTYKEY key = new PROPERTYKEY();
        key.fmtid = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3");
        key.pid = 5;
        PROPVARIANT pv = new PROPVARIANT();
        pv.vt = 31;
        pv.p = Marshal.StringToCoTaskMemUni(appId);
        int hr = store.SetValue(ref key, ref pv);
        Marshal.FreeCoTaskMem(pv.p);
        if (hr != 0) Marshal.ThrowExceptionForHR(hr);
        hr = store.Commit();
        if (hr != 0) Marshal.ThrowExceptionForHR(hr);
    }

    public static void NotifyShortcut(string path) {
        // Per-item update plus global association refresh so Explorer picks up the new app entry.
        SHChangeNotify(0x2000, 0x0005, path, IntPtr.Zero);
        SHChangeNotify(0x08000000, 0, IntPtr.Zero, IntPtr.Zero);
    }
}
'@
Add-Type -TypeDefinition $shellCode
[LaflixShell]::SetAppUserModelId($shortcutPath, "LAFLIX.Desktop")
[LaflixShell]::NotifyShortcut($shortcutPath)

if ($DesktopShortcut) {
    $desktop = [Environment]::GetFolderPath("Desktop")
    $desktopLink = Join-Path $desktop "LAFLIX.lnk"
    $desktopShortcut = $wsh.CreateShortcut($desktopLink)
    $desktopShortcut.TargetPath = $exePath
    $desktopShortcut.WorkingDirectory = $installDir
    $desktopShortcut.Description = "LAFLIX - local-first cinematic streaming shell"
    $desktopShortcut.IconLocation = "$iconPath,0"
    $desktopShortcut.Save()
    [LaflixShell]::SetAppUserModelId($desktopLink, "LAFLIX.Desktop")
    [LaflixShell]::NotifyShortcut($desktopLink)
}

$appPathKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\laflix.exe"
New-Item -Path $appPathKey -Force | Out-Null
Set-Item -Path $appPathKey -Value $exePath
New-ItemProperty -Path $appPathKey -Name "Path" -Value $installDir -PropertyType String -Force | Out-Null

$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\LAFLIX"
New-Item -Path $uninstallKey -Force | Out-Null
$bytes = (Get-ChildItem -LiteralPath $installDir -File | Measure-Object -Property Length -Sum).Sum
Set-ItemProperty -Path $uninstallKey -Name "DisplayName" -Value "LAFLIX"
Set-ItemProperty -Path $uninstallKey -Name "DisplayVersion" -Value $version
Set-ItemProperty -Path $uninstallKey -Name "Publisher" -Value "LAFLIX"
Set-ItemProperty -Path $uninstallKey -Name "DisplayIcon" -Value "$iconPath,0"
Set-ItemProperty -Path $uninstallKey -Name "InstallLocation" -Value $installDir
Set-ItemProperty -Path $uninstallKey -Name "InstallSource" -Value $repoRoot
Set-ItemProperty -Path $uninstallKey -Name "UninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallPath`""
Set-ItemProperty -Path $uninstallKey -Name "QuietUninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallPath`" -Quiet"
New-ItemProperty -Path $uninstallKey -Name "NoModify" -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name "NoRepair" -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name "EstimatedSize" -Value ([int]($bytes / 1024)) -PropertyType DWord -Force | Out-Null

# Settings > Privacy & security > Recommendations & offers > "Improve Start and search results".
# When this value is 0, Windows stops updating its Start/Search app index (AppsIndex.db),
# so newly installed apps never appear in Start search.
$trackingFixed = $false
$advKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"
$track = (Get-ItemProperty -Path $advKey -Name "Start_TrackProgs" -ErrorAction SilentlyContinue).Start_TrackProgs
if ($null -ne $track -and [int]$track -eq 0) {
    New-ItemProperty -Path $advKey -Name "Start_TrackProgs" -Value 1 -PropertyType DWord -Force | Out-Null
    $trackingFixed = $true
}

Write-Host ""
Write-Host "LAFLIX installed"
Write-Host "  Executable : $exePath"
Write-Host "  Start Menu : $shortcutPath"
Write-Host "  Version    : $version"
Write-Host "  App Paths  : HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\laflix.exe"
Write-Host "  Uninstall  : Settings > Apps > Installed apps > LAFLIX"
if ($trackingFixed) {
    Write-Host "  Start indexing: enabled (Start_TrackProgs was 0, which freezes the Start/Search app index)"
}
Write-Host ""
Write-Host "Search 'LAFLIX' in Start or Windows Search to launch it like any other app."
Write-Host "If Start does not list it yet, sign out and back in once - Windows rebuilds its app index at sign-in."

if ($Launch) {
    Start-Process -FilePath $exePath -WorkingDirectory $installDir
}
