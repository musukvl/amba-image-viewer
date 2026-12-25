; Register choices only. Never replace the default program for a file or folder.
!define AMBA_CLASSES "Software\Classes"
!define AMBA_APP "${AMBA_CLASSES}\Applications\${APP_EXECUTABLE_FILENAME}"
!define AMBA_PROGID "Amba.ImageViewer"
!define AMBA_EXE "$INSTDIR\${APP_EXECUTABLE_FILENAME}"

!macro ambaExtension ext
  WriteRegStr SHCTX "${AMBA_APP}\SupportedTypes" ".${ext}" ""
  WriteRegStr SHCTX "${AMBA_CLASSES}\.${ext}\OpenWithProgids" "${AMBA_PROGID}" ""
!macroend

!macro ambaFolder key target
  WriteRegStr SHCTX "${AMBA_CLASSES}\${key}\shell\Amba" "" "Open with &Amba"
  WriteRegStr SHCTX "${AMBA_CLASSES}\${key}\shell\Amba" "Icon" '"${AMBA_EXE}",0'
  ; The final dot also keeps a drive root's trailing slash away from the quote.
  WriteRegStr SHCTX "${AMBA_CLASSES}\${key}\shell\Amba\command" "" '"${AMBA_EXE}" -- "${target}\."'
!macroend

!macro customInstall
  WriteRegStr SHCTX "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXECUTABLE_FILENAME}" "" "${AMBA_EXE}"
  WriteRegStr SHCTX "${AMBA_APP}" "FriendlyAppName" "Amba"
  WriteRegStr SHCTX "${AMBA_APP}\shell\open\command" "" '"${AMBA_EXE}" -- "%1"'
  WriteRegStr SHCTX "${AMBA_CLASSES}\${AMBA_PROGID}" "" "Amba"
  WriteRegStr SHCTX "${AMBA_CLASSES}\${AMBA_PROGID}\shell\open\command" "" '"${AMBA_EXE}" -- "%1"'
  !insertmacro ambaExtension jpg
  !insertmacro ambaExtension jpeg
  !insertmacro ambaExtension arw
  !insertmacro ambaExtension xmp
  !insertmacro ambaFolder Directory "%1"
  !insertmacro ambaFolder "Directory\Background" "%V"
  !insertmacro ambaFolder Drive "%1"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro customUnInstall
  DeleteRegKey SHCTX "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXECUTABLE_FILENAME}"
  DeleteRegKey SHCTX "${AMBA_APP}"
  DeleteRegKey SHCTX "${AMBA_CLASSES}\${AMBA_PROGID}"
  DeleteRegValue SHCTX "${AMBA_CLASSES}\.jpg\OpenWithProgids" "${AMBA_PROGID}"
  DeleteRegValue SHCTX "${AMBA_CLASSES}\.jpeg\OpenWithProgids" "${AMBA_PROGID}"
  DeleteRegValue SHCTX "${AMBA_CLASSES}\.arw\OpenWithProgids" "${AMBA_PROGID}"
  DeleteRegValue SHCTX "${AMBA_CLASSES}\.xmp\OpenWithProgids" "${AMBA_PROGID}"
  DeleteRegKey SHCTX "${AMBA_CLASSES}\Directory\shell\Amba"
  DeleteRegKey SHCTX "${AMBA_CLASSES}\Directory\Background\shell\Amba"
  DeleteRegKey SHCTX "${AMBA_CLASSES}\Drive\shell\Amba"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
