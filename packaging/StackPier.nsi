; Build with NSIS 3 after creating the x64 distribution.
Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "Sections.nsh"

!ifdef NATIVE
  !define APP "StackPier-Native"
  !define PRODUCT "StackPierNative"
  !define OUTPUT "StackPier-Native-Windows-x64-Setup.exe"
  !ifndef PAYLOAD
    !define PAYLOAD "..\dist\StackPier-Native-Windows-x64.exe"
  !endif
!else
!define PRODUCT "StackPier"
!define OUTPUT "StackPier-Windows-x64-Setup.exe"
!define APP "栈桥-StackPier"
!ifndef PAYLOAD
  !define PAYLOAD "..\dist\StackPier-Windows-x64.exe"
!endif
!endif
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT}"
!define WEBVIEW "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Name "${APP}"
OutFile "..\dist\${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\${PRODUCT}"
RequestExecutionLevel user
!define MUI_COMPONENTSPAGE_NODESC
SetCompressor /SOLID lzma
ManifestSupportedOS all
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} Setup (Windows x64)"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "StackPier contributors"

!define MUI_ICON "StackPier.ico"
!define MUI_UNICON "StackPier.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP}.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

LangString Unsupported ${LANG_SIMPCHINESE} "需要 64 位 Windows 10 或更高版本。"
LangString Unsupported ${LANG_ENGLISH} "StackPier requires 64-bit Windows 10 or later."
LangString NeedRuntime ${LANG_SIMPCHINESE} "缺少 Microsoft Edge WebView2 运行时。是否打开微软下载页？安装运行时后，请重新运行此安装程序。"
LangString NeedRuntime ${LANG_ENGLISH} "Microsoft Edge WebView2 Runtime is required. Open the Microsoft download page? Run Setup again after installing the runtime."

LangString DesktopLink ${LANG_SIMPCHINESE} "创建桌面快捷方式"
LangString DesktopLink ${LANG_ENGLISH} "Create a desktop shortcut"

Section "StackPier"
  SectionIn RO
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File /oname=${APP}.exe "${PAYLOAD}"
  SetRegView 64
!ifndef NATIVE
  ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
  ReadRegStr $1 HKCU "${UNKEY}" "DisplayVersion"
  ${If} $0 == $INSTDIR
  ${AndIf} $1 == "0.6.0"
    Delete "$INSTDIR\WebView2Loader.dll"
  ${EndIf}
!endif
  File /oname=StackPier-LICENSE "..\LICENSE"
!ifndef NATIVE
  SetOutPath "$INSTDIR\Licenses"
  File "..\ui\vendor\*-LICENSE"
  SetOutPath "$INSTDIR"
!endif
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${APP}.exe"
  ReadRegDWORD $0 HKCU "${UNKEY}" "DesktopShortcut"
  ${If} $0 == 1
    Delete "$DESKTOP\${APP}.lnk"
  ${EndIf}
  WriteRegDWORD HKCU "${UNKEY}" "DesktopShortcut" 0
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "StackPier"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\${APP}.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd

Section "$(DesktopLink)" Desktop
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${APP}.exe"
  SetRegView 64
  WriteRegDWORD HKCU "${UNKEY}" "DesktopShortcut" 1
SectionEnd

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP|MB_OK "$(Unsupported)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!ifndef NATIVE
  ; The default 32-bit registry view addresses EdgeUpdate under WOW6432Node.
  ReadRegStr $0 HKLM "${WEBVIEW}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "${WEBVIEW}" "pv"
    ${If} $0 == ""
    ${OrIf} $0 == "0.0.0.0"
      MessageBox MB_ICONQUESTION|MB_YESNO "$(NeedRuntime)" /SD IDNO IDNO cancel
      ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/#download-section"
      cancel:
      SetErrorLevel 2
      Abort
    ${EndIf}
  ${EndIf}
!endif
  SetRegView 64
  ReadRegDWORD $0 HKCU "${UNKEY}" "DesktopShortcut"
  ${IfNot} ${Errors}
  ${AndIf} $0 == 0
    !insertmacro UnselectSection ${Desktop}
  ${EndIf}
  ${GetParameters} $0
  ${GetOptions} $0 "/DESKTOP=" $1
  ${If} $1 == "0"
    !insertmacro UnselectSection ${Desktop}
  ${ElseIf} $1 == "1"
    !insertmacro SelectSection ${Desktop}
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  Delete "$INSTDIR\${APP}.exe"
  Delete "$INSTDIR\StackPier-LICENSE"
!ifndef NATIVE
  Delete "$INSTDIR\Licenses\addon-fit-LICENSE"
  Delete "$INSTDIR\Licenses\lucide-static-LICENSE"
  Delete "$INSTDIR\Licenses\markdown-it-LICENSE"
  Delete "$INSTDIR\Licenses\xterm-LICENSE"
  RMDir "$INSTDIR\Licenses"
!endif
  ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
  ${If} $0 != $INSTDIR
    Return
  ${EndIf}
  ReadRegDWORD $0 HKCU "${UNKEY}" "DesktopShortcut"
  ${If} $0 == 1
    Delete "$DESKTOP\${APP}.lnk"
  ${EndIf}
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNKEY}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
