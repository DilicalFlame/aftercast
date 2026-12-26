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

!macro AC_LOOK_FUNCTIONS un end
  Function ${un}acLook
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
