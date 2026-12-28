; The Windows installer. Built by scripts/windows.sh, which passes VERSION, APP, LICENCES and OUTPUT.
;
; It installs for the signed-in user, without administrator rights. The first page depends on what
; is already there: install, update (this is newer) or replace (this is the same or older).
; Settings are kept in every case. The texts are in languages.nsh.
;
; Before version 0.5 the app was called Rs Controller. Its files, settings and entries are taken over.

Unicode true
ManifestDPIAware true
ManifestSupportedOS Win10
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include MUI2.nsh
!include nsDialogs.nsh
!include LogicLib.nsh
!include WordFunc.nsh
!include x64.nsh
!include WinVer.nsh

!define NAME "Rs Virtual Controller"
!define ID "RsVirtualController" ; in file names, folders and the registry
!define PROGRAM "${ID}.exe"
!define UNINSTALL_KEYS "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define UNINSTALL_KEY "${UNINSTALL_KEYS}\${ID}"
!define OLD_NAME "Rs Controller"
!define OLD_ID "RsController"
!define OLD_PROGRAM "${OLD_ID}.exe"
!define OLD_UNINSTALL_KEY "${UNINSTALL_KEYS}\${OLD_ID}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_ONCE_KEY "Software\Microsoft\Windows\CurrentVersion\RunOnce"
!define APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
; The same names as in the app. The first two are the same in every version.
!define MUTEX "RsController.SingleInstance"
!define QUIT_EVENT "RsController.SingleInstance.Quit"
!define HELPER_KEY "SYSTEM\CurrentControlSet\Services\${ID}Helper"
!define OLD_HELPER_KEY "SYSTEM\CurrentControlSet\Services\${OLD_ID}Helper"

Name "${NAME}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
BrandingText "${NAME} ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey FileDescription "${NAME} Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "Rs Ecosystem"

Var Installed     ; the version that is installed, or empty
Var OldDir        ; where the app is under its old name, or empty
Var File          ; for WaitForFile
Var Situation     ; new, update, same or older
Var Verb
Var Explanation
Var WantsShortcut
Var Checkbox
Var RemoveSettings
Var RemoveVirtualPad
Var RemoveHidHide
Var VirtualPadCheckbox
Var HidHideCheckbox

!define MUI_ICON "..\Windows\Assets\icon.ico"
!define MUI_UNICON "..\Windows\Assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"

Page custom StartPage StartPageLeave
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "$(FinishTitle)"
!define MUI_FINISHPAGE_TEXT "$(FinishText)"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PROGRAM}"
!define MUI_FINISHPAGE_RUN_TEXT "$(OpenNow)"
!insertmacro MUI_PAGE_FINISH

UninstPage custom un.StartPage un.StartPageLeave
!insertmacro MUI_UNPAGE_INSTFILES

!include languages.nsh

; ---- Closing the app ----

; Asks a running app to quit, which gives the real gamepads back, and waits for it. The app is
; never killed: that could leave a gamepad hidden. Stops the installer if the app keeps running.
!macro CloseApp un
; Pushes 1 if any copy of the app is running, wherever it is.
Function ${un}IsRunning
  ; SYNCHRONIZE
  System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "${MUTEX}") p .r0'
  ${If} $0 P<> 0
    System::Call 'kernel32::CloseHandle(p r0)'
    Push 1
  ${Else}
    Push 0
  ${EndIf}
FunctionEnd

Function ${un}CloseApp
  retry:
  Call ${un}IsRunning
  Pop $0
  ${If} $0 = 0
    Return
  ${EndIf}
  DetailPrint "$(Closing)"
  ; EVENT_MODIFY_STATE. Versions before 0.3 do not have the event.
  System::Call 'kernel32::OpenEventW(i 2, i 0, w "${QUIT_EVENT}") p .r1'
  ${If} $1 P<> 0
    System::Call 'kernel32::SetEvent(p r1)'
    System::Call 'kernel32::CloseHandle(p r1)'
    ; Giving the gamepads back takes a few seconds at most.
    ${For} $2 1 100
      Sleep 200
      Call ${un}IsRunning
      Pop $0
      ${If} $0 = 0
        Return
      ${EndIf}
    ${Next}
  ${EndIf}
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(StillRunning)" /SD IDCANCEL IDRETRY retry
  SetErrorLevel 2
  Abort "$(StoppedRunning)"
