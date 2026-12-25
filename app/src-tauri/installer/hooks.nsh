; Vang closes itself properly (apps playing in 7.1 go back to the headphones first) before its files are replaced or removed.
!macro CloseVang
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    DetailPrint "Closing Vang"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
    Sleep 1200
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro CloseVang
  SetDetailsPrint textonly
!macroend

; Uninstalling undoes every change Vang made with administrator rights; that needs the permission prompt once more.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro CloseVang
    SetRegView 64
    ClearErrors
    EnumRegValue $0 HKLM "SOFTWARE\Vang" 0
    ${IfNot} ${Errors}
      DetailPrint "Giving your devices their own sound back"
      ExecShellWait "runas" "$INSTDIR\vang-helper.exe" "cleanup 1" SW_HIDE
    ${EndIf}
    SetRegView lastused
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    RMDir /r "$INSTDIR\download"
    RMDir "$INSTDIR"
    ${If} $DeleteAppDataCheckboxState = 1
      RMDir /r "$APPDATA\Vang"
    ${EndIf}
  ${EndIf}
!macroend
