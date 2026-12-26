; What the installer says, and its look (crates/ac-setup). Included by installer.nsh, and by
; crates/ac-setup/try.nsi, which shows the pages and installs nothing.

!ifndef AC_LOOK
  !define AC_LOOK "${AC_DIR}\..\..\target\i686-pc-windows-msvc\release\ac_setup.dll"
!endif

!define MUI_WELCOMEPAGE_TITLE "Hello, this is Aftercast"
!define MUI_WELCOMEPAGE_TEXT "Stream, record and edit your coding sessions.$\r$\n$\r$\nIt takes less than a minute to put in."
!define MUI_PAGE_HEADER_TEXT "Where should it go?"
!define MUI_PAGE_HEADER_SUBTEXT "This folder is fine for nearly everyone."
!define MUI_DIRECTORYPAGE_TEXT_TOP "To put it in another folder, press Browse."
!define MUI_FINISHPAGE_TITLE "It is ready"
!define MUI_FINISHPAGE_TEXT "Aftercast is on this computer. It keeps itself up to date from here on."
!define MUI_FINISHPAGE_RUN_TEXT "Open it now"

!define MUI_CUSTOMFUNCTION_GUIINIT acLook
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.acLook

; Whether the terminal app goes in: 1 or 0, and "" until it is known.
Var AcTui
Var AcTuiBox
!define AC_KEY "Software\DilicalFlame\Aftercast"

; What was asked for with /TUI=1 or /TUI=0, else what was chosen the last time.
!macro AC_TUI_KNOW
  ${If} $AcTui == ""
    ${GetParameters} $0
    ${GetOptions} $0 "/TUI=" $AcTui
    ${If} $AcTui == ""
      ReadRegStr $AcTui HKCU "${AC_KEY}" "TerminalApp"
    ${EndIf}
    ${If} $AcTui == ""
      StrCpy $AcTui 0
      ; 1.0.0 had it inside aftercast.exe and did not ask: whoever has that one keeps it.
      ${If} ${FileExists} "$INSTDIR\aftercast.exe"
        StrCpy $AcTui 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

; A page of its own before the one for the folder. Tauri's script has no place for one, so
; the folder's page brings it along.
!macroundef MUI_PAGE_DIRECTORY
!macro MUI_PAGE_DIRECTORY
  Page custom acParts acPartsLeave
  Function acParts
    ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
    !insertmacro MUI_HEADER_TEXT "Do you like terminals?" "You get the app, and the aftercast command for scripts and assistants."
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 0 100% 24u "There is also a terminal app: the same streams and recordings, all by keyboard. Open this installer again to add it or take it out."
    Pop $0
    ${NSD_CreateCheckbox} 0 30u 100% 12u "Add the terminal app"
    Pop $AcTuiBox
    ${NSD_SetState} $AcTuiBox $AcTui
    nsDialogs::Show
  FunctionEnd
  Function acPartsLeave
    ${NSD_GetState} $AcTuiBox $AcTui
  FunctionEnd

  !insertmacro MUI_PAGE_INIT
  !insertmacro MUI_PAGEDECLARATION_DIRECTORY
!macroend

; Known before any page: one of them may take the older version away.
!macro AC_BEFORE
  !insertmacro AC_TUI_KNOW
!macroend
!macro un.AC_BEFORE
!macroend

!macro AC_LOOK_FUNCTIONS un end
  Function ${un}acLook
    !insertmacro ${un}AC_BEFORE
    InitPluginsDir
    File "/oname=$PLUGINSDIR\look.dll" "${AC_LOOK}"
    System::Call '$PLUGINSDIR\look.dll::dress(p $HWNDPARENT) i .s'
    Pop $0 ; "error" when it does not load: the plain look stays
  FunctionEnd

  ; Let go of, so that the folder it is in can be deleted.
  Function ${end}
    System::Call 'kernel32::GetModuleHandleW(w "$PLUGINSDIR\look.dll") p .r0'
    ${If} $0 P<> 0
      System::Call '$PLUGINSDIR\look.dll::undress() i'
      ${Do}
        System::Call 'kernel32::GetModuleHandleW(w "$PLUGINSDIR\look.dll") p .r0'
        ${IfThen} $0 P= 0 ${|} ${ExitDo} ${|}
        System::Call 'kernel32::FreeLibrary(p r0)'
      ${Loop}
    ${EndIf}
  FunctionEnd
!macroend
!insertmacro AC_LOOK_FUNCTIONS "" .onGUIEnd
!insertmacro AC_LOOK_FUNCTIONS "un." un.onGUIEnd