FunctionEnd

; Waits until $File can be replaced. The process ends a moment after it lets go of the name.
Function ${un}WaitForFile
  ${For} $2 1 50
    ${IfNot} ${FileExists} $File
      Return
    ${EndIf}
    ClearErrors
    FileOpen $0 $File a
    ${IfNot} ${Errors}
      FileClose $0
      Return
    ${EndIf}
    Sleep 200
  ${Next}
FunctionEnd
!macroend
!insertmacro CloseApp ""
!insertmacro CloseApp "un."

; ---- Install, update or replace ----

!macro OnlyOne
  ; One installer or uninstaller at a time; the name lasts as long as this process.
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "${ID}.Setup") p .r1 ?e'
  Pop $0
  ${If} $0 = 183 ; ERROR_ALREADY_EXISTS
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(AlreadyOpen)" /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "$(NeedsWindows)" /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  !insertmacro OnlyOne

  ReadRegStr $Installed HKCU "${UNINSTALL_KEY}" "DisplayVersion"
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $INSTDIR $0
  ${EndIf}
  ; Deleted by hand: that is a new installation.
  ${IfNot} ${FileExists} "$INSTDIR\${PROGRAM}"
    StrCpy $Installed ""
  ${EndIf}
  ReadRegStr $OldDir HKCU "${OLD_UNINSTALL_KEY}" "InstallLocation"
  ${If} $OldDir != ""
  ${AndIf} ${FileExists} "$OldDir\${OLD_PROGRAM}"
    ${If} $Installed == ""
      ReadRegStr $Installed HKCU "${OLD_UNINSTALL_KEY}" "DisplayVersion"
    ${EndIf}
  ${Else}
    StrCpy $OldDir ""
  ${EndIf}

  ; Asked once, starting from English. The app starts in this language too, until another one is
  ; picked there.
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "Language"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "${OLD_UNINSTALL_KEY}" "Language"
  ${EndIf}
  ${If} $0 != ""
    StrCpy $LANGUAGE $0
  ${Else}
    StrCpy $LANGUAGE ${LANG_ENGLISH}
    !define MUI_LANGDLL_WINDOWTITLE "${NAME}"
    !define MUI_LANGDLL_INFO "Language / Bahasa / 语言 / 言語"
    !insertmacro MUI_LANGDLL_DISPLAY
  ${EndIf}

  StrCpy $WantsShortcut ${BST_CHECKED}
  StrCpy $Situation "new"
  ${If} $Installed != ""
    ; A shortcut that was deleted does not come back by itself.
    ${IfNot} ${FileExists} "$DESKTOP\${NAME}.lnk"
    ${AndIfNot} ${FileExists} "$DESKTOP\${OLD_NAME}.lnk"
      StrCpy $WantsShortcut ${BST_UNCHECKED}
    ${EndIf}
    ${VersionCompare} "${VERSION}" "$Installed" $0
    ${If} $0 = 1
      StrCpy $Situation "update"
    ${ElseIf} $0 = 0
      StrCpy $Situation "same"
    ${Else}
      StrCpy $Situation "older"
    ${EndIf}
  ${EndIf}
FunctionEnd

; The language only takes effect after .onInit, so the words are chosen here.
Function StartPage
  ${If} $Situation == "new"
    StrCpy $Verb "$(Install)"
    StrCpy $Explanation "$(InstallText)"
  ${ElseIf} $Situation == "update"
    StrCpy $Verb "$(Update)"
    StrCpy $Explanation "$(UpdateText)"
  ${ElseIf} $Situation == "same"
    StrCpy $Verb "$(Replace)"
    StrCpy $Explanation "$(SameText)"
  ${Else}
    StrCpy $Verb "$(Replace)"
    StrCpy $Explanation "$(OlderText)"
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$Verb ${NAME}" "$(Version)"
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 80u "$Explanation"
  Pop $0
  ${NSD_CreateCheckbox} 0 90u 100% 12u "$(Shortcut)"
  Pop $Checkbox
  ${NSD_SetState} $Checkbox $WantsShortcut
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$Verb"
  nsDialogs::Show
