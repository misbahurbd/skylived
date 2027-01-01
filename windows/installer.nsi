; Installs Skylived for the current user, without administrator rights. build-windows.sh passes VERSION, EXE, LIST and OUT.
Unicode true
!include MUI2.nsh
!include "${LIST}" ; a macro that deletes each bundled wallpaper
Name "Skylived"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Skylived"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skylived"
!define MUI_ICON "skylived.ico"
!define MUI_UNICON "skylived.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\skylived.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Skylived"
!define MUI_FINISHPAGE_TEXT "Skylived lives by the clock in the taskbar. Click its icon to choose a city, wallpaper or weather."
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Skylived"
VIAddVersionKey "FileDescription" "Skylived Setup"
VIAddVersionKey "FileVersion" "${VERSION}"

; A running copy keeps its file locked, so ask it to end and wait until it has.
!macro Stop
  IfFileExists "$INSTDIR\skylived.exe" 0 stopped
  ExecWait '"$INSTDIR\skylived.exe" quit'
  StrCpy $0 0
  again:
    ClearErrors
    Delete "$INSTDIR\skylived.exe"
    IfErrors 0 stopped
    Sleep 250
    IntOp $0 $0 + 1
    IntCmp $0 40 stopped again stopped
  stopped:
  ClearErrors
!macroend

Section
  !insertmacro Stop
  SetOutPath "$INSTDIR"
  File "/oname=skylived.exe" "${EXE}"
  File skylived.ico
  File ..\assets\shared.sky
  SetOutPath "$INSTDIR\Wallpapers"
  File ..\assets\Wallpapers\*.sky
  SetOutPath "$INSTDIR"
  CreateShortcut "$SMPROGRAMS\Skylived.lnk" "$INSTDIR\skylived.exe"
  WriteRegStr HKCU "Software\Classes\skylived" "" "URL:Skylived"
  WriteRegStr HKCU "Software\Classes\skylived" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\skylived\shell\open\command" "" '"$INSTDIR\skylived.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.sky" "" "Skylived.Wallpaper"
  WriteRegStr HKCU "Software\Classes\Skylived.Wallpaper" "" "Skylived Wallpaper"
  WriteRegStr HKCU "Software\Classes\Skylived.Wallpaper\DefaultIcon" "" "$INSTDIR\skylived.ico"
  WriteRegStr HKCU "Software\Classes\Skylived.Wallpaper\shell\open\command" "" '"$INSTDIR\skylived.exe" "%1"'
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "Skylived"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\skylived.ico"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

; Settings and the user's own wallpapers stay. Only files that came with the app are removed.
Section Uninstall
  !insertmacro Stop
  Delete "$INSTDIR\skylived.exe"
  Delete "$INSTDIR\skylived.ico"
  Delete "$INSTDIR\shared.sky"
  !insertmacro Wallpapers
  RMDir "$INSTDIR\Wallpapers"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Skylived.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Skylived"
  DeleteRegKey HKCU "Software\Classes\skylived"
  DeleteRegKey HKCU "Software\Classes\Skylived.Wallpaper"
  DeleteRegValue HKCU "Software\Classes\.sky" ""
  DeleteRegKey /ifempty HKCU "Software\Classes\.sky"
  DeleteRegKey HKCU "${UNINST}"
SectionEnd
