Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!define APP_NAME "Voice2Type"
!define APP_VERSION "0.1.0"
!define APP_PUBLISHER "Voice2Type contributors"
!define APP_EXE "voice2type.exe"
!define APP_ID "Voice2Type"

Name "${APP_NAME}"
OutFile "..\..\dist\windows\Voice2Type-Setup-${APP_VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\Voice2Type"
InstallDirRegKey HKCU "Software\Voice2Type" "InstallDir"
RequestExecutionLevel user
BrandingText "${APP_NAME}"
ShowInstDetails show
ShowUninstDetails show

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
!define MUI_LANGDLL_ALLLANGUAGES

!define MUI_WELCOMEPAGE_TITLE "$(V2T_WELCOME_TITLE)"
!define MUI_WELCOMEPAGE_TEXT "$(V2T_WELCOME_TEXT)"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "$(V2T_LAUNCH)"
!define MUI_FINISHPAGE_TEXT "$(V2T_DONE)"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(V2T_KEEP_PROFILE)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!include "lang\languages.nsh"
!include "lang\strings.nsh"


!macro CloseRunning
  nsExec::ExecToLog 'taskkill /IM ${APP_EXE} /F'
  Pop $0
  Sleep 300
!macroend

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Section "$(^NameDA)" SecMain
  SectionIn RO
  !insertmacro CloseRunning
  SetOutPath "$INSTDIR"
  File "..\..\target\release\${APP_EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Voice2Type" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type" "EstimatedSize" "$0"
  CreateDirectory "$SMPROGRAMS\Voice2Type"
  CreateShortcut "$SMPROGRAMS\Voice2Type\Voice2Type.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\Voice2Type\$(V2T_UNINSTALL).lnk" "$INSTDIR\uninstall.exe"
SectionEnd

Section /o "$(V2T_DESKTOP)" SecDesktop
  CreateShortcut "$DESKTOP\Voice2Type.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

Section "Uninstall"
  !insertmacro CloseRunning
  Delete "$DESKTOP\Voice2Type.lnk"
  Delete "$SMPROGRAMS\Voice2Type\Voice2Type.lnk"
  Delete "$SMPROGRAMS\Voice2Type\$(V2T_UNINSTALL).lnk"
  RMDir "$SMPROGRAMS\Voice2Type"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type"
  DeleteRegKey HKCU "Software\Voice2Type"
SectionEnd
