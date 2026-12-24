!macro NSIS_HOOK_POSTINSTALL
  IfFileExists "$PROGRAMFILES32\WinFsp\bin\winfsp-x64.dll" winfsp_done
  IfFileExists "$PROGRAMFILES64\WinFsp\bin\winfsp-x64.dll" winfsp_done
  IfFileExists "$INSTDIR\resources\winfsp.msi" 0 winfsp_done
    DetailPrint "Memasang driver WinFsp..."
    ExecWait '"$SYSDIR\msiexec.exe" /i "$INSTDIR\resources\winfsp.msi" /qn /norestart'
  winfsp_done:
!macroend
