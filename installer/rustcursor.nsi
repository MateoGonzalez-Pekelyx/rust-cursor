

Unicode true
!include "MUI2.nsh"

!ifndef BIN
  !define BIN "..\target\release"
!endif
!define VERSION "1.1.0"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustCursor"

Name "RustCursor"
OutFile "RustCursor-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\RustCursor"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\assets\rustcursor.ico"
!define MUI_UNICON "..\assets\rustcursor.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\cursor-ui.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir RustCursor"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "English"

!macro CloseRunning un
Function ${un}CloseRunning
  FindWindow $0 "" "RustCursor"
  SendMessage $0 0x0010 0 0 /TIMEOUT=3000
  FindWindow $0 "RustCursorDaemonWindow"
  SendMessage $0 0x0010 0 0 /TIMEOUT=3000
  Sleep 1200
FunctionEnd
!macroend
!insertmacro CloseRunning ""
!insertmacro CloseRunning "un."

Section "RustCursor" SecMain
  SectionIn RO
  Call CloseRunning
  SetOutPath "$INSTDIR"
  File "${BIN}\cursor-daemon.exe"
  File "${BIN}\cursor-ui.exe"
  File "..\catalog.example.json"
  File "..\README.md"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\RustCursor.lnk" "$INSTDIR\cursor-ui.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "RustCursor"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\cursor-ui.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Acceso directo en el escritorio" SecDesktop
  CreateShortcut "$DESKTOP\RustCursor.lnk" "$INSTDIR\cursor-ui.exe"
SectionEnd

Section "Iniciar con Windows" SecAutostart
  ExecWait '"$INSTDIR\cursor-daemon.exe" --autostart on'
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "La aplicación y su programa de fondo."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Crea un ícono en el escritorio."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutostart} "Mantiene tu cursor al reiniciar la PC."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  Call un.CloseRunning

  ExecWait '"$INSTDIR\cursor-daemon.exe" --restore'
  ExecWait '"$INSTDIR\cursor-daemon.exe" --autostart off'
  Delete "$INSTDIR\cursor-daemon.exe"
  Delete "$INSTDIR\cursor-ui.exe"
  Delete "$INSTDIR\catalog.example.json"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\RustCursor.lnk"
  Delete "$DESKTOP\RustCursor.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "¿Borrar también tu biblioteca de cursores y ajustes?" /SD IDNO IDNO keep
  RMDir /r "$APPDATA\RustCursor"
  keep:
SectionEnd
