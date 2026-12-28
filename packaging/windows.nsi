; Windows kurulum dosyası.
; makensis -DVERSION=1.0.0 -DPROGRAM=<TuneBolt.exe> -DOUT=<çıkacak dosya> packaging/windows.nsi
; Yönetici izni istemez. Önceki uygulamanın (0.1) güncelleyicisi de bunu çalıştırır:
; /P soru sormaz, /R bitince uygulamayı açar, /S hiç görünmez.
Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include Win\COM.nsh
!include Win\Propkey.nsh

; Önceki uygulamayla aynı ad; böylece onun yerine geçer, listede iki TuneBolt durmaz.
!define NAME "TuneBolt for YouTube Music"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
!define PLACE "Software\unalsoftware\${NAME}"
!define IDENTITY "TuneBolt"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\${NAME}"
InstallDirRegKey HKCU "${PLACE}" ""
BrandingText "unalsoftware"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey FileDescription "${NAME}"
VIAddVersionKey CompanyName "unalsoftware"
VIAddVersionKey LegalCopyright "GPL-3.0"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION Launch
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English
!insertmacro MUI_LANGUAGE Turkish

LangString Running ${LANG_ENGLISH} "TuneBolt is running. Close it, also from the tray icon next to the clock, and press Retry."
LangString Running ${LANG_TURKISH} "TuneBolt açık. Saatin yanındaki simgesinden de kapatıp Yeniden Dene'ye bas."
LangString Forget ${LANG_ENGLISH} "Also delete your settings, queue and sign-in on this computer?"
LangString Forget ${LANG_TURKISH} "Bu bilgisayardaki ayarların, sıran ve oturumun da silinsin mi?"

Var Passive
Var Restart

Function .onInit
    StrCpy $Passive 0
    StrCpy $Restart 0
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/P" $1
    ${IfNot} ${Errors}
        StrCpy $Passive 1
        SetAutoClose true
    ${EndIf}
    ClearErrors
    ${GetOptions} $0 "/R" $1
    ${IfNot} ${Errors}
        StrCpy $Restart 1
    ${EndIf}
FunctionEnd

Function SkipIfPassive
    ${If} $Passive == 1
        Abort
    ${EndIf}
FunctionEnd

Function Launch
    Exec '"$INSTDIR\TuneBolt.exe"'
FunctionEnd

Function .onInstSuccess
    ${If} $Restart == 1
        Call Launch
    ${EndIf}
FunctionEnd

; Kısayolun kimliği uygulamanınkiyle aynı olunca Windows ikisini tek uygulama sayar;
; medya bilgisini gösteren programlar da adı kısayoldan okur.
!macro Identify LINK
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
    ${If} $0 P<> 0
        ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
        ${If} $1 P<> 0
            ${IPersistFile::Load} $1 '("${LINK}", ${STGM_READWRITE})'
            ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}", .r2)'
            ${If} $2 P<> 0
                System::Call 'Oleaut32::SysAllocString(w "${IDENTITY}")p.r3'
                System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID})p.r4'
                System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_BSTR},,p r3)p.r5'
                ${IPropertyStore::SetValue} $2 '($4, $5)'
                System::Call 'Oleaut32::SysFreeString(p r3)'
                System::Free $4
                System::Free $5
                ${IPropertyStore::Commit} $2 ""
                ${IUnknown::Release} $2 ""
                ${IPersistFile::Save} $1 '("${LINK}", 1)'
            ${EndIf}
            ${IUnknown::Release} $1 ""
        ${EndIf}
        ${IUnknown::Release} $0 ""
    ${EndIf}
!macroend

Section
    SetOutPath "$INSTDIR"
    ; Güncelleyici bizi, eski uygulama kapanırken çalıştırır; dosya birkaç saniye daha kullanımda kalabilir.
    StrCpy $0 0
    retry:
        ClearErrors
        Delete "$INSTDIR\TuneBolt.exe"
        ${If} ${Errors}
            ${If} $0 < 20
                IntOp $0 $0 + 1
                Sleep 500
                Goto retry
            ${EndIf}
            MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
            Abort
        ${EndIf}
    File "/oname=TuneBolt.exe" "${PROGRAM}"
    WriteUninstaller "$INSTDIR\uninstall.exe"
    Delete "$INSTDIR\TuneBolt.old"
    Delete "$INSTDIR\TuneBolt.new"
    ; Önceki uygulamadan kalanlar
    Delete "$INSTDIR\licenses.txt"
    Delete "$SMPROGRAMS\${NAME}.lnk"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${NAME}"

    CreateShortcut "$SMPROGRAMS\TuneBolt.lnk" "$INSTDIR\TuneBolt.exe"
    !insertmacro Identify "$SMPROGRAMS\TuneBolt.lnk"
    ${If} ${FileExists} "$DESKTOP\${NAME}.lnk"
        Delete "$DESKTOP\${NAME}.lnk"
        CreateShortcut "$DESKTOP\TuneBolt.lnk" "$INSTDIR\TuneBolt.exe"
        !insertmacro Identify "$DESKTOP\TuneBolt.lnk"
    ${EndIf}

    WriteRegStr HKCU "${PLACE}" "" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" '"$INSTDIR\TuneBolt.exe"'
    WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL}" "Publisher" "unalsoftware"
    WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL}" "URLInfoAbout" "https://github.com/suleymanfatihunal/tunebolt-for-youtube-music"
    WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" "$0"
SectionEnd

Section Uninstall
    retry:
        ClearErrors
        Delete "$INSTDIR\TuneBolt.exe"
        ${If} ${Errors}
            MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
            Abort
        ${EndIf}
    Delete "$INSTDIR\TuneBolt.old"
    Delete "$INSTDIR\TuneBolt.new"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\TuneBolt.lnk"
    Delete "$DESKTOP\TuneBolt.lnk"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TuneBolt"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\${IDENTITY}"
    DeleteRegKey HKCU "${UNINSTALL}"
    DeleteRegKey HKCU "${PLACE}"
    DeleteRegKey /ifempty HKCU "Software\unalsoftware"
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(Forget)" /SD IDNO IDNO keep
        RMDir /r "$LOCALAPPDATA\TuneBolt"
    keep:
SectionEnd