FunctionEnd

Function StartPageLeave
  ${NSD_GetState} $Checkbox $WantsShortcut
FunctionEnd

; A setting of the old name goes to the new one, unless that is there already.
!macro TakeOver key old new
  ReadRegStr $0 HKCU "${key}" "${new}"
  ReadRegStr $1 HKCU "${key}" "${old}"
  ${If} $0 == ""
  ${AndIf} $1 != ""
    WriteRegStr HKCU "${key}" "${new}" $1
  ${EndIf}
  DeleteRegValue HKCU "${key}" "${old}"
!macroend

; Runs once the new program is in place. The old helper service stays until the player allows the new
; one, because replacing it needs permission.
Function TakeOverOldName
  ${If} ${FileExists} "$APPDATA\${OLD_ID}\*.*"
  ${AndIfNot} ${FileExists} "$APPDATA\${ID}\*.*"
    ClearErrors
    Rename "$APPDATA\${OLD_ID}" "$APPDATA\${ID}"
    ${If} ${Errors}
      CreateDirectory "$APPDATA\${ID}"
      CopyFiles /SILENT "$APPDATA\${OLD_ID}\*.*" "$APPDATA\${ID}"
    ${EndIf}
  ${EndIf}

  !insertmacro TakeOver "${RUN_KEY}" "${OLD_ID}" "${ID}"
  !insertmacro TakeOver "${RUN_ONCE_KEY}" "${OLD_ID}Restore" "${ID}Restore"
  ; Switched off in the Task Manager stays switched off. This value is binary.
  System::Alloc 64
  Pop $2
  System::Call 'shlwapi::SHGetValueW(p 0x80000001, w "${APPROVED_KEY}", w "${OLD_ID}", *i .r3, p r2, *i 64 r4) i .r0'
  ${If} $0 = 0
    System::Call 'shlwapi::SHSetValueW(p 0x80000001, w "${APPROVED_KEY}", w "${ID}", i r3, p r2, i r4) i .r0'
    DeleteRegValue HKCU "${APPROVED_KEY}" "${OLD_ID}"
  ${EndIf}
  System::Free $2

  Delete "$SMPROGRAMS\${OLD_NAME}.lnk"
  Delete "$DESKTOP\${OLD_NAME}.lnk"
  ${If} $OldDir != ""
    StrCpy $File "$OldDir\${OLD_PROGRAM}"
    Call WaitForFile
    Delete $File
    Delete "$OldDir\Uninstall.exe"
    RMDir "$OldDir" ; only if empty
  ${EndIf}
  RMDir /r "$TEMP\.net\${OLD_ID}"
  DeleteRegKey HKCU "${OLD_UNINSTALL_KEY}"
FunctionEnd

Section "Install"
  Call CloseApp
  StrCpy $File "$INSTDIR\${PROGRAM}"
  Call WaitForFile
  SetOutPath "$INSTDIR"
  File "/oname=${PROGRAM}" "${APP}"
  File "/oname=Licences.txt" "${LICENCES}"
  ; .NET unpacks some libraries here, once for each version.
  RMDir /r "$TEMP\.net\${ID}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  Call TakeOverOldName

  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${PROGRAM}"
  ${If} $WantsShortcut = ${BST_CHECKED}
    CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${PROGRAM}"
  ${Else}
    Delete "$DESKTOP\${NAME}.lnk"
  ${EndIf}

  ; A copy that was used without the installer may have these: they must start this one from now on.
  ReadRegStr $0 HKCU "${RUN_KEY}" "${ID}"
  ${If} $0 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${ID}" '"$INSTDIR\${PROGRAM}" --minimized'
  ${EndIf}
  ReadRegStr $0 HKCU "${RUN_ONCE_KEY}" "${ID}Restore"
  ${If} $0 != ""
    WriteRegStr HKCU "${RUN_ONCE_KEY}" "${ID}Restore" '"$INSTDIR\${PROGRAM}" --restore'
  ${EndIf}

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${PROGRAM}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Language" $LANGUAGE
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Rs Ecosystem"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

