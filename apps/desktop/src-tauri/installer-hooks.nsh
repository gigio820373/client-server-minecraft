; Tauri's installer only looks for the window's program. The engine and the
; supervisors of the running servers are programs too, and Windows does not
; let anybody overwrite a program that is running, though it can be renamed.

!macro CAIRN_RETIRE NAME
  ${If} ${FileExists} "$INSTDIR\${NAME}.exe"
    ClearErrors
    Delete "$INSTDIR\${NAME}.exe"
    ${If} ${Errors}
      ; Still in use: it goes on under another name until its server stops.
      System::Call 'kernel32::GetTickCount() i .R9'
      Rename "$INSTDIR\${NAME}.exe" "$INSTDIR\${NAME}.$R9.old"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Asked before anything goes: whoever cancels keeps a working Cairn.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  ; What earlier updates left; whatever is still in use stays.
  Delete "$INSTDIR\*.old"
  ${If} ${FileExists} "$INSTDIR\cairn.exe"
    ; The servers keep running: the new engine finds them again.
    nsExec::Exec '"$INSTDIR\cairn.exe" daemon stop --detach'
    Pop $R8
    Sleep 1000
  ${EndIf}
  !insertmacro CAIRN_RETIRE "cairnd"
  !insertmacro CAIRN_RETIRE "cairn-shim"
  !insertmacro CAIRN_RETIRE "cairn"
  ClearErrors
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} ${FileExists} "$INSTDIR\cairn.exe"
    ; Without Cairn nobody could stop the servers: they save and close now.
    DetailPrint "Fermo i server e salvo i mondi..."
    nsExec::Exec '"$INSTDIR\cairn.exe" daemon stop'
    Pop $R8
    ${If} $R8 == 0
      StrCpy $R7 0
      ${Do}
        Sleep 500
        nsExec::Exec '"$INSTDIR\cairn.exe" daemon info'
        Pop $R8
        IntOp $R7 $R7 + 1
        ${If} $R7 >= 240
          ${Break}
        ${EndIf}
      ${LoopUntil} $R8 != 0
    ${EndIf}
    Sleep 500
  ${EndIf}
  Delete "$INSTDIR\*.old"
!macroend
