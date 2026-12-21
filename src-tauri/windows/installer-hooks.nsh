; iSensei hooks for the Tauri NSIS installer (bundle.windows.nsis.installerHooks).
;
; The sidecar is a one-folder build: isensei-sidecar.exe next to the app, and its
; Python runtime in "sidecar-runtime\". A reinstall or upgrade must replace that
; folder whole, so files from an older build never linger beside the new ones.

!macro ISENSEI_STOP_SIDECAR
  ; It exits by itself when the app closes; this covers one left running.
  nsExec::Exec 'taskkill /F /IM isensei-sidecar.exe'
  Pop $0
  Sleep 300
!macroend

!macro ISENSEI_DELETE_KEY TARGET
  ; Missing entries are fine: cmdkey just reports it can't find them.
  nsExec::Exec 'cmdkey /delete:${TARGET}'
  Pop $0
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro ISENSEI_STOP_SIDECAR
  ${If} $INSTDIR != ""
  ${AndIf} ${FileExists} "$INSTDIR\sidecar-runtime\*.*"
    RMDir /r "$INSTDIR\sidecar-runtime"
  ${EndIf}
!macroend

; Windows keeps an icon per exe path in its icon cache, so an upgrade that
; changes the app icon still shows the old one on the taskbar, desktop and Start
; menu. Rewrite the shortcuts that exist (a new .lnk file makes the Start menu
; read its icon again) and tell the shell that these items changed.
; Own names: the Tauri template already defines some SHCNE_* values.
!define ISENSEI_SHCNE_UPDATEITEM 0x00002000
!define ISENSEI_SHCNE_ASSOCCHANGED 0x08000000
!define ISENSEI_SHCNF_IDLIST_FLUSH 0x1000
!define ISENSEI_SHCNF_PATHW_FLUSH 0x1005

!macro ISENSEI_REFRESH_SHORTCUT LNK
  ${If} ${FileExists} "${LNK}"
    Delete "${LNK}"
    CreateShortcut "${LNK}" "$INSTDIR\${MAINBINARYNAME}.exe" "" "$INSTDIR\${MAINBINARYNAME}.exe" 0
    !insertmacro SetLnkAppUserModelId "${LNK}"
    System::Call 'shell32::SHChangeNotify(i ${ISENSEI_SHCNE_UPDATEITEM}, i ${ISENSEI_SHCNF_PATHW_FLUSH}, w "${LNK}", p 0)'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro ISENSEI_REFRESH_SHORTCUT "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
  !insertmacro ISENSEI_REFRESH_SHORTCUT "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  !insertmacro ISENSEI_REFRESH_SHORTCUT "$DESKTOP\${PRODUCTNAME}.lnk"
  ; A taskbar pin is a shortcut too, but Windows owns it: only tell the shell.
  System::Call 'shell32::SHChangeNotify(i ${ISENSEI_SHCNE_UPDATEITEM}, i ${ISENSEI_SHCNF_PATHW_FLUSH}, w "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\${PRODUCTNAME}.lnk", p 0)'
  System::Call 'shell32::SHChangeNotify(i ${ISENSEI_SHCNE_UPDATEITEM}, i ${ISENSEI_SHCNF_PATHW_FLUSH}, w "$INSTDIR\${MAINBINARYNAME}.exe", p 0)'
  System::Call 'shell32::SHChangeNotify(i ${ISENSEI_SHCNE_ASSOCCHANGED}, i ${ISENSEI_SHCNF_IDLIST_FLUSH}, p 0, p 0)'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro ISENSEI_STOP_SIDECAR
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $INSTDIR != ""
    RMDir /r "$INSTDIR\sidecar-runtime"
    RMDir "$INSTDIR"
  ${EndIf}
  ; "Delete app data" also removes the models and voice files the settings screen wrote and
  ; the API keys in Windows Credential Manager. The sidecar stores keys with the
  ; keyring library: the first under target "iSensei", the rest as "<name>@iSensei".
  ; A plain uninstall (or an upgrade) keeps both, so a reinstall finds them.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\iSensei"
    !insertmacro ISENSEI_DELETE_KEY "iSensei"
    !insertmacro ISENSEI_DELETE_KEY "anthropic@iSensei"
    !insertmacro ISENSEI_DELETE_KEY "gemini@iSensei"
    !insertmacro ISENSEI_DELETE_KEY "openai@iSensei"
    !insertmacro ISENSEI_DELETE_KEY "hcompany@iSensei"
    !insertmacro ISENSEI_DELETE_KEY "azure-speech@iSensei"
    !insertmacro ISENSEI_DELETE_KEY "elevenlabs@iSensei"
  ${EndIf}
!macroend
