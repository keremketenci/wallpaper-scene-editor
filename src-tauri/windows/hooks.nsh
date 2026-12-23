; Real-ESRGAN is downloaded into the program's folder later, so the uninstaller does not know it.
; An update must keep it.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    RMDir /r "$INSTDIR\Real-ESRGAN"
    RMDir "$INSTDIR"
  ${EndIf}
!macroend
