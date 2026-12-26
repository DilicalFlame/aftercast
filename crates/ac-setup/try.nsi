; Shows every page of the installer and installs nothing (docs/updates.md). It has the pages and the
; settings of Tauri's own script; the work is only waiting.
Target x86-unicode
Unicode true
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
SetCompressor /SOLID lzma
RequestExecutionLevel user
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
Var PassiveMode
!define AC_DIR "${__FILEDIR__}\..\ac-app"
!include "${AC_DIR}\installer.look.nsh"

Name "Aftercast"
OutFile "..\..\target\try-setup.exe"
InstallDir "$LOCALAPPDATA\Aftercast"
!define MUI_ICON "..\..\assets\logo\favicon.ico"
!define MUI_UNICON "..\..\assets\logo\favicon.ico"
Var one
Var two

!insertmacro MUI_PAGE_WELCOME
Page custom Again
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_NOAUTOCLOSE
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION Nothing
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION Nothing
!insertmacro MUI_PAGE_FINISH
!define MUI_PAGE_CUSTOMFUNCTION_SHOW un.Show
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English

Function Nothing
FunctionEnd

Function Again
  !insertmacro MUI_HEADER_TEXT "Already Installed" "Choose how you want to install Aftercast."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 24u "An older version of Aftercast is installed on your system. It's recommended that you uninstall the current version before installing. Select the operation you want to perform and click Next to continue."
  Pop $0
  ${NSD_CreateRadioButton} 30u 50u -30u 8u "Uninstall before installing"
  Pop $one
  ${NSD_CreateRadioButton} 30u 70u -30u 8u "Do not uninstall"
  Pop $two
  SendMessage $one ${BM_SETCHECK} ${BST_CHECKED} 0
  ${NSD_SetFocus} $one
  nsDialogs::Show
FunctionEnd

Function un.Show
  FindWindow $0 "#32770" "" $HWNDPARENT
  System::Call 'user32::CreateWindowExW(i ${__NSD_CheckBox_EXSTYLE}, w "${__NSD_CheckBox_CLASS}", w "Delete the application data", i ${__NSD_CheckBox_STYLE}, i 0, i 100, i 400, i 25, p r0, p 0, p 0, p 0) p .s'
  Pop $1
FunctionEnd

!macro WAIT
  ${For} $R0 1 100
    DetailPrint "Extract: a file with a name, number $R0"
    Sleep 45
  ${Next}
!macroend

Section
  !insertmacro WAIT
  WriteUninstaller "$EXEDIR\try-remove.exe"
  SetAutoClose true
SectionEnd

Section Uninstall
  !insertmacro WAIT
SectionEnd
