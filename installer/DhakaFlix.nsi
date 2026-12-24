; DhakaFlix Windows installer (NSIS 3, Modern UI 2)
; Per-user install: no administrator rights are required.
;
; Build with scripts/build-windows.sh. The script stages dhakaflix.exe, the
; VLC runtime (libvlc.dll, libvlccore.dll, plugins\) and LICENSE.txt in
; installer/staging and passes:
;   /DSTAGING_DIR=staging /DVERSION=<version> /DVERSION_NUM=<x.y.z.0>
;   /DOUT_FILE=<output installer path>

Unicode true
ManifestDPIAware true
ManifestSupportedOS win10

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef VERSION_NUM
  !define VERSION_NUM "0.1.0.0"
!endif
!ifndef STAGING_DIR
  !define STAGING_DIR "staging"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist\windows\DhakaFlix-Setup-${VERSION}-x64.exe"
!endif

!define APP_NAME "DhakaFlix"
!define APP_EXE "dhakaflix.exe"
!define APP_PUBLISHER "nexverse404"
!define CLOSE_APP_PS "Get-Process -Name dhakaflix -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and ($$_.Path -ieq (Join-Path $$env:DHAKAFLIX_INSTDIR 'dhakaflix.exe')) } | ForEach-Object { $$null = $$_.CloseMainWindow(); if (-not $$_.WaitForExit(3000)) { $$_.Kill() } }"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\DhakaFlix"
!define APP_REG_KEY "Software\DhakaFlix"

Name "${APP_NAME} ${VERSION}"
BrandingText "${APP_NAME} ${VERSION}"
OutFile "${OUT_FILE}"

; Per-user default; the user can change it on the directory page.
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${APP_REG_KEY}" "InstallDir"

RequestExecutionLevel user
ShowInstDetails show
ShowUninstDetails show
SetCompressor /SOLID zlib

; File properties shown in Explorer and Apps & features.
VIProductVersion "${VERSION_NUM}"
VIAddVersionKey /LANG=1033 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "GPL-3.0-or-later"

; ---------------------------------------------------------------------------
; Installer wizard pages
; ---------------------------------------------------------------------------
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Welcome to the ${APP_NAME} Setup Wizard"
!define MUI_WELCOMEPAGE_TEXT "This wizard will install ${APP_NAME} ${VERSION} on your computer.$\r$\n$\r$\n${APP_NAME} is a native desktop client for the DhakaFlix BDIX library. VLC is included, so no other media player is needed.$\r$\n$\r$\nClick Next to continue."
!insertmacro MUI_PAGE_WELCOME

!insertmacro MUI_PAGE_LICENSE "${STAGING_DIR}\LICENSE.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_TITLE "${APP_NAME} is installed"
!define MUI_FINISHPAGE_TEXT "${APP_NAME} ${VERSION} and VLC are installed.$\r$\n$\r$\nClick Finish to close this wizard."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Run ${APP_NAME}"
!define MUI_FINISHPAGE_LINK "Support DhakaFlix (optional)"
!define MUI_FINISHPAGE_LINK_LOCATION "https://nexverse404.github.io/DhakaFlix#donate"
!insertmacro MUI_PAGE_FINISH

; ---------------------------------------------------------------------------
; Uninstaller wizard pages
; ---------------------------------------------------------------------------
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"

LangString DESC_SecCore ${LANG_ENGLISH} "The ${APP_NAME} application, VLC for playback, the licence and the uninstaller."
LangString DESC_SecDesktop ${LANG_ENGLISH} "Create a ${APP_NAME} shortcut on the desktop."

; Close only the DhakaFlix process that runs from this install folder. It asks
; the window to close first, then terminates it if it does not exit.
!macro CloseRunningApp
  System::Call 'Kernel32::SetEnvironmentVariableW(w "DHAKAFLIX_INSTDIR", w "$INSTDIR")i'
  nsExec::ExecToStack '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "${CLOSE_APP_PS}"'
  Pop $0
  Pop $1
  ${If} $0 == 0
    Sleep 300
  ${EndIf}
!macroend

; ---------------------------------------------------------------------------
; Initialisation
; ---------------------------------------------------------------------------
Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "${APP_NAME} requires 64-bit Windows."
    Abort
  ${EndIf}
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
  SetShellVarContext current
FunctionEnd

Function un.onInit
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
  SetShellVarContext current
FunctionEnd

; ---------------------------------------------------------------------------
; Install sections
; ---------------------------------------------------------------------------
Section "${APP_NAME} (required)" SecCore
  SectionIn RO

  ; Close a running copy from this folder so an upgrade can replace it.
  !insertmacro CloseRunningApp

  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "${STAGING_DIR}\dhakaflix.exe"
  File "${STAGING_DIR}\libvlc.dll"
  File "${STAGING_DIR}\libvlccore.dll"
  File "${STAGING_DIR}\LICENSE.txt"
  File "${STAGING_DIR}\THIRD_PARTY_NOTICES.txt"
  File "${STAGING_DIR}\VLC-COPYING.txt"
  File "${STAGING_DIR}\BUILD-INFO.txt"
  SetOutPath "$INSTDIR\plugins"
  File /r "${STAGING_DIR}\plugins\*.*"
  SetOutPath "$INSTDIR\licenses"
  File "${STAGING_DIR}\OFL-Manrope.txt"
  File "${STAGING_DIR}\OFL-BricolageGrotesque.txt"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Start Menu shortcut (current user).
  CreateShortCut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0

  ; Remember the install folder for upgrades and register in Apps & features.
  WriteRegStr HKCU "${APP_REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} $(DESC_SecCore)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_SecDesktop)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ---------------------------------------------------------------------------
; Uninstall
; ---------------------------------------------------------------------------
Section "Uninstall"
  ; Close a running copy from this folder so its files are not locked.
  !insertmacro CloseRunningApp

  ; Shortcuts. The $PROFILE path also removes shortcuts made by older builds
  ; that used a fixed Desktop path.
  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$PROFILE\Desktop\${APP_NAME}.lnk"

  ; Installed files, including temporary files from older builds.
  Delete "$INSTDIR\dhakaflix.exe"
  Delete "$INSTDIR\libvlc.dll"
  Delete "$INSTDIR\libvlccore.dll"
  ; Files from older libmpv builds are removed on upgrade.
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\vulkan-1.dll"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.txt"
  Delete "$INSTDIR\VLC-COPYING.txt"
  Delete "$INSTDIR\BUILD-INFO.txt"
  Delete "$INSTDIR\licenses\OFL-Manrope.txt"
  Delete "$INSTDIR\licenses\OFL-BricolageGrotesque.txt"
  Delete "$INSTDIR\licenses\VulkanRT-License.txt"
  RMDir "$INSTDIR\licenses"
  RMDir /r "$INSTDIR\plugins"
  Delete "$INSTDIR\*.installing"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ; Registry entries. The uninstaller removes itself from the temp folder.
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_REG_KEY}"

  ; Per-user data: settings, watch history, server scans and covers. Ask first;
  ; keeping it lets a later install resume with the same library cache.
  IfSilent keep_user_data
  MessageBox MB_YESNO|MB_ICONQUESTION "Also delete your DhakaFlix settings, watch history, library cache and covers?$\r$\n$\r$\nChoose No to keep them for a future install." IDNO keep_user_data
  RMDir /r "$APPDATA\${APP_NAME}"
  RMDir /r "$LOCALAPPDATA\${APP_NAME}"
keep_user_data:
SectionEnd
