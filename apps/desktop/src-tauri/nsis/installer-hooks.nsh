; LAFLIX custom NSIS installer hooks.
;
; 1. POSTINSTALL: install the FFmpeg + FFprobe media engine (needed by the
;    embedded in-window player for HLS/DASH/MKV/torrent playback) for the
;    current user. The PowerShell script skips the download when FFmpeg is
;    already available. It installs to %LOCALAPPDATA%\LAFLIX\ffmpeg\bin.
; 2. PREFINISHPAGE: after installation, offer an optional checkbox to install
;    the Torrentio add-on automatically the first time LAFLIX starts. The
;    checkbox writes %APPDATA%\LAFLIX\install-torrentio.flag, which the Rust
;    backend consumes on startup.

!include "LogicLib.nsh"
!include "nsDialogs.nsh"

Var LaflixTorrentioCheckbox
Var LaflixTorrentioState

Function LaflixTorrentioPage
  ${If} ${Silent}
    Abort
  ${EndIf}
  ; Skip the page for passive installs (/P) too.
  ${GetParameters} $0
  ${GetOptions} $0 "/P" $1
  ${IfNot} ${Errors}
    Abort
  ${EndIf}

  !insertmacro MUI_HEADER_TEXT "Optional add-on" "Install Torrentio automatically"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 32u "LAFLIX uses the Torrentio add-on (https://torrentio.org) to find torrent streams.$\r$\nLAFLIX can install it automatically the first time it starts."
  Pop $0
  ${NSD_CreateCheckbox} 0 44u 100% 14u "Install Torrentio add-on automatically on first start"
  Pop $LaflixTorrentioCheckbox

  ; Default to checked on a fresh install; leave unchecked when existing
  ; LAFLIX data is found (upgrade) so a previously removed add-on is not
  ; silently reinstalled.
  ${IfNot} ${FileExists} "$APPDATA\LAFLIX\laflix.db"
    ${NSD_Check} $LaflixTorrentioCheckbox
  ${EndIf}

  nsDialogs::Show
FunctionEnd

Function LaflixTorrentioPageLeave
  ${NSD_GetState} $LaflixTorrentioCheckbox $LaflixTorrentioState
  ${If} $LaflixTorrentioState == ${BST_CHECKED}
    CreateDirectory "$APPDATA\LAFLIX"
    FileOpen $0 "$APPDATA\LAFLIX\install-torrentio.flag" w
    ${If} $0 != ""
      FileWrite $0 "https://torrentio.strem.fun/manifest.json$\r$\n"
      FileClose $0
    ${EndIf}
  ${Else}
    Delete "$APPDATA\LAFLIX\install-torrentio.flag"
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_POSTINSTALL
  ; Clear any stale request before the optional finish-screen page writes one.
  Delete "$APPDATA\LAFLIX\install-torrentio.flag"

  DetailPrint "Installing FFmpeg media engine (needed for in-app playback)..."
  InitPluginsDir
  File /oname=$PLUGINSDIR\laflix-install-ffmpeg.ps1 "${TAURIDIR}\nsis\install-ffmpeg.ps1"
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$PLUGINSDIR\laflix-install-ffmpeg.ps1"'
  Pop $0
  ${If} $0 == 0
    DetailPrint "FFmpeg media engine is ready."
  ${Else}
    DetailPrint "FFmpeg setup did not finish (exit $0). Install FFmpeg later and restart LAFLIX."
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  Page custom LaflixTorrentioPage LaflixTorrentioPageLeave
!macroend