; ---- Uninstall ----
; Puts Windows back as it was. What could leave a gamepad unusable comes first and is checked; the
; program itself, which is needed for that, goes last.

; Runs the uninstaller that a driver registered in Windows.
!macro FindDriver view name
  SetRegView ${view}
  StrCpy $2 0
  ${Do}
    EnumRegKey $3 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall" $2
    ${If} $3 == ""
      ${Break}
    ${EndIf}
    IntOp $2 $2 + 1
    ReadRegStr $4 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\$3" "DisplayName"
    ${If} $4 != ""
      ${un.WordFind} "$4" "${name}" "E+1{" $5
      ${IfNot} ${Errors}
        ReadRegStr $1 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\$3" "UninstallString"
        ${If} $1 != ""
          ${Break}
        ${EndIf}
      ${EndIf}
      ClearErrors
    ${EndIf}
  ${Loop}
  SetRegView default
!macroend

; In: part of the name. Out: the command that uninstalls it, or empty.
Function un.FindDriver
  Exch $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  StrCpy $1 ""
  !insertmacro FindDriver 64 "$0"
  ${If} $1 == ""
    !insertmacro FindDriver 32 "$0"
  ${EndIf}
  StrCpy $0 $1
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; In: a command line. Waits for it. Windows asks for permission if the program needs it, which only
; works with the program and its arguments apart.
Function un.RunCommand
  Exch $0
  Push $1
  Push $2
  StrCpy $2 " "
  StrCpy $1 $0 1
  ${If} $1 == '"'
    StrCpy $2 '"'
    StrCpy $0 $0 "" 1
  ${EndIf}
  StrCpy $1 0
  ${Do}
    Push $3
    StrCpy $3 $0 1 $1
    ${If} $3 == ""
    ${OrIf} $3 == $2
      Pop $3
      ${Break}
    ${EndIf}
    Pop $3
    IntOp $1 $1 + 1
  ${Loop}
  StrCpy $2 $0 $1 ; the program
  IntOp $1 $1 + 1
  StrCpy $0 $0 "" $1 ; its arguments
  ExecShellWait "" "$2" "$0"
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Function un.onInit
  !insertmacro OnlyOne
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "Language"
  ${If} $0 == ""
    StrCpy $0 ${LANG_ENGLISH}
  ${EndIf}
  StrCpy $LANGUAGE $0
FunctionEnd

Function un.StartPage
  !insertmacro MUI_HEADER_TEXT "$(Uninstall) ${NAME}" "$(UnSubtitle)"
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 40u "$(UnText)"
  Pop $0
  ${NSD_CreateCheckbox} 0 42u 100% 12u "$(UnSettings)"
  Pop $Checkbox
  ${NSD_Check} $Checkbox

  Push "ViGEm"
  Call un.FindDriver
  Pop $VirtualPadCheckbox
  ${If} $VirtualPadCheckbox != ""
    ${NSD_CreateCheckbox} 0 56u 100% 12u "$(UnVirtualPad)"
    Pop $VirtualPadCheckbox
  ${EndIf}
  Push "HidHide"
  Call un.FindDriver
  Pop $HidHideCheckbox
  ${If} $HidHideCheckbox != ""
    ${NSD_CreateCheckbox} 0 70u 100% 12u "$(UnHidHide)"
    Pop $HidHideCheckbox
  ${EndIf}
  ${If} "$VirtualPadCheckbox$HidHideCheckbox" != ""
    ${NSD_CreateLabel} 0 92u 100% 40u "$(UnDrivers)"
    Pop $0
  ${EndIf}

  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(Uninstall)"
  nsDialogs::Show
