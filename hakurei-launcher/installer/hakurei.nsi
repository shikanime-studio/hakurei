; Windows installer of the launcher, for one person (#207 box 2).
;
; It installs to %LOCALAPPDATA%\Programs\hakurei and writes the Start menu entry
; and the uninstaller of the current user, so it needs no administrator. It
; holds the launcher only, which then downloads the game next to itself.
;
; Build: see README.md. Pass the launcher with -DLAUNCHER=<path to hakurei.exe>,
; and the version with -DVERSION=<version>.

Unicode true

!define NAME "Hakurei"
!define UNINSTALLER "hakurei-uninstall.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\hakurei"
!ifndef LAUNCHER
  !define LAUNCHER "hakurei.exe"
!endif
!ifndef VERSION
  !define VERSION "0"
!endif

Name "${NAME}"
OutFile "hakurei-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\hakurei"
; Install again where it is.
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "..\..\hakurei-app\assets\hakurei.ico"

Page Directory
Page InstFiles
UninstPage UninstConfirm
UninstPage InstFiles

Section "Install"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  ; A launcher that is open can't be written over, but it can be renamed.
  Delete "$INSTDIR\hakurei.old"
  Rename "$INSTDIR\hakurei.exe" "$INSTDIR\hakurei.old"
  File "/oname=hakurei.exe" "${LAUNCHER}"
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"

  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\hakurei.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Shikanime Studio"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\hakurei.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" \
    '"$INSTDIR\${UNINSTALLER}"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" \
    '"$INSTDIR\${UNINSTALLER}" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

; Go on to signing in and downloading, unless nobody is watching (/S).
Function .onInstSuccess
  IfSilent +2
    Exec '"$INSTDIR\hakurei.exe"'
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\${NAME}.lnk"
  ; Only what the installer and the launcher put there.
  Delete "$INSTDIR\hakurei.exe"
  Delete "$INSTDIR\hakurei.old"
  Delete "$INSTDIR\hakurei-game.exe"
  Delete "$INSTDIR\hakurei-game.old"
  Delete "$INSTDIR\launcher.json"
  Delete "$INSTDIR\*.part"
  Delete "$INSTDIR\${UNINSTALLER}"
  RMDir /r "$INSTDIR\content"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
