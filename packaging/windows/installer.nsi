!include "MUI2.nsh"

Name "LAN Deck 0.1.0"
OutFile "..\..\dist\lan-deck-0.1.0-windows-x86_64-setup.exe"
InstallDir "$PROGRAMFILES64\LAN Deck"
InstallDirRegKey HKLM "Software\LAN Deck" "InstallDir"
RequestExecutionLevel admin
Unicode True

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\lan-deck.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Uruchom LAN Deck teraz"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Polish"
!insertmacro MUI_LANGUAGE "English"

Section "LAN Deck (wymagane)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "..\..\target\x86_64-pc-windows-gnu\release\lan-deck.exe"

  ; Zapisz ścieżkę instalacji i wpis w Dodaj/Usuń programy
  WriteRegStr HKLM "Software\LAN Deck" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\LAN Deck" "DisplayName" "LAN Deck — Stream Deck"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\LAN Deck" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\LAN Deck" "DisplayVersion" "0.1.0"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\LAN Deck" "Publisher" "LAN Deck"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Skróty w Menu Start i na Pulpicie
  CreateDirectory "$SMPROGRAMS\LAN Deck"
  CreateShortcut "$SMPROGRAMS\LAN Deck\LAN Deck.lnk" "$INSTDIR\lan-deck.exe"
  CreateShortcut "$SMPROGRAMS\LAN Deck\Odinstaluj LAN Deck.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\LAN Deck.lnk" "$INSTDIR\lan-deck.exe"

  ; Reguła Zapory Windows dla połączeń w sieci prywatnej (port 8420/TCP)
  nsExec::ExecToLog 'netsh advfirewall firewall add rule name="LAN Deck (TCP 8420)" dir=in action=allow program="$INSTDIR\lan-deck.exe" protocol=TCP localport=8420 profile=private enable=yes'
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name="LAN Deck (TCP 8420)"'
  Delete "$DESKTOP\LAN Deck.lnk"
  Delete "$SMPROGRAMS\LAN Deck\LAN Deck.lnk"
  Delete "$SMPROGRAMS\LAN Deck\Odinstaluj LAN Deck.lnk"
  RMDir "$SMPROGRAMS\LAN Deck"
  Delete "$INSTDIR\lan-deck.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\LAN Deck"
  DeleteRegKey HKLM "Software\LAN Deck"
SectionEnd
