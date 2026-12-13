; Genshin-Go per-user installer (NSIS 3).
;
; Built by scripts/build-installer.ps1, which passes every value below as a
; /D define and refuses an app directory missing the launcher, nsh/ or the
; in-game agent. The layout is the same as the portable zip:
;
;   %LOCALAPPDATA%\Programs\Genshin-Go\Genshin-Go.exe
;   %LOCALAPPDATA%\Programs\Genshin-Go\nsh\...
;   %LOCALAPPDATA%\Programs\Genshin-Go\GenshinGoAgent\...
;
; User data stays in %LOCALAPPDATA%\Genshin-Go (or GENSHIN_GO_DATA_DIR) and is
; never touched by install, upgrade or a default uninstall.
;
; The uninstaller must be named unins000.exe: nsh-updater only preserves
; installer-owned files whose stem is `unins` + three digits (it treats them as
; Inno Setup's), so an in-app update would otherwise delete the uninstaller and
; break the Apps & features entry. See docs/app-installer.md.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 32

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"
!include "nsDialogs.nsh"

!ifndef APP_VERSION
  !error "APP_VERSION is required (see scripts/build-installer.ps1)"
!endif
!ifndef APP_FILE_VERSION
  !error "APP_FILE_VERSION is required (see scripts/build-installer.ps1)"
!endif
!ifndef APP_SOURCE
  !error "APP_SOURCE is required (see scripts/build-installer.ps1)"
!endif
!ifndef APP_OUT
  !error "APP_OUT is required (see scripts/build-installer.ps1)"
!endif

!define APP_NAME "Genshin-Go"
!define APP_ID "Genshin-Go"
!define APP_PUBLISHER "Genshin-Go"
!define APP_URL "https://github.com/IannTao/genshin-go/releases"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_ID}"
!define APP_KEY "Software\${APP_ID}"

Name "${APP_NAME}"
Caption "${APP_NAME} ${APP_VERSION} 安装程序"
OutFile "${APP_OUT}"
BrandingText "${APP_NAME} ${APP_VERSION}"

; Per-user install: fixed location, no elevation, no directory page. The app
; directory is replaced entry by entry by the in-app updater, which requires
; this directory to be named Genshin-Go (the release archive's single root).
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
RequestExecutionLevel user

VIProductVersion "${APP_FILE_VERSION}"
VIAddVersionKey /LANG=2052 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=2052 "FileVersion" "${APP_FILE_VERSION}"
VIAddVersionKey /LANG=2052 "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey /LANG=2052 "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey /LANG=2052 "LegalCopyright" ""

!ifdef APP_ICON
  !define MUI_ICON "${APP_ICON}"
  !define MUI_UNICON "${APP_ICON}"
!endif

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "安装 ${APP_NAME} ${APP_VERSION}"
!define MUI_WELCOMEPAGE_TEXT "${APP_NAME} 将安装到当前用户目录，不需要管理员权限。$\r$\n$\r$\n程序安装目录：$INSTDIR$\r$\n用户数据目录：$LOCALAPPDATA\${APP_NAME}$\r$\n$\r$\n安装与升级都不会改动用户数据；卸载默认保留用户数据。"
!insertmacro MUI_PAGE_WELCOME
Page custom OptionsPage OptionsPageLeave
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_NAME}.exe"
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 ${APP_NAME}"
!define MUI_FINISHPAGE_LINK "查看发布页"
!define MUI_FINISHPAGE_LINK_LOCATION "${APP_URL}"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
UninstPage custom un.DataPage un.DataPageLeave
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "SimpChinese"

Var DesktopShortcutCheckbox
Var DesktopShortcutState
Var DeleteDataCheckbox
Var DeleteDataState
Var DataDir
Var LockProbe

Function .onInit
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
  SetShellVarContext current
  StrCpy $DesktopShortcutState ${BST_UNCHECKED}
  ; Silent installs have no options page; the same choice can be made explicit.
  ${GetOptions} $CMDLINE "/DESKTOPSHORTCUT=" $0
  ${If} $0 == "1"
    StrCpy $DesktopShortcutState ${BST_CHECKED}
  ${EndIf}
FunctionEnd

; Opens the installed executable for append as a lock probe. A running image is
; not writable, so a failure means the launcher (or its tray process) is up.
; Retries after the user closes it; in silent mode fails with exit code 2.
Function CheckAppRunning
  checkRunning:
  ${If} ${FileExists} "$INSTDIR\${APP_NAME}.exe"
    ClearErrors
    FileOpen $LockProbe "$INSTDIR\${APP_NAME}.exe" a
    ${If} ${Errors}
      ${If} ${Silent}
        SetErrorLevel 2
        Quit
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP_NAME} 正在运行。$\r$\n$\r$\n请退出应用（包括托盘中的窗口）后点击“重试”。" IDRETRY checkRunning
      SetErrorLevel 2
      Quit
    ${Else}
      FileClose $LockProbe
    ${EndIf}
  ${EndIf}
FunctionEnd

Function OptionsPage
  ${If} ${FileExists} "$INSTDIR\${APP_NAME}.exe"
    !insertmacro MUI_HEADER_TEXT "升级 ${APP_NAME}" "检测到现有安装：将原地升级程序文件，用户数据与设置保留。"
  ${Else}
    !insertmacro MUI_HEADER_TEXT "安装选项" "选择快捷方式。开始菜单项始终创建。"
  ${EndIf}

  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 26u "程序安装目录：$INSTDIR$\r$\n用户数据目录：$LOCALAPPDATA\${APP_NAME}（安装与升级都不会改动它）"
  Pop $0

  ${NSD_CreateCheckbox} 0 36u 100% 12u "创建桌面快捷方式（默认只创建开始菜单项）"
  Pop $DesktopShortcutCheckbox
  ${If} $DesktopShortcutState == ${BST_CHECKED}
    ${NSD_Check} $DesktopShortcutCheckbox
  ${Else}
    ${NSD_Uncheck} $DesktopShortcutCheckbox
  ${EndIf}

  nsDialogs::Show
