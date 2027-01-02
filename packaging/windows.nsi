; Windows kurulum dosyası.
; makensis -DVERSION=1.0.0 -DPROGRAM=<TuneBolt.exe> -DOUT=<çıkacak dosya> packaging/windows.nsi
; Önceki uygulamanın (0.1) güncelleyicisi de bunu çalıştırır: /P soru sormaz, /R bitince uygulamayı açar.
; /S hiç görünmez; /ALLUSERS ya da /CURRENTUSER kimin için, /DESKTOP masaüstüne de, /D=<klasör> nereye.
; Yönetici izni yalnızca "tüm kullanıcılar" seçilince istenir: kurulum kendini /ELEVATED ile bir kez daha,
; görünmeden açar; o yalnızca ortak yerlere yazar, kullanıcının kendi kayıtlarına dokunmaz.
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
Page custom AskOptions TakeOptions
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

LangString Options ${LANG_ENGLISH} "Install options"
LangString Options ${LANG_TURKISH} "Kurulum seçenekleri"
LangString OptionsMore ${LANG_ENGLISH} "Choose who TuneBolt is installed for."
LangString OptionsMore ${LANG_TURKISH} "TuneBolt'un kimler için kurulacağını seç."
LangString OnlyMe ${LANG_ENGLISH} "Install only for &me"
LangString OnlyMe ${LANG_TURKISH} "&Yalnızca bu kullanıcı için kur"
LangString OnlyMeMore ${LANG_ENGLISH} "Doesn't need administrator permission."
LangString OnlyMeMore ${LANG_TURKISH} "Yönetici izni gerektirmez."
LangString Everyone ${LANG_ENGLISH} "Install for &all users of this computer"
LangString Everyone ${LANG_TURKISH} "&Tüm kullanıcılar için kur"
LangString EveryoneMore ${LANG_ENGLISH} "Windows asks for administrator permission. Everyone keeps their own settings and sign-in."
LangString EveryoneMore ${LANG_TURKISH} "Windows yönetici izni ister. Herkesin ayarları ve oturumu kendine özel kalır."
LangString OnDesktop ${LANG_ENGLISH} "Add a &desktop shortcut"
LangString OnDesktop ${LANG_TURKISH} "&Masaüstüne kısayol ekle"
LangString Asking ${LANG_ENGLISH} "Waiting for administrator permission..."
LangString Asking ${LANG_TURKISH} "Yönetici izni bekleniyor..."
LangString Denied ${LANG_ENGLISH} "Administrator permission wasn't given. Press Retry to be asked again, or cancel and install TuneBolt only for yourself."
LangString Denied ${LANG_TURKISH} "Yönetici izni verilmedi. Yeniden sorulması için Yeniden Dene'ye bas ya da iptal edip TuneBolt'u yalnızca kendin için kur."
LangString DeniedRemoval ${LANG_ENGLISH} "TuneBolt is installed for all users; removing it needs administrator permission."
LangString DeniedRemoval ${LANG_TURKISH} "TuneBolt tüm kullanıcılar için kurulu; kaldırmak için yönetici izni gerekiyor."

; ShellExecuteEx'in bilgi yapısı; 64 bitte göstericiler hizalanır.
!if "${NSIS_PTR_SIZE}" > 4
    !define INFO_SIZE 112
    !define INFO_GAP "i 0, "
    !define INFO_SKIP "i, "
!else
    !define INFO_SIZE 60
    !define INFO_GAP ""
    !define INFO_SKIP ""
!endif
!define CLOSE_PROCESS 0x40
!define CANCELLED 1223
; Yetkili kopyanın, dosya kullanımda olduğu için bıraktığını bildiren sonucu
!define IN_USE 5

Var Passive
Var Restart
Var Elevated
Var Scope
Var Given
Var WantsLink
Var OnlyMeButton
Var EveryoneButton
Var LinkBox

