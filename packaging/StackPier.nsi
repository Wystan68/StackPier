; Build with NSIS 3 after creating the x64 distribution.
Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "LogicLib.nsh"

!define APP "栈桥-StackPier"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StackPier"
!define WEBVIEW "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!ifndef PAYLOAD
  !define PAYLOAD "../dist/栈桥-StackPier-Windows-x64"
!endif

Name "${APP}"
OutFile "../dist/StackPier-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\StackPier"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestSupportedOS all
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "StackPier Setup (Windows x64)"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "StackPier contributors"

!define MUI_ICON "StackPier.ico"
!define MUI_UNICON "StackPier.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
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

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP|MB_OK "$(Unsupported)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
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
FunctionEnd

Section "StackPier"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${PAYLOAD}/${APP}.exe"
  File "${PAYLOAD}/WebView2Loader.dll"
  File "../LICENSE"
  SetOutPath "$INSTDIR\Licenses"
  File "${PAYLOAD}/Licenses/*-LICENSE"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${APP}.exe"
  SetRegView 64
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "StackPier"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\${APP}.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  Delete "$INSTDIR\${APP}.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Licenses\addon-fit-LICENSE"
  Delete "$INSTDIR\Licenses\lucide-static-LICENSE"
  Delete "$INSTDIR\Licenses\markdown-it-LICENSE"
  Delete "$INSTDIR\Licenses\xterm-LICENSE"
  RMDir "$INSTDIR\Licenses"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNKEY}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