FunctionEnd

Function OptionsPageLeave
  ${NSD_GetState} $DesktopShortcutCheckbox $DesktopShortcutState
FunctionEnd

Section "${APP_NAME}（必需）" SecApp
  SectionIn RO

  Call CheckAppRunning

  SetOutPath "$INSTDIR"
  ; Replace the bundled trees wholesale so files removed from a new version do
  ; not linger, matching what the in-app updater does. The uninstaller lives in
  ; the root and is kept.
  RMDir /r "$INSTDIR\nsh"
  RMDir /r "$INSTDIR\GenshinGoAgent"
  Delete "$INSTDIR\.nsh-updater-old-*"

  File /r "${APP_SOURCE}\*.*"

  WriteUninstaller "$INSTDIR\unins000.exe"

  WriteRegStr HKCU "${APP_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "Version" "${APP_VERSION}"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_NAME}.exe,0"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\unins000.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\unins000.exe" /S'
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"

  CreateDirectory "$SMPROGRAMS"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\${APP_NAME}.exe" "" "$INSTDIR\${APP_NAME}.exe" 0
  ${If} $DesktopShortcutState == ${BST_CHECKED}
    CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_NAME}.exe" "" "$INSTDIR\${APP_NAME}.exe" 0
  ${EndIf}
SectionEnd

Function un.onInit
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
  SetShellVarContext current

  ; Same precedence as the app: an absolute GENSHIN_GO_DATA_DIR wins over
  ; %LOCALAPPDATA%\Genshin-Go. A relative value is ignored (the app rejects it).
  ReadEnvStr $DataDir "GENSHIN_GO_DATA_DIR"
  ${If} $DataDir == ""
    StrCpy $DataDir "$LOCALAPPDATA\${APP_NAME}"
  ${Else}
    StrCpy $0 $DataDir 3
    StrCpy $1 $0 1 1
    ${If} $1 != ":"
      StrCpy $DataDir "$LOCALAPPDATA\${APP_NAME}"
    ${Else}
      StrCpy $1 $0 1 2
      ${If} $1 != "\"
        StrCpy $DataDir "$LOCALAPPDATA\${APP_NAME}"
      ${EndIf}
    ${EndIf}
  ${EndIf}

  StrCpy $DeleteDataState ${BST_UNCHECKED}
  ${GetOptions} $CMDLINE "/DELETEUSERDATA=" $0
  ${If} $0 == "1"
    StrCpy $DeleteDataState ${BST_CHECKED}
  ${EndIf}
FunctionEnd

Function un.CheckAppRunning
  unCheckRunning:
  ; Deleting the executable is the definitive probe: Windows refuses to delete
  ; an image that is still mapped, and on success the file is already gone.
  ${If} ${FileExists} "$INSTDIR\${APP_NAME}.exe"
    ClearErrors
    Delete "$INSTDIR\${APP_NAME}.exe"
    ${If} ${FileExists} "$INSTDIR\${APP_NAME}.exe"
      ${If} ${Silent}
        SetErrorLevel 3
        Quit
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP_NAME} 正在运行。$\r$\n$\r$\n请退出应用（包括托盘中的窗口）后点击“重试”。" IDRETRY unCheckRunning
      SetErrorLevel 3
      Quit
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.DataPage
  !insertmacro MUI_HEADER_TEXT "卸载 ${APP_NAME}" "程序文件会被删除；用户数据默认保留。"

  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 40u "将删除程序目录：$\r$\n$INSTDIR$\r$\n$\r$\n用户数据默认保留在：$\r$\n$DataDir"
  Pop $0

  ${NSD_CreateCheckbox} 0 52u 100% 12u "同时删除本地数据（设置、账号缓存、已下载资料与日志）"
  Pop $DeleteDataCheckbox
  ${If} $DeleteDataState == ${BST_CHECKED}
    ${NSD_Check} $DeleteDataCheckbox
  ${EndIf}

  nsDialogs::Show
FunctionEnd

Function un.DataPageLeave
  ${NSD_GetState} $DeleteDataCheckbox $DeleteDataState
  ${If} $DeleteDataState == ${BST_CHECKED}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "确定要同时删除本地数据吗？$\r$\n$\r$\n$DataDir$\r$\n$\r$\n此操作不可撤销：账号缓存、设置与已下载的资料都需要重新获取。" IDNO unKeepData
    Return
    unKeepData:
    StrCpy $DeleteDataState ${BST_UNCHECKED}
  ${EndIf}
FunctionEnd

Section "Uninstall"
  Call un.CheckAppRunning

  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$DESKTOP\${APP_NAME}.lnk"

  RMDir /r "$INSTDIR\nsh"
  RMDir /r "$INSTDIR\GenshinGoAgent"
  Delete "$INSTDIR\${APP_NAME}.exe"
  Delete "$INSTDIR\.nsh-updater-old-*"
  Delete "$INSTDIR\unins000.exe"
  ; The package also has root-level runtime files (dxcompiler.dll et al.), so
  ; clear the whole dedicated directory. A directory shared with the data
  ; directory is only emptied, never recursively removed, unless the user chose
  ; to delete the data too.
  ${If} $INSTDIR != $DataDir
    RMDir /r "$INSTDIR"
  ${Else}
    RMDir "$INSTDIR"
  ${EndIf}

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"

  ${If} $DeleteDataState == ${BST_CHECKED}
    RMDir /r "$DataDir"
  ${EndIf}
SectionEnd
