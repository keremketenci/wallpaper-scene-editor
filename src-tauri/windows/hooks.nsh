; Both are downloaded into the program's folder later, so the uninstaller does not know them.
; An update must keep them.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    RMDir /r "$INSTDIR\Real-ESRGAN"
    RMDir /r "$INSTDIR\Motion Models"
    RMDir "$INSTDIR"
  ${EndIf}
!macroend