; FILE'ı yönetici olarak açar ve bitmesini bekler. Yığında sonucu kalır: çıkış kodu ya da CANCELLED.
!macro RunElevated FILE ARGUMENTS
    System::Call '*(i ${INFO_SIZE}, i ${CLOSE_PROCESS}, p $HWNDPARENT, t "runas", t "${FILE}", t `${ARGUMENTS}`, \
        p 0, i 0, ${INFO_GAP}p 0, p 0, p 0, p 0, i 0, ${INFO_GAP}p 0, p 0)p.r6'
    System::Call 'shell32::ShellExecuteExW(p r6)i.r7 ?e'
    Pop $8
    ${If} $7 == 0
        ${If} $8 == 0
            StrCpy $8 ${CANCELLED}
        ${EndIf}
    ${Else}
        System::Call '*$6(i, i, p, p, p, p, p, i, ${INFO_SKIP}p, p, p, p, i, ${INFO_SKIP}p, p.r7)'
        System::Call 'kernel32::WaitForSingleObject(p r7, i -1)'
        System::Call 'kernel32::GetExitCodeProcess(p r7, *i.r8)'
        System::Call 'kernel32::CloseHandle(p r7)'
    ${EndIf}
    System::Free $6
    Push $8
!macroend

!macro HasOption NAME RESULT
    ClearErrors
    ${GetOptions} $0 "${NAME}" $1
    ${IfNot} ${Errors}
        StrCpy ${RESULT} 1
    ${EndIf}
!macroend

Function .onInit
    SetRegView 64
    StrCpy $Passive 0
    StrCpy $Restart 0
    StrCpy $Elevated 0
    StrCpy $WantsLink 0
    ; /D= ile verilen klasör, seçim değişse de korunur.
    StrCpy $Given 0
    ${If} $INSTDIR != "$LOCALAPPDATA\${NAME}"
        StrCpy $Given 1
    ${EndIf}
    ${GetParameters} $0
    !insertmacro HasOption "/P" $Passive
    !insertmacro HasOption "/R" $Restart
    !insertmacro HasOption "/ELEVATED" $Elevated
    ${If} $Passive == 1
        SetAutoClose true
    ${EndIf}

    ; Kurulu olan nasılsa öyle sürer; ilk kurulum yalnızca bu kullanıcı içindir.
    StrCpy $Scope me
    ReadRegStr $2 HKCU "${UNINSTALL}" "DisplayVersion"
    ReadRegStr $3 HKLM "${UNINSTALL}" "DisplayVersion"
    ${If} $2 == ""
    ${AndIf} $3 != ""
        StrCpy $Scope all
    ${EndIf}
    StrCpy $4 0
    !insertmacro HasOption "/ALLUSERS" $4
    ${If} $4 == 1
        StrCpy $Scope all
    ${EndIf}
    StrCpy $4 0
    !insertmacro HasOption "/CURRENTUSER" $4
    ${If} $4 == 1
        StrCpy $Scope me
    ${EndIf}
    Call ChoosePlace

    ; Masaüstünde kısayol varsa yenilenir, yoksa kullanıcı kaldırmıştır. İlk kurulumda kutu işaretli gelir;
    ; soru sorulmuyorsa kısayol ancak /DESKTOP ile eklenir.
    ${If} $2 == ""
    ${AndIf} $3 == ""
    ${AndIf} $Passive == 0
    ${AndIfNot} ${Silent}
        StrCpy $WantsLink 1
    ${EndIf}
    ${If} $Elevated == 0
        Call LookAtDesktop
        SetShellVarContext all
        Call LookAtDesktop
        SetShellVarContext current
    ${EndIf}
    !insertmacro HasOption "/DESKTOP" $WantsLink
FunctionEnd

Function LookAtDesktop
    ${If} ${FileExists} "$DESKTOP\TuneBolt.lnk"
    ${OrIf} ${FileExists} "$DESKTOP\${NAME}.lnk"
        StrCpy $WantsLink 1
    ${EndIf}
FunctionEnd

Function ChoosePlace
    ${If} $Given == 1
        Return
    ${EndIf}
    ${If} $Scope == all
        ReadRegStr $INSTDIR HKLM "${PLACE}" ""
        ${If} $INSTDIR == ""
            StrCpy $INSTDIR "$PROGRAMFILES64\${NAME}"
        ${EndIf}
    ${Else}
        ReadRegStr $INSTDIR HKCU "${PLACE}" ""
        ${If} $INSTDIR == ""
            StrCpy $INSTDIR "$LOCALAPPDATA\${NAME}"
        ${EndIf}
    ${EndIf}
