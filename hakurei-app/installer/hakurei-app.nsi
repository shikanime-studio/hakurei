; hakurei-app per-user Windows installer (#207 box 2).
;
; Per-user scope: installs to %LOCALAPPDATA%\Programs\hakurei, writes the
; Start-menu entry under the current user's Start Menu, and never elevates
; (RequestExecutionLevel user). No admin rights, no HKLM writes.
;
; The installer ships exactly one file: hakurei-app.exe. Everything the
; installed layout needs is already embedded or persisted elsewhere:
;   - sprites are embedded in the binary (#207 box 4, PR #386)
;   - the server address persists to <app-data>\hakurei\config.json (#207 box 5, PR #385)
;   - icon + version metadata are embedded via windres (#207 box 3, PR #393),
;     so the Start-menu shortcut can take its icon straight from the exe.
;
; Build (see README.md):
;   makensis hakurei-app/installer/hakurei-app.nsi
; Output: hakurei-app/installer/hakurei-app-setup.exe
;
; CI note: producing this on CI needs a windows runner, tracked in #209.
; The script is runner-agnostic (pure NSIS, no local tool assumptions).

Unicode true

!define APP_NAME "hakurei"
!define APP_EXE "hakurei-app.exe"
!define APP_DIR "$LOCALAPPDATA\Programs\hakurei"
!define APP_UNINSTALL "hakurei-uninstall.exe"

Name "${APP_NAME}"
OutFile "hakurei-app-setup.exe"
InstallDir "${APP_DIR}"
RequestExecutionLevel user
SetCompressor /SOLID lzma

Page Directory
Page InstFiles
UninstPage InstFiles

Section "Install"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${APP_EXE}"
  WriteUninstaller "$INSTDIR\${APP_UNINSTALL}"

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" \
    "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0

  ; Per-user registry entries: Add/Remove Programs + quiet uninstall.
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}" \
    "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}" \
    "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}" \
    "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}" \
    "UninstallString" "$INSTDIR\${APP_UNINSTALL}"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}" \
    "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}" \
    "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${APP_UNINSTALL}"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}"
SectionEnd
