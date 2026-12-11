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

!macro NSIS_HOOK_PREINSTALL
  !insertmacro ISENSEI_STOP_SIDECAR
  ${If} $INSTDIR != ""
  ${AndIf} ${FileExists} "$INSTDIR\sidecar-runtime\*.*"
    RMDir /r "$INSTDIR\sidecar-runtime"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro ISENSEI_STOP_SIDECAR
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $INSTDIR != ""
    RMDir /r "$INSTDIR\sidecar-runtime"
    RMDir "$INSTDIR"
  ${EndIf}
  ; "Delete app data" also removes the models file the settings screen wrote.
  ; API keys stay in Windows Credential Manager (see docs/installing.md).
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\iSensei"
  ${EndIf}
!macroend
