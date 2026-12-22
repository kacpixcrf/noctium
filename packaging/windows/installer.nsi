!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "WinMessages.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif

!define APP_NAME "Noctium Client"
!define APP_ID "noctium"
!define APP_EXECUTABLE "noctium.exe"
!define APP_AUTHOR "kacpixcrf"
!define BUNDLE_ID "com.kacpixcrf.noctium"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLE_ID}"
!define ICON_PATH "..\..\assets\icons\icon.ico"
!define BINARY_PATH "..\..\target\release\${APP_EXECUTABLE}"

Var UninstallDialog
Var DeleteDataCheckbox
Var DeleteAppData

Name "${APP_NAME}"
OutFile "..\..\dist\Noctium-${VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Noctium"
InstallDirRegKey HKCU "Software\${BUNDLE_ID}" "InstallDir"
RequestExecutionLevel user
Unicode true
SetCompressor /SOLID lzma

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "${APP_AUTHOR}"
VIAddVersionKey "FileDescription" "${APP_NAME}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 ${APP_AUTHOR}"

!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXECUTABLE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

UninstPage custom un.ConfirmPageCreate un.ConfirmPageLeave
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Function un.ConfirmPageCreate
  StrCpy $DeleteAppData ${BST_UNCHECKED}
  !insertmacro MUI_HEADER_TEXT "Uninstall ${APP_NAME}" "Remove ${APP_NAME} from your computer."

  nsDialogs::Create 1018
  Pop $UninstallDialog
  ${If} $UninstallDialog == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 24u "${APP_NAME} will be uninstalled from the following folder. Click Uninstall to start the uninstallation."
  Pop $0

  ${NSD_CreateLabel} 0 28u 100% 20u "$INSTDIR"
  Pop $0

  ${NSD_CreateCheckbox} 0 58u 100% 14u "Delete application data (profiles, worlds, accounts and settings)"
  Pop $DeleteDataCheckbox

  ${NSD_CreateLabel} 12u 74u 95% 14u "$APPDATA\.${APP_ID}"
  Pop $0

  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:Uninstall"

  nsDialogs::Show
FunctionEnd

Function un.ConfirmPageLeave
  ${NSD_GetState} $DeleteDataCheckbox $DeleteAppData
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  File "${BINARY_PATH}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXECUTABLE}"
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXECUTABLE}"

  WriteRegStr HKCU "Software\${BUNDLE_ID}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_AUTHOR}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXECUTABLE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$INSTDIR\${APP_EXECUTABLE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ${If} $DeleteAppData == ${BST_CHECKED}
    RMDir /r "$APPDATA\.${APP_ID}"
  ${EndIf}

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\${BUNDLE_ID}"
SectionEnd
