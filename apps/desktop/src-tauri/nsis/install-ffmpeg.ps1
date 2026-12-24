# Installs FFmpeg + FFprobe for the current user, used by LAFLIX's embedded
# in-window player for HLS, DASH, MKV/HEVC, torrent and local playback.
# Skips the download when FFmpeg is already available (PATH, common folders or
# LAFLIX's own folder). Installs to %LOCALAPPDATA%\LAFLIX\ffmpeg\bin.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$target = Join-Path $env:LOCALAPPDATA 'LAFLIX\ffmpeg\bin'
$ffmpeg = Join-Path $target 'ffmpeg.exe'
$ffprobe = Join-Path $target 'ffprobe.exe'

function Test-FfmpegPair([string]$dir) {
  if (-not $dir) { return $false }
  return (Test-Path (Join-Path $dir 'ffmpeg.exe')) -and (Test-Path (Join-Path $dir 'ffprobe.exe'))
}

if (Test-FfmpegPair $target) {
  Write-Output 'FFmpeg is already installed in the LAFLIX folder.'
  exit 0
}

$cmd = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
if ($cmd -and (Test-FfmpegPair (Split-Path $cmd.Source -Parent))) {
  Write-Output 'FFmpeg is already available on PATH.'
  exit 0
}

$knownDirs = @(
  (Join-Path $env:LOCALAPPDATA 'Programs\ffmpeg\bin'),
  'C:\ffmpeg\bin',
  $env:LAFLIX_FFMPEG_DIR
)
foreach ($dir in $knownDirs) {
  if ($dir -and (Test-FfmpegPair $dir)) {
    Write-Output "FFmpeg is already installed at $dir"
    exit 0
  }
}

$url = 'https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip'
$tmp = Join-Path $env:TEMP ('laflix-ffmpeg-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
$zip = Join-Path $tmp 'ffmpeg.zip'

try {
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  Write-Output 'Downloading FFmpeg essentials (about 120 MB)...'
  $downloaded = $false
  for ($attempt = 1; $attempt -le 2 -and -not $downloaded; $attempt++) {
    try {
      Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing -TimeoutSec 600
      $downloaded = $true
    } catch {
      if ($attempt -eq 2) { throw }
      Start-Sleep -Seconds 2
    }
  }

  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $archive = [IO.Compression.ZipFile]::OpenRead($zip)
  try {
    $found = @{}
    foreach ($entry in $archive.Entries) {
      if (($entry.Name -in @('ffmpeg.exe', 'ffprobe.exe')) -and ($entry.FullName -match '(?i)(^|/)bin/')) {
        if (-not $found.ContainsKey($entry.Name)) {
          New-Item -ItemType Directory -Force -Path $target | Out-Null
          [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $target $entry.Name), $true)
          $found[$entry.Name] = $true
        }
      }
    }
    if (-not ($found.ContainsKey('ffmpeg.exe') -and $found.ContainsKey('ffprobe.exe'))) {
      throw 'FFmpeg archive did not contain bin/ffmpeg.exe and bin/ffprobe.exe'
    }
  } finally {
    $archive.Dispose()
  }

  if (Test-FfmpegPair $target) {
    Write-Output "FFmpeg installed to $target"
    exit 0
  }
  throw 'FFmpeg files missing after extraction'
} catch {
  Write-Output ('FFmpeg install failed: ' + $_.Exception.Message)
  exit 1
} finally {
  Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
