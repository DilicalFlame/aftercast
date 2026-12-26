; What the installer does beside Tauri's own steps (docs/updates.md).

!define AC_DIR "${__FILEDIR__}"
!include "${AC_DIR}\installer.look.nsh"

; Windows lets a running program be renamed but not replaced. One that is still in use, by a
; stream or by an assistant that keeps `aftercast mcp` open, goes on with the old file.
!macro AC_ASIDE name
  Delete "$INSTDIR\${name}.*.old"
  ${If} ${FileExists} "$INSTDIR\${name}.exe"
    System::Call "kernel32::GetTickCount()i .r0"
    Rename "$INSTDIR\${name}.exe" "$INSTDIR\${name}.$0.old"
  ${EndIf}
!macroend

; So `aftercast` works in every terminal opened after this.
!macro AC_PATH what
  InitPluginsDir
  File "/oname=$PLUGINSDIR\path.ps1" "${AC_DIR}\path.ps1"
  nsExec::Exec 'powershell -NoProfile -ExecutionPolicy Bypass -File "$PLUGINSDIR\path.ps1" ${what} "$INSTDIR"'
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=3000
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro AC_TUI_KNOW ; no window, no page: not known yet
  !insertmacro AC_ASIDE aftercast
  !insertmacro AC_ASIDE aftercast-tui
!macroend

!macro NSIS_HOOK_POSTINSTALL
  SetAutoClose true ; on to the last page
  ${If} $AcTui = 1
    File "/oname=$INSTDIR\aftercast-tui.exe" "${AC_DIR}\..\..\target\ship\aftercast-tui.exe"
  ${EndIf}
  WriteRegStr HKCU "${AC_KEY}" "TerminalApp" $AcTui
  Delete "$INSTDIR\aftercast.*.old"
  Delete "$INSTDIR\aftercast-tui.*.old"
  ; Not at an update: whoever took it out of the path meant it.
  ${If} $UpdateMode <> 1
    !insertmacro AC_PATH add
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro AC_ASIDE aftercast
  !insertmacro AC_ASIDE aftercast-tui
  Delete /REBOOTOK "$INSTDIR\aftercast.*.old"
  Delete /REBOOTOK "$INSTDIR\aftercast-tui.*.old"
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "${AC_KEY}" "TerminalApp"
    !insertmacro AC_PATH remove
  ${EndIf}
!macroend
