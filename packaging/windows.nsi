; makensis -DVERSION=x.y.z packaging/windows.nsi
Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include MUI2.nsh
!include FileFunc.nsh

!ifndef VERSION
  !error "VERSION is not defined"
!endif
!ifndef EXE
  !define EXE "..\target\release\aburio.exe"
!endif
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\aburio"

Name "aburio"
OutFile "..\dist\aburio-${VERSION}-windows-x86_64-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\aburio"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "aburio"
VIAddVersionKey "FileDescription" "aburio Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-only"

!define MUI_ICON "..\assets\app\aburio.ico"
!define MUI_UNICON "..\assets\app\aburio.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\aburio.exe"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Japanese"

; アプリからの更新では、終了を最大30秒待つ
Function WaitForExit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors done
  StrCpy $2 0
  loop:
    ClearErrors
    Delete "$INSTDIR\aburio.exe"
    IfErrors 0 done
    IntOp $2 $2 + 1
    IntCmp $2 60 give_up
    Sleep 500
    Goto loop
  give_up:
    Abort
  done:
FunctionEnd

; /Sでは完了ページが出ないので、ここで起動し直す
Function .onInstSuccess
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors done
  Exec '"$INSTDIR\aburio.exe"'
  done:
FunctionEnd

Section
  Call WaitForExit
  SetOutPath "$INSTDIR"
  File "/oname=aburio.exe" "${EXE}"
  File "..\LICENSE"
  File "..\THIRD_PARTY.md"
  SetOutPath "$INSTDIR\licenses"
  File "..\assets\LICENSE-material-symbols"
  File "..\assets\fonts\LICENSE-GoogleSansFlex"
  File "..\assets\fonts\LICENSE-NotoSansJP"
  ; ショートカットの作業フォルダになる
  SetOutPath "$INSTDIR"
  CreateShortcut "$SMPROGRAMS\aburio.lnk" "$INSTDIR\aburio.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "aburio"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\aburio.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "minittupoyo"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\aburio.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY.md"
  Delete "$INSTDIR\licenses\LICENSE-*"
  RMDir "$INSTDIR\licenses"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\aburio.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
