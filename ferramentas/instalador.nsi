; Instalador do ByTune, só para o usuário atual (não pede administrador).
; O Soloist não vai junto: é o ByTune que baixa ele do Spotify, porque redistribuir é proibido.
; Compilar com ferramentas\instalador.ps1

Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!ifndef VERSAO
  !error "Use ferramentas\instalador.ps1"
!endif
!define CHAVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\ByTune"

Name "ByTune"
OutFile "..\target\ByTune-${VERSAO}-instalador.exe"
InstallDir "$LOCALAPPDATA\Programs\ByTune"
InstallDirRegKey HKCU "${CHAVE}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
VIProductVersion "${VERSAO}.0"
VIAddVersionKey "ProductName" "ByTune"
VIAddVersionKey "FileDescription" "Instalador do ByTune"
VIAddVersionKey "FileVersion" "${VERSAO}"
VIAddVersionKey "LegalCopyright" ""

!define MUI_ICON "..\assets\app\bytune.ico"
!define MUI_UNICON "..\assets\app\bytune.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\bytune.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir o ByTune"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

; Fecha o ByTune aberto e espera até 6 segundos ele sair.
!macro FecharApp
  StrCpy $1 0
  ${Do}
    FindWindow $0 "ByTune.Bandeja"
    ${If} $0 = 0
      ${ExitDo}
    ${EndIf}
    SendMessage $0 16 0 0 /TIMEOUT=2000
    Sleep 300
    IntOp $1 $1 + 1
  ${LoopUntil} $1 > 20
  Sleep 300
!macroend

Section
  !insertmacro FecharApp
  SetOutPath "$INSTDIR"
  File "..\target\instalador\release\bytune.exe"
  File "..\target\licencas.txt"
  Delete "$INSTDIR\licenca-da-fonte.txt" ; nome usado pela primeira 0.2.0
  WriteUninstaller "$INSTDIR\desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\ByTune.lnk" "$INSTDIR\bytune.exe" "" "$INSTDIR\bytune.exe" 0
  WriteRegStr HKCU "${CHAVE}" "DisplayName" "ByTune"
  WriteRegStr HKCU "${CHAVE}" "DisplayVersion" "${VERSAO}"
  WriteRegStr HKCU "${CHAVE}" "DisplayIcon" "$INSTDIR\bytune.exe"
  WriteRegStr HKCU "${CHAVE}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CHAVE}" "UninstallString" '"$INSTDIR\desinstalar.exe"'
  WriteRegStr HKCU "${CHAVE}" "QuietUninstallString" '"$INSTDIR\desinstalar.exe" /S'
  WriteRegDWORD HKCU "${CHAVE}" "NoModify" 1
  WriteRegDWORD HKCU "${CHAVE}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  !insertmacro FecharApp
  Delete "$INSTDIR\bytune.exe"
  Delete "$INSTDIR\licencas.txt"
  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\ByTune.lnk"
  DeleteRegKey HKCU "${CHAVE}"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Apagar também a sua chave do Soloist, os ajustes e o login do Spotify?$\r$\n$\r$\nSe for instalar de novo, escolha Não." /SD IDNO IDNO manter
    RMDir /r "$LOCALAPPDATA\ByTune\soloist"
    RMDir "$LOCALAPPDATA\ByTune"
    nsExec::Exec 'cmdkey /delete:ByTune/Spotify'
  manter:
SectionEnd
