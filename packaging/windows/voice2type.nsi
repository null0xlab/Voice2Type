Unicode true
!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define APP_NAME "Voice2Type"
!define APP_VERSION "0.1.0"
!define APP_PUBLISHER "Voice2Type contributors"
!define APP_EXE "voice2type.exe"
!define APP_ID "Voice2Type"
!define APP_URL "https://github.com/null0xlab/Voice2Type"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_ID}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define STARTUP_APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
!define APP_KEY "Software\Voice2Type"

Name "${APP_NAME}"
OutFile "..\..\dist\windows\Voice2Type-Setup-${APP_VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\Voice2Type"
InstallDirRegKey HKCU "${APP_KEY}" "InstallDir"
RequestExecutionLevel user
BrandingText "${APP_NAME}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
ManifestSupportedOS Win10

VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=1033 "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "MIT License"

!define MUI_ICON "..\..\assets\logo\voice2type.ico"
!define MUI_UNICON "..\..\assets\logo\voice2type.ico"
!define MUI_ABORTWARNING
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "assets\header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "assets\welcome.bmp"

!define MUI_WELCOMEPAGE_TITLE "$(V2T_WELCOME_TITLE)"
!define MUI_WELCOMEPAGE_TEXT "$(V2T_WELCOME_TEXT)"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "$(V2T_LAUNCH)"
!define MUI_FINISHPAGE_TEXT "$(V2T_DONE)"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(V2T_KEEP_PROFILE)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
Page custom OptionsPageShow OptionsPageLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!include "lang\languages.nsh"
!include "lang\strings.nsh"

Var DesktopShortcut
Var DesktopCheckbox

!macro CloseRunning
  nsExec::ExecToLog 'taskkill /IM ${APP_EXE} /F'
  Pop $0
  Sleep 500
!macroend

Function .onInit
  StrCpy $DesktopShortcut "1"
FunctionEnd

Function un.onInit
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallerLanguage"
  StrCmp $0 "" +2
  StrCpy $LANGUAGE $0
FunctionEnd

Function OptionsPageShow
  !insertmacro MUI_HEADER_TEXT "$(V2T_OPTIONS_TITLE)" ""
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateCheckbox} 0 10u 100% 14u "$(V2T_DESKTOP)"
  Pop $DesktopCheckbox
  ${If} $DesktopShortcut == "1"
    ${NSD_Check} $DesktopCheckbox
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function OptionsPageLeave
  ${NSD_GetState} $DesktopCheckbox $DesktopShortcut
FunctionEnd

Section "$(^NameDA)" SecMain
  SectionIn RO
  !insertmacro CloseRunning
  SetOutPath "$INSTDIR"
  File "..\..\target\release\${APP_EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${APP_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "InstallerLanguage" "$LANGUAGE"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "HelpLink" "${APP_URL}"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
  CreateDirectory "$SMPROGRAMS\Voice2Type"
  CreateShortcut "$SMPROGRAMS\Voice2Type\Voice2Type.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\Voice2Type\$(V2T_UNINSTALL).lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0
  ${If} $DesktopShortcut == "1"
    CreateShortcut "$DESKTOP\Voice2Type.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  ${EndIf}
SectionEnd

Section "Uninstall"
  !insertmacro CloseRunning
  Delete "$DESKTOP\Voice2Type.lnk"
  Delete "$SMPROGRAMS\Voice2Type\*.lnk"
  RMDir "$SMPROGRAMS\Voice2Type"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegValue HKCU "${RUN_KEY}" "Voice2Type"
  DeleteRegValue HKCU "${STARTUP_APPROVED_KEY}" "Voice2Type"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
  DeleteRegKey HKCU "Software\com.guchang233.voice2type"
  StrCpy $R0 ""
  ${GetOptions} $CMDLINE "/DELETE_DATA" $R0
  IfSilent silent_check
  MessageBox MB_YESNO|MB_ICONQUESTION "$(V2T_DELETE_PROFILE)" IDNO keep_profile
  Goto delete_profile
silent_check:
  StrCmp $R0 "" keep_profile
delete_profile:
  RMDir /r "$APPDATA\voice2type\Voice2Type"
  RMDir /r "$APPDATA\voice2type"
  RMDir /r "$LOCALAPPDATA\com.guchang233.voice2type"
keep_profile:
SectionEnd
