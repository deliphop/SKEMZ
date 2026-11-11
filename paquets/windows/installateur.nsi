; Installateur Windows de SKEMZ (NSIS 3).
; Installe pour l'utilisateur courant, sans droits d'administrateur :
; utilisable sur un PC de bureau verrouillé.
;
;   makensis -DVERSION=0.10.1 -DEXE=chemin\SKEMZ.exe -DOUT=SKEMZ-pour-Windows.exe installateur.nsi

Unicode true
; SKEMZ est en 64 bits : l'installateur aussi.
Target amd64-unicode
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include "MUI2.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
  !error "Passer -DVERSION=x.y.z"
!endif
!ifndef EXE
  !error "Passer -DEXE=chemin vers SKEMZ.exe"
!endif
!ifndef OUT
  !define OUT "SKEMZ-${VERSION}-pour-Windows.exe"
!endif

!define CLE_DESINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\SKEMZ"
!define TYPE_FICHIER "SKEMZ.board"

Name "SKEMZ"
Caption "Installation de SKEMZ ${VERSION}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\SKEMZ"
InstallDirRegKey HKCU "Software\SKEMZ" "Dossier"
BrandingText "SKEMZ ${VERSION} · aucune connexion réseau"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1036 "ProductName" "SKEMZ"
VIAddVersionKey /LANG=1036 "FileDescription" "Installation de SKEMZ"
VIAddVersionKey /LANG=1036 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "LegalCopyright" "SKEMZ"

!define MUI_ICON "..\..\assets\icon\SKEMZ.ico"
!define MUI_UNICON "..\..\assets\icon\SKEMZ.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEFINISHPAGE_BITMAP "accueil.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "accueil.bmp"
!define MUI_COMPONENTSPAGE_NODESC

!define MUI_WELCOMEPAGE_TITLE "Installer SKEMZ ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "SKEMZ dessine des schémas techniques sur un tableau blanc, sans compte et sans connexion : vos fichiers restent sur cet ordinateur.$\r$\n$\r$\nL'installation ne demande pas de droits d'administrateur."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\SKEMZ.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer SKEMZ"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "French"

Section "SKEMZ" SecApp
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "/oname=SKEMZ.exe" "${EXE}"
  File "/oname=LISEZ-MOI.txt" "..\..\distribution-guides\LISEZ-MOI-windows.txt"
  WriteUninstaller "$INSTDIR\Desinstaller SKEMZ.exe"
  WriteRegStr HKCU "Software\SKEMZ" "Dossier" "$INSTDIR"

  CreateShortcut "$SMPROGRAMS\SKEMZ.lnk" "$INSTDIR\SKEMZ.exe" "" "$INSTDIR\SKEMZ.exe" 0

  WriteRegStr HKCU "${CLE_DESINSTALL}" "DisplayName" "SKEMZ"
  WriteRegStr HKCU "${CLE_DESINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${CLE_DESINSTALL}" "Publisher" "SKEMZ"
  WriteRegStr HKCU "${CLE_DESINSTALL}" "DisplayIcon" "$INSTDIR\SKEMZ.exe"
  WriteRegStr HKCU "${CLE_DESINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CLE_DESINSTALL}" "UninstallString" '"$INSTDIR\Desinstaller SKEMZ.exe"'
  WriteRegDWORD HKCU "${CLE_DESINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${CLE_DESINSTALL}" "NoRepair" 1
  WriteRegDWORD HKCU "${CLE_DESINSTALL}" "EstimatedSize" 20000
SectionEnd

Section "Raccourci sur le bureau" SecBureau
  CreateShortcut "$DESKTOP\SKEMZ.lnk" "$INSTDIR\SKEMZ.exe" "" "$INSTDIR\SKEMZ.exe" 0
SectionEnd

Section "Ouvrir les fichiers .board avec SKEMZ" SecAssoc
  WriteRegStr HKCU "Software\Classes\.board" "" "${TYPE_FICHIER}"
  WriteRegStr HKCU "Software\Classes\${TYPE_FICHIER}" "" "Schéma SKEMZ"
  WriteRegStr HKCU "Software\Classes\${TYPE_FICHIER}\DefaultIcon" "" "$INSTDIR\SKEMZ.exe,0"
  WriteRegStr HKCU "Software\Classes\${TYPE_FICHIER}\shell\open\command" "" '"$INSTDIR\SKEMZ.exe" "%1"'
  WriteRegStr HKCU "Software\SKEMZ" "Association" "1"
  ; Prévenir l'Explorateur pour qu'il mette les icônes à jour.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\SKEMZ.exe"
  Delete "$INSTDIR\LISEZ-MOI.txt"
  Delete "$INSTDIR\Desinstaller SKEMZ.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\SKEMZ.lnk"
  Delete "$DESKTOP\SKEMZ.lnk"
  ReadRegStr $0 HKCU "Software\SKEMZ" "Association"
  ${If} $0 == "1"
    DeleteRegKey HKCU "Software\Classes\${TYPE_FICHIER}"
    ReadRegStr $1 HKCU "Software\Classes\.board" ""
    ${If} $1 == "${TYPE_FICHIER}"
      DeleteRegKey HKCU "Software\Classes\.board"
    ${EndIf}
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${EndIf}
  DeleteRegKey HKCU "${CLE_DESINSTALL}"
  DeleteRegKey HKCU "Software\SKEMZ"
  ; Les schémas, la session et la bibliothèque (%APPDATA%\SKEMZ) ne sont
  ; jamais supprimés : ce sont les données de l'utilisateur.
SectionEnd