FunctionEnd

Function AskOptions
    Call SkipIfPassive
    !insertmacro MUI_HEADER_TEXT "$(Options)" "$(OptionsMore)"
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateRadioButton} 0 4u 100% 12u "$(OnlyMe)"
    Pop $OnlyMeButton
    ${NSD_CreateLabel} 12u 17u 95% 10u "$(OnlyMeMore)"
    Pop $0
    ${NSD_CreateRadioButton} 0 36u 100% 12u "$(Everyone)"
    Pop $EveryoneButton
    ${NSD_CreateLabel} 12u 49u 95% 18u "$(EveryoneMore)"
    Pop $0
    ${NSD_CreateCheckbox} 0 82u 100% 12u "$(OnDesktop)"
    Pop $LinkBox
    ${If} $Scope == all
        ${NSD_Check} $EveryoneButton
        ${NSD_SetFocus} $EveryoneButton
    ${Else}
        ${NSD_Check} $OnlyMeButton
        ${NSD_SetFocus} $OnlyMeButton
    ${EndIf}
    ${If} $WantsLink == 1
        ${NSD_Check} $LinkBox
    ${EndIf}
    nsDialogs::Show
FunctionEnd

Function TakeOptions
    ${NSD_GetState} $LinkBox $WantsLink
    ${NSD_GetState} $EveryoneButton $0
    StrCpy $1 $Scope
    ${If} $0 == ${BST_CHECKED}
        StrCpy $Scope all
    ${Else}
        StrCpy $Scope me
    ${EndIf}
    ; Geri dönüp seçimi değiştirmeyenin elle seçtiği klasör durur.
    ${If} $1 != $Scope
        Call ChoosePlace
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
    ${If} $Scope == all
    ${AndIf} $Elevated == 0
        Call PutForEveryone
        Call LeaveOwnCopy
        Return
    ${EndIf}
    ; Kısayollar ve "Yüklü uygulamalar" kaydı seçilen kapsama yazılır (SHCTX: HKCU ya da HKLM).
    ${If} $Scope == all
        SetShellVarContext all
    ${EndIf}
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
            ${If} $Elevated == 1
                SetErrorLevel ${IN_USE}
                Quit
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
    ${If} $Scope == me
        DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${NAME}"
    ${EndIf}

    CreateShortcut "$SMPROGRAMS\TuneBolt.lnk" "$INSTDIR\TuneBolt.exe"
    !insertmacro Identify "$SMPROGRAMS\TuneBolt.lnk"
    Delete "$DESKTOP\${NAME}.lnk"
    ${If} $WantsLink == 1
        CreateShortcut "$DESKTOP\TuneBolt.lnk" "$INSTDIR\TuneBolt.exe"
        !insertmacro Identify "$DESKTOP\TuneBolt.lnk"
    ${Else}
        Delete "$DESKTOP\TuneBolt.lnk"
    ${EndIf}

    WriteRegStr SHCTX "${PLACE}" "" "$INSTDIR"
    WriteRegStr SHCTX "${UNINSTALL}" "DisplayName" "${NAME}"
    WriteRegStr SHCTX "${UNINSTALL}" "DisplayIcon" '"$INSTDIR\TuneBolt.exe"'
    WriteRegStr SHCTX "${UNINSTALL}" "DisplayVersion" "${VERSION}"
    WriteRegStr SHCTX "${UNINSTALL}" "Publisher" "unalsoftware"
    WriteRegStr SHCTX "${UNINSTALL}" "InstallLocation" "$INSTDIR"
    WriteRegStr SHCTX "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr SHCTX "${UNINSTALL}" "URLInfoAbout" "https://github.com/suleymanfatihunal/tunebolt-for-youtube-music"
    WriteRegDWORD SHCTX "${UNINSTALL}" "NoModify" 1
    WriteRegDWORD SHCTX "${UNINSTALL}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD SHCTX "${UNINSTALL}" "EstimatedSize" "$0"
SectionEnd