FunctionEnd

Function un.StartPageLeave
  ${NSD_GetState} $Checkbox $RemoveSettings
  ${If} $VirtualPadCheckbox != ""
    ${NSD_GetState} $VirtualPadCheckbox $RemoveVirtualPad
  ${EndIf}
  ${If} $HidHideCheckbox != ""
    ${NSD_GetState} $HidHideCheckbox $RemoveHidHide
  ${EndIf}
FunctionEnd

; Sets $3 to 1 if this service exists and Windows is not about to remove it.
!macro FindHelper key
  ReadRegStr $0 HKLM "${key}" "ImagePath"
  ReadRegDWORD $1 HKLM "${key}" "DeleteFlag"
  ${If} $0 != ""
  ${AndIf} $1 != 1
    StrCpy $3 1
  ${EndIf}
!macroend

Section "Uninstall"
  SetOutPath "$TEMP" ; Windows does not remove a folder that a program works in
  ; Unplugs the virtual controllers and gives the real gamepads back.
  Call un.CloseApp

  ; After a crash a gamepad may still be hidden, and only the app can show it again. This also takes
  ; the app off HidHide's list.
  DetailPrint "$(UnGivingBack)"
  ${If} ${FileExists} "$INSTDIR\${PROGRAM}"
    show:
    ExecWait '"$INSTDIR\${PROGRAM}" --uninstall' $0
    ${If} $0 != 0
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(UnHidHideBusy)" /SD IDCANCEL IDRETRY show
      SetErrorLevel 2
      Abort "$(UnStoppedHidHide)"
    ${EndIf}

    ; The helper service, if the player allowed it. Removing it needs the same permission.
    helper:
    StrCpy $3 0
    !insertmacro FindHelper "${HELPER_KEY}"
    !insertmacro FindHelper "${OLD_HELPER_KEY}"
    ${If} $3 = 1
      ${If} $2 != "asked"
        StrCpy $2 "asked"
        DetailPrint "$(UnService)"
        ExecShellWait "runas" "$INSTDIR\${PROGRAM}" "--remove-helper" SW_HIDE
        Goto helper
      ${EndIf}
      StrCpy $2 ""
      MessageBox MB_ABORTRETRYIGNORE|MB_ICONEXCLAMATION "$(UnServiceStays)" /SD IDIGNORE IDRETRY helper IDIGNORE program
      SetErrorLevel 2
      Abort "$(UnStoppedService)"
    ${EndIf}
    program:
  ${EndIf}

  StrCpy $File "$INSTDIR\${PROGRAM}"
  Call un.WaitForFile
  Delete "$INSTDIR\${PROGRAM}"
  Delete "$INSTDIR\Licences.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR" ; only if empty
  RMDir /r "$TEMP\.net\${ID}"
  RMDir "$TEMP\.net" ; only if empty
  Delete "$DESKTOP\${NAME}.lnk"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "${ID}"
  DeleteRegValue HKCU "${RUN_ONCE_KEY}" "${ID}Restore"
  ; Made by Windows when it is switched on or off in the Task Manager.
  DeleteRegValue HKCU "${APPROVED_KEY}" "${ID}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"

  Delete "$APPDATA\${ID}\hidden-devices.json" ; nothing is hidden any more
  ${If} $RemoveSettings = ${BST_CHECKED}
    Delete "$APPDATA\${ID}\settings.json"
    Delete "$APPDATA\${ID}\settings.json.broken"
  ${EndIf}
  RMDir "$APPDATA\${ID}" ; only if empty

  ${If} $RemoveVirtualPad = ${BST_CHECKED}
    DetailPrint "$(UnOpening)"
    Push "ViGEm"
    Call un.FindDriver
    Call un.RunCommand
  ${EndIf}
  ${If} $RemoveHidHide = ${BST_CHECKED}
    DetailPrint "$(UnOpening)"
    Push "HidHide"
    Call un.FindDriver
    Call un.RunCommand
  ${EndIf}
SectionEnd