Function PutForEveryone
    StrCpy $9 ""
    ${If} $WantsLink == 1
        StrCpy $9 "/DESKTOP "
    ${EndIf}
    retry:
        DetailPrint "$(Asking)"
        !insertmacro RunElevated "$EXEPATH" "/S /ELEVATED /ALLUSERS $9/D=$INSTDIR"
        Pop $0
        ${If} $0 == 0
            Return
        ${ElseIf} $0 == ${IN_USE}
            MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
        ${Else}
            MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Denied)" /SD IDCANCEL IDRETRY retry
        ${EndIf}
        SetErrorLevel 2
        Abort
FunctionEnd

; Uygulama artık herkes için kurulu: bu kullanıcının kendi kopyası kalkar, ayarları ve oturumu durur.
Function LeaveOwnCopy
    ReadRegStr $9 HKCU "${PLACE}" ""
    ${If} $9 == ""
        Return
    ${EndIf}
    ${If} $9 != $INSTDIR
        Delete "$9\TuneBolt.exe"
        Delete "$9\TuneBolt.old"
        Delete "$9\TuneBolt.new"
        Delete "$9\licenses.txt"
        Delete "$9\uninstall.exe"
        RMDir "$9"
    ${EndIf}
    Delete "$SMPROGRAMS\TuneBolt.lnk"
    Delete "$SMPROGRAMS\${NAME}.lnk"
    Delete "$DESKTOP\TuneBolt.lnk"
    Delete "$DESKTOP\${NAME}.lnk"
    DeleteRegKey HKCU "${UNINSTALL}"
    DeleteRegKey HKCU "${PLACE}"
    DeleteRegKey /ifempty HKCU "Software\unalsoftware"
    ; Windows açılınca başlatma açıksa yeni yeri gösterir.
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TuneBolt"
    ${If} $0 != ""
        WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TuneBolt" '"$INSTDIR\TuneBolt.exe" --tray'
    ${EndIf}
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${NAME}"
FunctionEnd

Function un.onInit
    SetRegView 64
    ${GetParameters} $0
    StrCpy $Elevated 0
    !insertmacro HasOption "/ELEVATED" $Elevated
    StrCpy $Scope me
    ReadRegStr $1 HKLM "${PLACE}" ""
    ${If} $1 == $INSTDIR
        StrCpy $Scope all
    ${EndIf}
FunctionEnd

Section Uninstall
    ${If} $Scope == all
    ${AndIf} $Elevated == 0
        retry:
            ; Kaldırma programı kendini geçici klasöre kopyalayıp oradan çalışır; yetkili kopya da oradan açılır.
            !insertmacro RunElevated "$EXEPATH" "/S /ELEVATED _?=$INSTDIR"
            Pop $0
            ${If} $0 == ${IN_USE}
                MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
                Abort
            ${ElseIf} $0 != 0
                MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(DeniedRemoval)" /SD IDCANCEL IDRETRY retry
                Abort
            ${EndIf}
    ${Else}
        ${If} $Scope == all
            SetShellVarContext all
        ${EndIf}
        Call un.Take
    ${EndIf}
    ${If} $Elevated == 1
        Return
    ${EndIf}

    ; Bundan sonrası bu kullanıcının kendi kayıtları
    SetShellVarContext current
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TuneBolt"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\${IDENTITY}"
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(Forget)" /SD IDNO IDNO keep
        RMDir /r "$LOCALAPPDATA\TuneBolt"
    keep:
SectionEnd

Function un.Take
    retry:
        ClearErrors
        Delete "$INSTDIR\TuneBolt.exe"
        ${If} ${Errors}
            ${If} $Elevated == 1
                SetErrorLevel ${IN_USE}
                Quit
            ${EndIf}
            MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
            Abort
        ${EndIf}
    Delete "$INSTDIR\TuneBolt.old"
    Delete "$INSTDIR\TuneBolt.new"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\TuneBolt.lnk"
    Delete "$DESKTOP\TuneBolt.lnk"
    DeleteRegKey SHCTX "${UNINSTALL}"
    DeleteRegKey SHCTX "${PLACE}"
    DeleteRegKey /ifempty SHCTX "Software\unalsoftware"
FunctionEnd
