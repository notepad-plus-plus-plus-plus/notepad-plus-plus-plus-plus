; NotepadRust installer interface (packaging/windows/installer-ui.nsh).
;
; The custom installer surface: a theme-aware, DPI-aware page set on
; NSIS's MUI2 framework with native controls. Every page shares one
; composition: a dark brand rail on the left (logo, accent rule,
; wordmark, tagline, version) and a content column on the right with a
; heading, a status line, page-specific controls, and a footer whose
; primary and secondary actions sit on a divider line, bottom-right.
; The primary action and the progress bar drop their comctl theme
; (SetWindowTheme null) so the product's palette drives them; every
; other control is painted with SetCtlColors. Geometry is authored in
; 96-DPI pixels and scaled once per session.
;
; Helpers pass parameters through the NotepadP* variables (NSIS has
; no locals); the generated call-site macros keep the pages readable.
; The same source generates the installer's and the uninstaller's
; shared helpers.

!ifndef NOTEPAD_INSTALLER_UI_NSH
!define NOTEPAD_INSTALLER_UI_NSH

!include nsDialogs.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include WordFunc.nsh
!include x64.nsh
!include WinMessages.nsh

; ---------------------------------------------------------------------------
; Shared state
; ---------------------------------------------------------------------------

Var NotepadDpi             ; the window's DPI (>= 96)
Var NotepadDark            ; 1 when the system's app theme is dark

Var NotepadHFontTitle      ; 24pt w600
Var NotepadHFontBody       ; 14pt w400
Var NotepadHFontSmall      ; 12pt w400
Var NotepadHFontSmallBold  ; 12pt w600

; Helper parameter variables (NSIS has no locals).
Var NotepadPX
Var NotepadPY
Var NotepadPW
Var NotepadPH
Var NotepadPSize
Var NotepadPText
Var NotepadPFont
Var NotepadPInk
Var NotepadPChecked
Var NotepadPWeight ; the font weight a constructor uses, in $NotepadPX units

; Page handles.
Var NotepadLogo            ; the logo STATIC handle (on the rail)
Var NotepadRailPanel       ; the rail's background STATIC handle
Var NotepadRailRule        ; the rail's accent rule STATIC handle
Var NotepadRailWord        ; the rail's wordmark STATIC handle
Var NotepadRailTag         ; the rail's tagline STATIC handle
Var NotepadRailVer         ; the rail's version STATIC handle
Var NotepadDialog          ; the page's nsDialogs container handle
Var NotepadTitle           ; the heading STATIC handle
Var NotepadBody            ; a body/status STATIC handle
Var NotepadStatus          ; the group-label STATIC handle
Var NotepadLocation        ; the install-location read-only EDIT handle
Var NotepadChange          ; the Change... BUTTON handle
Var NotepadNote            ; the non-Program-Files note STATIC handle
Var NotepadDivider         ; the footer divider STATIC handle
Var NotepadAction          ; the primary action BUTTON handle
Var NotepadLink            ; the secondary action BUTTON handle
Var NotepadCheckbox        ; a checkbox handle

Var NotepadPassive         ; /P: progress only, no prompts
Var NotepadUpdate          ; /UPDATE: the in-app updater launched us
Var NotepadNoShortcuts     ; /NS: no Start Menu shortcut
Var NotepadRelaunch        ; /R: relaunch the app after installing
Var NotepadRelaunchArgs    ; /ARGS value forwarded to the relaunched app
Var NotepadLaunchApp       ; the finish page's launch choice
Var NotepadDesktopShortcut ; the finish page's desktop-shortcut choice
Var NotepadDeleteData      ; the uninstall confirm page's data choice
Var NotepadOldVersion      ; the installed DisplayVersion, if any
Var NotepadCompare         ; the installed version's relation to this build

; ---------------------------------------------------------------------------
; Strings
; ---------------------------------------------------------------------------

; This file is included before !insertmacro MUI_LANGUAGE populates the
; language table, so the ${LANG_ENGLISH} token cannot resolve yet and
; every LangString would warn 7025 on its way to the same 1033 default.
; Declaring the id here — the same number the toolkit's language table
; maps English to — keeps the strings resolvable at declaration time.
!ifndef LANG_ENGLISH
  !define LANG_ENGLISH 1033
!endif

LangString NotepadTagline ${LANG_ENGLISH} "A fast, focused text editor for Windows"
LangString NotepadHeadFresh ${LANG_ENGLISH} "Ready to install"
LangString NotepadHeadUpgrade ${LANG_ENGLISH} "Ready to upgrade"
LangString NotepadHeadReinstall ${LANG_ENGLISH} "Ready to reinstall"
LangString NotepadHeadDowngrade ${LANG_ENGLISH} "Downgrade not supported"
LangString NotepadStatusFresh ${LANG_ENGLISH} "Notepad ${DISPLAYVERSION} will be installed on this PC."
LangString NotepadStatusUpgrade ${LANG_ENGLISH} "Notepad ${DISPLAYVERSION} replaces the installed version ($NotepadOldVersion). Your settings and documents are kept."
LangString NotepadStatusReinstall ${LANG_ENGLISH} "Notepad ${DISPLAYVERSION} is already installed. Reinstalling repairs the program files. Your settings and documents are kept."
LangString NotepadStatusDowngrade ${LANG_ENGLISH} "Version $NotepadOldVersion is already installed. Downgrading is not supported; uninstall the current version first."
LangString NotepadInstall ${LANG_ENGLISH} "Install"
LangString NotepadUpgrade ${LANG_ENGLISH} "Upgrade"
LangString NotepadReinstall ${LANG_ENGLISH} "Reinstall"
LangString NotepadChange ${LANG_ENGLISH} "Change..."
LangString NotepadLocationGroup ${LANG_ENGLISH} "Installation location"
LangString NotepadProgramFilesNote ${LANG_ENGLISH} "Installing outside Program Files leaves the folder writable by every process on this PC."
LangString NotepadInstalling ${LANG_ENGLISH} "Installing Notepad..."
LangString NotepadUpgrading ${LANG_ENGLISH} "Upgrading Notepad..."
LangString NotepadInstalledTitle ${LANG_ENGLISH} "Notepad is installed"
LangString NotepadInstalledBody ${LANG_ENGLISH} "Version ${DISPLAYVERSION} is ready to use."
LangString NotepadDesktopShortcut ${LANG_ENGLISH} "Create a desktop shortcut"
LangString NotepadLaunch ${LANG_ENGLISH} "Launch Notepad"
LangString NotepadClose ${LANG_ENGLISH} "Close"
LangString NotepadWrongArch ${LANG_ENGLISH} "This installer is for 64-bit Windows. Please download the build that matches your PC."
LangString NotepadAppRunning ${LANG_ENGLISH} "Notepad is currently running. Click OK to close it and continue, or Cancel to stop."
LangString NotepadDowngradeSilent ${LANG_ENGLISH} "Downgrading is not supported. To install an older version, uninstall the current version first."
LangString NotepadFailed ${LANG_ENGLISH} "The installation failed (error code $R9). The existing installation was left untouched."
LangString NotepadUninstallTitle ${LANG_ENGLISH} "Uninstall Notepad"
LangString NotepadUninstallBody ${LANG_ENGLISH} "Notepad $NotepadOldVersion will be removed from this PC."
LangString NotepadUninstallData ${LANG_ENGLISH} "Also delete settings, sessions and backups"
LangString NotepadUninstall ${LANG_ENGLISH} "Uninstall"
LangString NotepadCancel ${LANG_ENGLISH} "Cancel"
LangString NotepadUninstalling ${LANG_ENGLISH} "Uninstalling Notepad..."
LangString NotepadUninstalledTitle ${LANG_ENGLISH} "Notepad is uninstalled"
LangString NotepadUninstalledBody ${LANG_ENGLISH} "Notepad was removed from this PC."

; ---------------------------------------------------------------------------
; The theme's literal colors (SetCtlColors takes literals).
; ---------------------------------------------------------------------------
;
; Content surface:
;   Light: bg ECEEF3, ink 1B1C22, ink2 5B5F6D, accent 2F6FED,
;          accent pressed 2254AD, track D5D9E2, field FFFFFF.
;   Dark:  bg 1C1D24, ink F1F2F6, ink2 A9ADBB, accent 4CC2FF,
;          accent pressed 3AA5DB, track 33353F, field 26272E.
; The brand rail is the same deep navy under both themes; its text is
; white over rail-muted gray, and its rule takes the theme's accent.

; Ink colors for text controls: $1 ink, $2 ink2, $3 accent.
!macro NotepadBgColors VAR_INK VAR_INK2 VAR_ACC
  ${If} $NotepadDark == "1"
    StrCpy ${VAR_INK} 0x00F1F2F6
    StrCpy ${VAR_INK2} 0x00A9ADBB
    StrCpy ${VAR_ACC} 0x004CC2FF
  ${Else}
    StrCpy ${VAR_INK} 0x001B1C22
    StrCpy ${VAR_INK2} 0x005B5F6D
    StrCpy ${VAR_ACC} 0x002F6FED
  ${EndIf}
!macroend

; The rail's fixed palette (theme-independent).
!define NOTEPAD_RAIL_BG    0x0015202F
!define NOTEPAD_RAIL_INK   0x00F1F2F6
!define NOTEPAD_RAIL_MUTED 0x00A9ADBB

; ---------------------------------------------------------------------------
; Shared helpers, generated once for the installer and once for the
; uninstaller (${PREFIX} is "" or "un.").
; ---------------------------------------------------------------------------

!macro NotepadSharedFunctions PREFIX

  ; Resolves the palette and the fonts from the system's app theme.
  Function ${PREFIX}NotepadLoadTheme
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" "AppsUseLightTheme"
    ${If} $0 == "0"
      StrCpy $NotepadDark 1
    ${Else}
      StrCpy $NotepadDark 0
    ${EndIf}

    ; The session's DPI from the installer window's device context.
    System::Call "user32::GetDC(i $HWNDPARENT) p .r0"
    System::Call "gdi32::GetDeviceCaps(p r0, i 88) p .r1" ; LOGPIXELSX
    System::Call "user32::ReleaseDC(i $HWNDPARENT, p r0) i ."
    StrCpy $NotepadDpi $1

    StrCpy $NotepadPX 24
    StrCpy $NotepadPWeight 600
    Call ${PREFIX}NotepadCreateTitleFont
    Pop $NotepadHFontTitle
    StrCpy $NotepadPX 14
    StrCpy $NotepadPWeight 400
    Call ${PREFIX}NotepadCreateBodyFont
    Pop $NotepadHFontBody
    StrCpy $NotepadPX 12
    StrCpy $NotepadPWeight 400
    Call ${PREFIX}NotepadCreateSmallFont
    Pop $NotepadHFontSmall
    StrCpy $NotepadPX 12
    StrCpy $NotepadPWeight 600
    Call ${PREFIX}NotepadCreateSmallBoldFont
    Pop $NotepadHFontSmallBold
  FunctionEnd

  ; Font constructors: the weight is a literal per constructor, the
  ; point size rides in $NotepadPX.
  Function ${PREFIX}NotepadCreateTitleFont
    StrCpy $NotepadPWeight 600
    Call ${PREFIX}NotepadCreateFont
  FunctionEnd
  Function ${PREFIX}NotepadCreateBodyFont
    StrCpy $NotepadPWeight 400
    Call ${PREFIX}NotepadCreateFont
  FunctionEnd
  Function ${PREFIX}NotepadCreateSmallFont
    StrCpy $NotepadPWeight 400
    Call ${PREFIX}NotepadCreateFont
  FunctionEnd
  Function ${PREFIX}NotepadCreateSmallBoldFont
    StrCpy $NotepadPWeight 600
    Call ${PREFIX}NotepadCreateFont
  FunctionEnd

  ; $NotepadPX (point size) and $NotepadPWeight in, HFONT out on the
  ; stack. The face is Segoe UI with ClearType quality. The handle
  ; rides in $2; Exch returns it on the stack and restores $2.
  Function ${PREFIX}NotepadCreateFont
    Push $2
    System::Call "kernel32::MulDiv(i $NotepadPX, i $NotepadDpi, i 96) i .r0"
    IntOp $0 $0 * -1
    System::Call 'gdi32::CreateFontW(i r0, i 0, i 0, i 0, i $NotepadPWeight, i 0, i 0, i 0, i 0, i 0, i 0, i 5, i 0, t "Segoe UI") p .r2'
    Exch $2
  FunctionEnd

  ; Applies the theme to the window frame: an immersive dark caption
  ; on dark systems (the attribute calls fail harmlessly on older
  ; Windows versions).
  Function ${PREFIX}NotepadApplyWindowTheme
    ${If} $NotepadDark == "1"
      StrCpy $0 1
      System::Call "dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i r0, i 4) i ."
      StrCpy $0 0x001C1D24
      System::Call "dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i r0, i 4) i ."
    ${EndIf}
  FunctionEnd

  ; Hides the MUI2 header, branding and navigation controls. Called on
  ; every page show, because NSIS re-shows them between pages. Control
  ; 1 (Next) stays alive as the dialog's default button so Enter runs
  ; the page's Leave validation; it is invisible.
  Function ${PREFIX}NotepadHideFramework
    GetDlgItem $0 $HWNDPARENT 1028
    ShowWindow $0 ${SW_HIDE}
    GetDlgItem $0 $HWNDPARENT 1037
    ShowWindow $0 ${SW_HIDE}
    GetDlgItem $0 $HWNDPARENT 1038
    ShowWindow $0 ${SW_HIDE}
    GetDlgItem $0 $HWNDPARENT 1039
    ShowWindow $0 ${SW_HIDE}
    GetDlgItem $0 $HWNDPARENT 1256
    ShowWindow $0 ${SW_HIDE}
    GetDlgItem $0 $HWNDPARENT 2 ; Cancel
    ShowWindow $0 ${SW_HIDE}
    GetDlgItem $0 $HWNDPARENT 3 ; Back
    ShowWindow $0 ${SW_HIDE}
    ; The header's white background rect and friends are zero-sized as
    ; well as hidden: NSIS re-shows them between pages, and a re-shown
    ; SS_WHITERECT painted a blank band over the rail in the release
    ; screenshots.
    GetDlgItem $0 $HWNDPARENT 1037
    System::Call "user32::SetWindowPos(p $0, i 0, i 0, i 0, i 0, i 0, i 0x34) i ."
    GetDlgItem $0 $HWNDPARENT 1038
    System::Call "user32::SetWindowPos(p $0, i 0, i 0, i 0, i 0, i 0, i 0x34) i ."
    GetDlgItem $0 $HWNDPARENT 1039
    System::Call "user32::SetWindowPos(p $0, i 0, i 0, i 0, i 0, i 0, i 0x34) i ."
    GetDlgItem $0 $HWNDPARENT 1256
    System::Call "user32::SetWindowPos(p $0, i 0, i 0, i 0, i 0, i 0, i 0x34) i ."
    GetDlgItem $0 $HWNDPARENT 1 ; Next (kept for Enter; hidden)
    ShowWindow $0 ${SW_HIDE}
    GetDlgItem $0 $HWNDPARENT 1018
    ${If} $NotepadDark == "1"
      SetCtlColors $0 0x00F1F2F6 0x001C1D24
    ${Else}
      SetCtlColors $0 0x001B1C22 0x00ECEEF3
    ${EndIf}
  FunctionEnd

  ; Sizes the outer window to the authored client geometry, centers it
  ; on the monitor.
  Function ${PREFIX}NotepadSizeWindow
    Push 560
    Call ${PREFIX}NotepadScale
    Pop $0
    Push 400
    Call ${PREFIX}NotepadScale
    Pop $1

    ; The frame's delta between the window rect and the client rect.
    ; The rect's members land in fresh registers: the window rect's
    ; bottom writes to $6 (its client-rect value is already consumed),
    ; never to $1, which carries the scaled target height on its way to
    ; SetWindowPos — a clobbered $1 here is what once sized the window
    ; from the frame's own bottom coordinate and left hundreds of blank
    ; pixels under the footer.
    System::Alloc 16
    Pop $2
    System::Call "user32::GetClientRect(i $HWNDPARENT, p r2) i ."
    System::Call "*$2(i .r3, i .r4, i .r5, i .r6)"
    IntOp $3 $5 - $3 ; current client width
    IntOp $4 $6 - $4 ; current client height
    System::Call "user32::GetWindowRect(i $HWNDPARENT, p r2) i ."
    System::Call "*$2(i .r7, i .r8, i .r9, i .r6)"
    System::Free $2
    IntOp $7 $9 - $7 ; window width
    IntOp $8 $6 - $8 ; window height
    IntOp $7 $7 - $3 ; frame x delta
    IntOp $8 $8 - $4 ; frame y delta
    IntOp $0 $0 + $7
    IntOp $1 $1 + $8

    System::Call "user32::GetSystemMetrics(i 0) i .r2" ; SM_CXSCREEN
    System::Call "user32::GetSystemMetrics(i 1) i .r3" ; SM_CYSCREEN
    IntOp $2 $2 - $0
    IntOp $2 $2 / 2
    IntOp $3 $3 - $1
    IntOp $3 $3 / 2
    System::Call "user32::SetWindowPos(p $HWNDPARENT, i 0, i r2, i r3, i r0, i r1, i 0x250) i ."
  FunctionEnd

  ; Stack: <96-DPI units> → the scaled value. Net zero: two Exch ops
  ; exchange the parameter for the result and restore $0. MulDiv is a
  ; kernel32 export; user32 has no MulDiv (the System plugin would
  ; push "error" and corrupt the stack on every call).
  Function ${PREFIX}NotepadScale
    Exch $0
    System::Call "kernel32::MulDiv(i r0, i $NotepadDpi, i 96) i .r0"
    Exch $0
  FunctionEnd

  ; $NotepadPX/PY/PW/PH in and the control handle on the stack: moves
  ; the control to the scaled position and size. The handle is consumed
  ; (nothing pushed back).
  Function ${PREFIX}NotepadMoveControl
    Exch $0 ; the control handle
    Push $1
    Push $2
    Push $3
    Push $4
    Push $NotepadPX
    Call ${PREFIX}NotepadScale
    Pop $1
    Push $NotepadPY
    Call ${PREFIX}NotepadScale
    Pop $2
    Push $NotepadPW
    Call ${PREFIX}NotepadScale
    Pop $3
    Push $NotepadPH
    Call ${PREFIX}NotepadScale
    Pop $4
    System::Call "user32::SetWindowPos(p $0, i 0, i r1, i r2, i r3, i r4, i 0x250) i ."
    Pop $4
    Pop $3
    Pop $2
    Pop $1
    Pop $0
  FunctionEnd

  ; $NotepadPX/PY/PSize in, the logo STATIC handle out on the stack.
  ; The icon comes from the installer executable's first icon group;
  ; a miss falls back to the shell's associated icon for this file.
  ; The control constructors position themselves: nsDialogs creates
  ; controls in dialog units on the 1018 rect, but the geometry is
  ; authored in 96-DPI client pixels, so every constructor re-places
  ; its control with NotepadMoveControl immediately after creation.
  Function ${PREFIX}NotepadCreateLogo
    Push $1
    Push $2
    Push $3
    ${NSD_CreateIcon} $NotepadPX $NotepadPY $NotepadPSize $NotepadPSize ""
    Pop $NotepadLogo
    System::Call "kernel32::GetModuleHandleW(i 0) p .r2"
    ; The icon group's best frame, scaled down by the system: LoadImage
    ; alone hands back the 32-pixel frame stretched to the rail's size.
    System::Call "comctl32::LoadIconWithScaleDown(p r2, i 1, i $NotepadPSize, i $NotepadPSize, *p .r3) i ."
    IntCmp $3 0 0 _notepad_logo_ready _notepad_logo_ready
    System::Call "user32::LoadImageW(p r2, i 1, i 1, i $NotepadPSize, i $NotepadPSize, i 0) p .r3" ; IMAGE_ICON, resource 1
    IntCmp $3 0 0 _notepad_logo_ready _notepad_logo_ready
    System::Alloc 352 ; SHFILEINFOW
    Pop $1
    System::Call "shell32::SHGetFileInfoW(t '$EXEPATH', i 0, p r1, i 352, i 0x100) i ." ; SHGFI_ICON
    System::Call "*$1(p .r3)"
    System::Free $1
_notepad_logo_ready:
    SendMessage $NotepadLogo 0x0170 $3 0 ; STM_SETICON
    Pop $3
    Pop $2
    Pop $1
    Push $NotepadLogo
    Push $NotepadLogo
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; $NotepadPX/PY/PW/PH/PText/PFont/PInk in (1 ink, 2 ink2, 3 accent,
  ; 4 rail ink, 5 rail muted), the control handle out on the stack.
  ; The result rides in $3 so the saved registers survive.
  Function ${PREFIX}NotepadCreateText
    Push $0
    Push $1
    Push $2
    ${NSD_CreateLabel} $NotepadPX $NotepadPY $NotepadPW $NotepadPH "$NotepadPText"
    Pop $3
    SendMessage $3 ${WM_SETFONT} $NotepadPFont 1
    !insertmacro NotepadBgColors $0 $1 $2
    ${If} $NotepadPInk == 3
      StrCpy $0 $2
    ${ElseIf} $NotepadPInk == 2
      StrCpy $0 $1
    ${EndIf}
    ${If} $NotepadPInk == 4
      SetCtlColors $3 "${NOTEPAD_RAIL_INK}" "${NOTEPAD_RAIL_BG}"
    ${ElseIf} $NotepadPInk == 5
      SetCtlColors $3 "${NOTEPAD_RAIL_MUTED}" "${NOTEPAD_RAIL_BG}"
    ${ElseIf} $NotepadDark == "1"
      SetCtlColors $3 "$0" 0x001C1D24
    ${Else}
      SetCtlColors $3 "$0" 0x00ECEEF3
    ${EndIf}
    Pop $2
    Pop $1
    Pop $0
    Push $3
    Push $3
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; $NotepadPX/PY/PW/PH/PText in, the BUTTON handle out on the stack.
  ; The page's primary action keeps the system's own push button - the
  ; themed face is the one surface every Windows version draws well -
  ; and carries BS_DEFPUSHBUTTON, so the platform gives it the
  ; default-button treatment (accent border, Enter) for free. Custom
  ; face fills are not used: a recolored classic button renders as a
  ; Windows 95 bevel on some desktops, which the release screenshots
  ; caught.
  Function ${PREFIX}NotepadCreateActionButton
    Push $0
    nsDialogs::CreateControl BUTTON ${BS_PUSHBUTTON}|${BS_DEFPUSHBUTTON}|${WS_TABSTOP}|${WS_CHILD}|${WS_VISIBLE} 0 $NotepadPX $NotepadPY $NotepadPW $NotepadPH "$NotepadPText"
    Pop $NotepadAction
    SendMessage $NotepadAction ${WM_SETFONT} $NotepadHFontBody 1
    Pop $0
    Push $NotepadAction
    Push $NotepadAction
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; $NotepadPX/PY/PW/PH/PText in, the BUTTON handle out on the stack.
  ; The secondary action: the system's own push button next to the
  ; default-styled primary, our body font on the label.
  Function ${PREFIX}NotepadCreateSecondaryButton
    Push $0
    nsDialogs::CreateControl BUTTON ${BS_PUSHBUTTON}|${WS_TABSTOP}|${WS_CHILD}|${WS_VISIBLE} 0 $NotepadPX $NotepadPY $NotepadPW $NotepadPH "$NotepadPText"
    Pop $NotepadAction
    SendMessage $NotepadAction ${WM_SETFONT} $NotepadHFontBody 1
    Pop $0
    Push $NotepadAction
    Push $NotepadAction
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; $NotepadPX/PY/PW/PH/PText in, the read-only EDIT handle out on the
  ; stack. The install-location field: a real edit control so the path
  ; reads as a field, with the field palette on both themes.
  Function ${PREFIX}NotepadCreatePathField
    Push $0
    ${NSD_CreateText} $NotepadPX $NotepadPY $NotepadPW $NotepadPH "$NotepadPText"
    Pop $NotepadLocation
    SendMessage $NotepadLocation 0x00CF 1 0 ; EM_SETREADONLY
    SendMessage $NotepadLocation ${WM_SETFONT} $NotepadHFontBody 1
    ${If} $NotepadDark == "1"
      SetCtlColors $NotepadLocation 0x00F1F2F6 0x00262732
    ${Else}
      SetCtlColors $NotepadLocation 0x001B1C22 0x00FFFFFF
    ${EndIf}
    Pop $0
    Push $NotepadLocation
    Push $NotepadLocation
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; $NotepadPX/PY/PW/PText/PChecked in (1 checked), the checkbox
  ; handle out on the stack. The box drops its theme so the palette
  ; drives the text; the box itself draws natively.
  Function ${PREFIX}NotepadCreateCheckbox
    Push $0
    ${NSD_CreateCheckbox} $NotepadPX $NotepadPY $NotepadPW 12 "$NotepadPText"
    Pop $NotepadCheckbox
    System::Call "uxtheme::SetWindowTheme(p $NotepadCheckbox, w '', w '') i ."
    ${If} $NotepadDark == "1"
      SetCtlColors $NotepadCheckbox 0x00F1F2F6 0x001C1D24
    ${Else}
      SetCtlColors $NotepadCheckbox 0x001B1C22 0x00ECEEF3
    ${EndIf}
    SendMessage $NotepadCheckbox ${WM_SETFONT} $NotepadHFontSmall 1
    ${If} $NotepadPChecked == 1
      ${NSD_SetState} $NotepadCheckbox 1 ; BST_CHECKED
    ${EndIf}
    Pop $0
    Push $NotepadCheckbox
    Push $NotepadCheckbox
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; The footer divider: a 1px track-colored rule across the content
  ; column at a fixed height. nsDialogs pages only.
  Function ${PREFIX}NotepadCreateDivider
    Push $0
    ${NSD_CreateLabel} 204 340 332 1 ""
    Pop $NotepadDivider
    ${If} $NotepadDark == "1"
      SetCtlColors $NotepadDivider "" 0x0033353F
    ${Else}
      SetCtlColors $NotepadDivider "" 0x00D5D9E2
    ${EndIf}
    Pop $0
    Push $NotepadDivider
    Push $NotepadDivider
    Call ${PREFIX}NotepadMoveControl
    Pop $NotepadDivider
  FunctionEnd

  ; The brand rail on nsDialogs pages: the navy panel, the app icon,
  ; the accent rule, the wordmark, the tagline and the version. Every
  ; control paints over the panel with the rail's own palette, so the
  ; rail reads identically under both themes.
  Function ${PREFIX}NotepadCreateRail
    !insertmacro NotepadPosAt 0 0 176 400
    ${NSD_CreateLabel} 0 0 176 400 ""
    Pop $NotepadRailPanel
    SetCtlColors $NotepadRailPanel "" "${NOTEPAD_RAIL_BG}"
    Push $NotepadRailPanel
    Push $NotepadRailPanel
    Call ${PREFIX}NotepadMoveControl
    Pop $NotepadRailPanel

    !insertmacro NotepadLogoAt 28 36 64
    Call ${PREFIX}NotepadCreateLogo
    Pop $NotepadLogo
    SetCtlColors $NotepadLogo "" "${NOTEPAD_RAIL_BG}"

    !insertmacro NotepadPosAt 28 122 44 3
    ${NSD_CreateLabel} 28 122 44 3 ""
    Pop $NotepadRailRule
    ${If} $NotepadDark == "1"
      SetCtlColors $NotepadRailRule "" 0x004CC2FF
    ${Else}
      SetCtlColors $NotepadRailRule "" 0x002F6FED
    ${EndIf}
    Push $NotepadRailRule
    Push $NotepadRailRule
    Call ${PREFIX}NotepadMoveControl
    Pop $NotepadRailRule

    !insertmacro NotepadTextAt 28 136 132 40 "Notepad" $NotepadHFontTitle 4
    Call ${PREFIX}NotepadCreateText
    Pop $NotepadRailWord

    !insertmacro NotepadTextAt 28 184 128 60 "$(NotepadTagline)" $NotepadHFontSmall 5
    Call ${PREFIX}NotepadCreateText
    Pop $NotepadRailTag

    !insertmacro NotepadTextAt 28 356 128 18 "v${DISPLAYVERSION}" $NotepadHFontSmall 5
    Call ${PREFIX}NotepadCreateText
    Pop $NotepadRailVer
  FunctionEnd

  ; Native twins of the constructors above, for the INSTFILES page:
  ; that page is not an nsDialogs page and has no container, and the
  ; NSD constructors called without nsDialogs::Create corrupt the
  ; interpreter's stack and blank the page. These build the same
  ; controls with CreateWindowExW as children of the outer dialog; they
  ; die with the page, so no cleanup is needed.

  ; $NotepadPX/PY/PSize in (the logo), the STATIC handle out on the
  ; stack. $0/$1/$2 are saved; the handle rides the unsaved $3.
  Function ${PREFIX}NotepadCreateNativeIcon
    Push $0
    Push $1
    Push $2
    Push $NotepadPSize
    Call ${PREFIX}NotepadScale
    Pop $1             ; the icon's pixel size at this DPI
    System::Call "kernel32::GetModuleHandleW(i 0) p .r2"
    System::Call "comctl32::LoadIconWithScaleDown(p r2, i 1, i $1, i $1, *p .r3) i ."
    IntCmp $3 0 0 _notepad_native_icon_ready _notepad_native_icon_ready
    System::Call "user32::LoadImageW(p r2, i 1, i 1, i $1, i $1, i 0) p .r3" ; IMAGE_ICON, resource 1
    IntCmp $3 0 0 _notepad_native_icon_ready _notepad_native_icon_ready
    System::Alloc 352  ; SHFILEINFOW
    Pop $2
    System::Call "shell32::SHGetFileInfoW(t '$EXEPATH', i 0, p r2, i 352, i 0x100) i ." ; SHGFI_ICON
    System::Call "*$2(p .r3)"
    System::Free $2
_notepad_native_icon_ready:
    System::Call "user32::CreateWindowExW(i 0, w 'STATIC', w '', i 0x50000003, i 0, i 0, i 0, i 0, p $HWNDPARENT, i 3001, p 0, p 0) p .r2" ; WS_CHILD|WS_VISIBLE|SS_ICON
    SendMessage $2 0x0170 $3 0 ; STM_SETICON
    StrCpy $3 $2       ; the STATIC handle rides the unsaved $3
    Pop $2
    Pop $1
    Pop $0
    Push $3
    Push $3
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; $NotepadPX/PY/PW/PH/PText/PFont/PInk in (1 ink, 2 ink2, 3 accent,
  ; 4 rail ink, 5 rail muted), the control handle out on the stack.
  ; Same register protocol as NotepadCreateText: $0/$1/$2 saved, the
  ; handle rides the unsaved $3.
  Function ${PREFIX}NotepadCreateNativeText
    Push $0
    Push $1
    Push $2
    System::Call "user32::CreateWindowExW(i 0, w 'STATIC', w '$NotepadPText', i 0x50000000, i 0, i 0, i 0, i 0, p $HWNDPARENT, i 3002, p 0, p 0) p .r3" ; WS_CHILD|WS_VISIBLE
    SendMessage $3 ${WM_SETFONT} $NotepadPFont 1
    !insertmacro NotepadBgColors $0 $1 $2
    ${If} $NotepadPInk == 3
      StrCpy $0 $2
    ${ElseIf} $NotepadPInk == 2
      StrCpy $0 $1
    ${EndIf}
    ${If} $NotepadPInk == 4
      SetCtlColors $3 "${NOTEPAD_RAIL_INK}" "${NOTEPAD_RAIL_BG}"
    ${ElseIf} $NotepadPInk == 5
      SetCtlColors $3 "${NOTEPAD_RAIL_MUTED}" "${NOTEPAD_RAIL_BG}"
    ${ElseIf} $NotepadDark == "1"
      SetCtlColors $3 "$0" 0x001C1D24
    ${Else}
      SetCtlColors $3 "$0" 0x00ECEEF3
    ${EndIf}
    Pop $2
    Pop $1
    Pop $0
    Push $3
    Push $3
    Call ${PREFIX}NotepadMoveControl
  FunctionEnd

  ; The brand rail on the INSTFILES page, built from native twins: the
  ; navy panel and the accent rule (plain STATICs painted with the
  ; rail palette), then the logo, the wordmark, the tagline and the
  ; version through the native icon and text constructors.
  Function ${PREFIX}NotepadCreateNativeRail
    Push $0
    Push $1
    Push $2
    !insertmacro NotepadPosAt 0 0 176 400
    System::Call "user32::CreateWindowExW(i 0, w 'STATIC', w '', i 0x50000000, i 0, i 0, i 0, i 0, p $HWNDPARENT, i 3003, p 0, p 0) p .r0" ; WS_CHILD|WS_VISIBLE
    SetCtlColors $0 "" "${NOTEPAD_RAIL_BG}"
    Push $0
    Push $0
    Call ${PREFIX}NotepadMoveControl
    Pop $NotepadRailPanel

    !insertmacro NotepadPosAt 28 122 44 3
    System::Call "user32::CreateWindowExW(i 0, w 'STATIC', w '', i 0x50000000, i 0, i 0, i 0, i 0, p $HWNDPARENT, i 3004, p 0, p 0) p .r1" ; WS_CHILD|WS_VISIBLE
    ${If} $NotepadDark == "1"
      SetCtlColors $1 "" 0x004CC2FF
    ${Else}
      SetCtlColors $1 "" 0x002F6FED
    ${EndIf}
    Push $1
    Push $1
    Call ${PREFIX}NotepadMoveControl
    Pop $NotepadRailRule

    !insertmacro NotepadLogoAt 28 36 64
    Call ${PREFIX}NotepadCreateNativeIcon
    Pop $NotepadLogo
    SetCtlColors $NotepadLogo "" "${NOTEPAD_RAIL_BG}"

    !insertmacro NotepadTextAt 28 136 132 40 "Notepad" $NotepadHFontTitle 4
    Call ${PREFIX}NotepadCreateNativeText
    Pop $NotepadRailWord

    !insertmacro NotepadTextAt 28 184 128 60 "$(NotepadTagline)" $NotepadHFontSmall 5
    Call ${PREFIX}NotepadCreateNativeText
    Pop $NotepadRailTag

    !insertmacro NotepadTextAt 28 356 128 18 "v${DISPLAYVERSION}" $NotepadHFontSmall 5
    Call ${PREFIX}NotepadCreateNativeText
    Pop $NotepadRailVer
    Pop $2
    Pop $1
    Pop $0
  FunctionEnd

!macroend

; The call-site macros: set the parameters, call, pop the handle.
!macro NotepadLogoAt X Y SIZE
  StrCpy $NotepadPX ${X}
  StrCpy $NotepadPY ${Y}
  StrCpy $NotepadPSize ${SIZE}
  StrCpy $NotepadPW ${SIZE}
  StrCpy $NotepadPH ${SIZE}
!macroend

!macro NotepadPosAt X Y W H
  StrCpy $NotepadPX ${X}
  StrCpy $NotepadPY ${Y}
  StrCpy $NotepadPW ${W}
  StrCpy $NotepadPH ${H}
!macroend

!macro NotepadTextAt X Y W H TEXT FONT INK
  StrCpy $NotepadPX ${X}
  StrCpy $NotepadPY ${Y}
  StrCpy $NotepadPW ${W}
  StrCpy $NotepadPH ${H}
  StrCpy $NotepadPText `${TEXT}`
  StrCpy $NotepadPFont ${FONT}
  StrCpy $NotepadPInk ${INK}
!macroend

!macro NotepadButtonAt X Y W H TEXT
  StrCpy $NotepadPX ${X}
  StrCpy $NotepadPY ${Y}
  StrCpy $NotepadPW ${W}
  StrCpy $NotepadPH ${H}
  StrCpy $NotepadPText `${TEXT}`
!macroend

!macro NotepadCheckboxAt X Y W TEXT CHECKED
  StrCpy $NotepadPX ${X}
  StrCpy $NotepadPY ${Y}
  StrCpy $NotepadPW ${W}
  StrCpy $NotepadPH 20
  StrCpy $NotepadPText `${TEXT}`
  StrCpy $NotepadPChecked ${CHECKED}
!macroend

!insertmacro NotepadSharedFunctions ""
!insertmacro NotepadSharedFunctions "un."

; ---------------------------------------------------------------------------
; Installer page: the main (install-or-upgrade) page.
; ---------------------------------------------------------------------------

Function NotepadPageMain
  ${If} ${Silent}
    Abort
  ${EndIf}
  ${If} $NotepadPassive == "1"
    Abort
  ${EndIf}

  Call NotepadHideFramework
  Call NotepadSizeWindow
  Call NotepadApplyWindowTheme

  ; The nsDialogs container: without nsDialogs::Create the control
  ; constructors poison the NSIS stack. Created on the standard 1018
  ; rect, then repositioned to cover the whole styled client so the
  ; authored coordinates are client coordinates.
  nsDialogs::Create 1018
  Pop $NotepadDialog
  !insertmacro NotepadPosAt 0 0 560 400
  Push $NotepadDialog
  Call NotepadMoveControl
  ; The themed page surface: the container itself is colored, so no
  ; backdrop control is needed (a backdrop label covers the other
  ; controls' text on some systems).
  ${If} $NotepadDark == "1"
    SetCtlColors $NotepadDialog "" 0x001C1D24
  ${Else}
    SetCtlColors $NotepadDialog "" 0x00ECEEF3
  ${EndIf}

  Call NotepadCreateRail

  ; The heading: what this run does to the existing installation.
  ${If} $NotepadCompare == "1"
    StrCpy $0 "$(NotepadHeadUpgrade)"
  ${ElseIf} $NotepadCompare == "0"
    StrCpy $0 "$(NotepadHeadReinstall)"
  ${ElseIf} $NotepadCompare == "-1"
    StrCpy $0 "$(NotepadHeadDowngrade)"
  ${Else}
    StrCpy $0 "$(NotepadHeadFresh)"
  ${EndIf}
  !insertmacro NotepadTextAt 204 44 332 32 "$0" $NotepadHFontTitle 1
  Call NotepadCreateText
  Pop $NotepadTitle

  ; The status line: the run's consequences for the user's data.
  ${If} $NotepadCompare == "1"
    StrCpy $0 "$(NotepadStatusUpgrade)"
  ${ElseIf} $NotepadCompare == "0"
    StrCpy $0 "$(NotepadStatusReinstall)"
  ${ElseIf} $NotepadCompare == "-1"
    StrCpy $0 "$(NotepadStatusDowngrade)"
  ${Else}
    StrCpy $0 "$(NotepadStatusFresh)"
  ${EndIf}
  !insertmacro NotepadTextAt 204 84 332 56 "$0" $NotepadHFontSmall 2
  Call NotepadCreateText
  Pop $NotepadBody

  ; The install location: a group label over a read-only field.
  !insertmacro NotepadTextAt 204 156 240 18 "$(NotepadLocationGroup)" $NotepadHFontSmallBold 1
  Call NotepadCreateText
  Pop $NotepadStatus

  !insertmacro NotepadPosAt 204 178 232 26
  StrCpy $NotepadPText "$INSTDIR"
  Call NotepadCreatePathField
  Pop $NotepadLocation

  ; A Change action on fresh installs only.
  ${If} $NotepadCompare == ""
    !insertmacro NotepadButtonAt 444 178 92 26 "$(NotepadChange)"
    Call NotepadCreateSecondaryButton
    Pop $NotepadChange
    ${NSD_OnClick} $NotepadChange NotepadChangeLocation
  ${EndIf}

  ; A note when the location sits outside Program Files.
  ${WordFind} "$INSTDIR" "$PROGRAMFILES64" "E+1" $0
  ${If} ${Errors}
    !insertmacro NotepadTextAt 204 214 332 44 "$(NotepadProgramFilesNote)" $NotepadHFontSmall 2
    Call NotepadCreateText
    Pop $NotepadNote
  ${EndIf}

  ; The footer: divider, Cancel, and the primary action. A downgrade
  ; leaves the primary disabled; the Leave function blocks Enter too.
  Call NotepadCreateDivider

  !insertmacro NotepadButtonAt 296 352 92 36 "$(NotepadCancel)"
  Call NotepadCreateSecondaryButton
  Pop $NotepadLink
  ${NSD_OnClick} $NotepadLink NotepadCancelClick

  ${If} $NotepadCompare == "1"
    StrCpy $0 "$(NotepadUpgrade)"
  ${ElseIf} $NotepadCompare == "0"
    StrCpy $0 "$(NotepadReinstall)"
  ${Else}
    StrCpy $0 "$(NotepadInstall)"
  ${EndIf}
  !insertmacro NotepadButtonAt 396 352 140 36 "$0"
  Call NotepadCreateActionButton
  Pop $NotepadAction
  ${If} $NotepadCompare == "-1"
    EnableWindow $NotepadAction 0
  ${Else}
    ${NSD_OnClick} $NotepadAction NotepadActionClick
  ${EndIf}

  nsDialogs::Show
FunctionEnd

Function NotepadActionClick
  ; The hidden Next button is the dialog's command id 1: a WM_COMMAND
  ; for it runs the page's Leave validation first, exactly like Enter
  ; does. NSIS has no dedicated "advance" message; the dead 0x408 this
  ; used to send never advanced a page.
  SendMessage $HWNDPARENT ${WM_COMMAND} 1 0
FunctionEnd

Function NotepadCancelClick
  ; Cancel asks the framework to quit (IDCANCEL); MUI2's abort warning
  ; confirms first.
  SendMessage $HWNDPARENT ${WM_COMMAND} 2 0
FunctionEnd

Function NotepadChangeLocation
  nsDialogs::SelectFolderDialog "Choose the install location" "$INSTDIR"
  Pop $0
  ${If} $0 != "error"
    StrCpy $INSTDIR "$0"
    StrCpy $1 $INSTDIR 1 -1
    ${If} $1 != "\"
      StrCpy $INSTDIR "$INSTDIR\"
    ${EndIf}
    ${NSD_SetText} $NotepadLocation "$INSTDIR"
    ; Re-evaluate the Program Files note (the note control exists only
    ; when the page created it).
    IntCmp $NotepadNote 0 _notepad_note_end 0 0
    ${WordFind} "$INSTDIR" "$PROGRAMFILES64" "E+1" $1
    ${If} ${Errors}
      ShowWindow $NotepadNote ${SW_SHOW}
    ${Else}
      ShowWindow $NotepadNote ${SW_HIDE}
    ${EndIf}
_notepad_note_end:
  ${EndIf}
FunctionEnd

Function NotepadPageMainLeave
  ; Enter's last chance: a newer installed version still blocks.
  ${If} $NotepadCompare == "-1"
    MessageBox MB_ICONSTOP "$(NotepadStatusDowngrade)"
    Abort
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------------------
; Installer page: the INSTFILES progress surface.
; ---------------------------------------------------------------------------

Function NotepadPageProgressShow
  ; The details list and its toggle hide before anything else: a later
  ; failure must never leave them floating over the styled surface.
  GetDlgItem $0 $HWNDPARENT 1016
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $HWNDPARENT 1027
  ShowWindow $0 ${SW_HIDE}

  Call NotepadHideFramework
  Call NotepadSizeWindow
  Call NotepadApplyWindowTheme

  ; The rail and the title through the page's native twins: INSTFILES
  ; has no nsDialogs container, so the NSD constructors would corrupt
  ; the interpreter's stack and leave the page blank.
  Call NotepadCreateNativeRail

  ${If} $NotepadCompare == "1"
    StrCpy $NotepadPText "$(NotepadUpgrading)"
  ${Else}
    StrCpy $NotepadPText "$(NotepadInstalling)"
  ${EndIf}
  !insertmacro NotepadTextAt 204 168 332 28 "$NotepadPText" $NotepadHFontTitle 1
  Call NotepadCreateNativeText
  Pop $NotepadTitle

  ; The progress bar: unthemed, smooth, thin, accent on track.
  GetDlgItem $0 $HWNDPARENT 1004
  System::Call "uxtheme::SetWindowTheme(p $0, w '', w '') i ."
  ${If} $NotepadDark == "1"
    SendMessage $0 0x0409 0 0x004CC2FF ; PBM_SETBARCOLOR
    SendMessage $0 0x0408 0 0x0033353F ; PBM_SETBKCOLOR
  ${Else}
    SendMessage $0 0x0409 0 0x002F6FED ; PBM_SETBARCOLOR
    SendMessage $0 0x0408 0 0x00D5D9E2 ; PBM_SETBKCOLOR
  ${EndIf}
  !insertmacro NotepadPosAt 204 208 332 4
  Push $0
  Call NotepadMoveControl

  ; The status text under the bar.
  GetDlgItem $0 $HWNDPARENT 1006
  ${If} $NotepadDark == "1"
    SetCtlColors $0 0x00A9ADBB 0x001C1D24
  ${Else}
    SetCtlColors $0 0x005B5F6D 0x00ECEEF3
  ${EndIf}
  SendMessage $0 ${WM_SETFONT} $NotepadHFontSmall 1
  !insertmacro NotepadPosAt 204 222 332 16
  Push $0
  Call NotepadMoveControl
FunctionEnd

; ---------------------------------------------------------------------------
; Installer page: the finish page.
; ---------------------------------------------------------------------------

Function NotepadPageFinish
  ${If} ${Silent}
    Abort
  ${EndIf}
  ${If} $NotepadPassive == "1"
    Abort
  ${EndIf}

  Call NotepadHideFramework
  Call NotepadSizeWindow
  Call NotepadApplyWindowTheme

  nsDialogs::Create 1018
  Pop $NotepadDialog
  !insertmacro NotepadPosAt 0 0 560 400
  Push $NotepadDialog
  Call NotepadMoveControl
  ${If} $NotepadDark == "1"
    SetCtlColors $NotepadDialog "" 0x001C1D24
  ${Else}
    SetCtlColors $NotepadDialog "" 0x00ECEEF3
  ${EndIf}

  Call NotepadCreateRail

  !insertmacro NotepadTextAt 204 60 332 32 "$(NotepadInstalledTitle)" $NotepadHFontTitle 1
  Call NotepadCreateText
  Pop $NotepadTitle

  !insertmacro NotepadTextAt 204 100 332 24 "$(NotepadInstalledBody)" $NotepadHFontBody 2
  Call NotepadCreateText
  Pop $NotepadBody

  !insertmacro NotepadCheckboxAt 204 150 332 "$(NotepadDesktopShortcut)" 1
  Call NotepadCreateCheckbox
  Pop $NotepadCheckbox

  Call NotepadCreateDivider

  !insertmacro NotepadButtonAt 296 352 92 36 "$(NotepadClose)"
  Call NotepadCreateSecondaryButton
  Pop $NotepadLink
  ${NSD_OnClick} $NotepadLink NotepadCloseClick

  !insertmacro NotepadButtonAt 396 352 140 36 "$(NotepadLaunch)"
  Call NotepadCreateActionButton
  Pop $NotepadAction
  ${NSD_OnClick} $NotepadAction NotepadLaunchClick

  nsDialogs::Show
FunctionEnd

Function NotepadLaunchClick
  StrCpy $NotepadLaunchApp 1
  SendMessage $HWNDPARENT ${WM_COMMAND} 1 0
FunctionEnd

Function NotepadCloseClick
  StrCpy $NotepadLaunchApp 0
  SendMessage $HWNDPARENT ${WM_COMMAND} 1 0
FunctionEnd

Function NotepadPageFinishLeave
  ${NSD_GetState} $NotepadCheckbox $0
  ${If} $0 == 1 ; BST_CHECKED
    StrCpy $NotepadDesktopShortcut 1
    CreateShortcut "$DESKTOP\Notepad.lnk" "$INSTDIR\notepad.exe"
  ${EndIf}
  ${If} $NotepadLaunchApp == "1"
    ; The quotes are part of the argument: NSIS strips the parameter's
    ; own surrounding quotes, and an unquoted Exec on a location with
    ; spaces (Program Files) silently fails.
    Exec '"$INSTDIR\notepad.exe"'
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------------------
; Uninstaller pages.
; ---------------------------------------------------------------------------

Function un.NotepadPageConfirm
  ${If} ${Silent}
    Abort
  ${EndIf}

  Call un.NotepadHideFramework
  Call un.NotepadSizeWindow
  Call un.NotepadApplyWindowTheme

  nsDialogs::Create 1018
  Pop $NotepadDialog
  !insertmacro NotepadPosAt 0 0 560 400
  Push $NotepadDialog
  Call un.NotepadMoveControl
  ${If} $NotepadDark == "1"
    SetCtlColors $NotepadDialog "" 0x001C1D24
  ${Else}
    SetCtlColors $NotepadDialog "" 0x00ECEEF3
  ${EndIf}

  Call un.NotepadCreateRail

  !insertmacro NotepadTextAt 204 60 332 32 "$(NotepadUninstallTitle)" $NotepadHFontTitle 1
  Call un.NotepadCreateText
  Pop $NotepadTitle

  !insertmacro NotepadTextAt 204 100 332 24 "$(NotepadUninstallBody)" $NotepadHFontBody 2
  Call un.NotepadCreateText
  Pop $NotepadBody

  !insertmacro NotepadCheckboxAt 204 150 332 "$(NotepadUninstallData)" 0
  Call un.NotepadCreateCheckbox
  Pop $NotepadCheckbox

  Call un.NotepadCreateDivider

  !insertmacro NotepadButtonAt 296 352 92 36 "$(NotepadCancel)"
  Call un.NotepadCreateSecondaryButton
  Pop $NotepadLink
  ${NSD_OnClick} $NotepadLink un.NotepadCancelClick

  !insertmacro NotepadButtonAt 396 352 140 36 "$(NotepadUninstall)"
  Call un.NotepadCreateActionButton
  Pop $NotepadAction
  ${NSD_OnClick} $NotepadAction un.NotepadUninstallClick

  nsDialogs::Show
FunctionEnd

Function un.NotepadUninstallClick
  ${NSD_GetState} $NotepadCheckbox $NotepadDeleteData
  SendMessage $HWNDPARENT ${WM_COMMAND} 1 0
FunctionEnd

Function un.NotepadCancelClick
  ; Cancel aborts the uninstaller (IDCANCEL): this is the first page,
  ; so a back-page message has nothing to go back to.
  SendMessage $HWNDPARENT ${WM_COMMAND} 2 0
FunctionEnd

Function un.NotepadPageProgressShow
  ; The details list and its toggle hide before anything else: a later
  ; failure must never leave them floating over the styled surface.
  GetDlgItem $0 $HWNDPARENT 1016
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $HWNDPARENT 1027
  ShowWindow $0 ${SW_HIDE}

  Call un.NotepadHideFramework
  Call un.NotepadSizeWindow
  Call un.NotepadApplyWindowTheme

  Call un.NotepadCreateNativeRail

  StrCpy $NotepadPText "$(NotepadUninstalling)"
  !insertmacro NotepadTextAt 204 168 332 28 "$NotepadPText" $NotepadHFontTitle 1
  Call un.NotepadCreateNativeText
  Pop $NotepadTitle

  GetDlgItem $0 $HWNDPARENT 1004
  System::Call "uxtheme::SetWindowTheme(p $0, w '', w '') i ."
  ${If} $NotepadDark == "1"
    SendMessage $0 0x0409 0 0x004CC2FF ; PBM_SETBARCOLOR
    SendMessage $0 0x0408 0 0x0033353F ; PBM_SETBKCOLOR
  ${Else}
    SendMessage $0 0x0409 0 0x002F6FED ; PBM_SETBARCOLOR
    SendMessage $0 0x0408 0 0x00D5D9E2 ; PBM_SETBKCOLOR
  ${EndIf}
  !insertmacro NotepadPosAt 204 208 332 4
  Push $0
  Call un.NotepadMoveControl

  GetDlgItem $0 $HWNDPARENT 1006
  ${If} $NotepadDark == "1"
    SetCtlColors $0 0x00A9ADBB 0x001C1D24
  ${Else}
    SetCtlColors $0 0x005B5F6D 0x00ECEEF3
  ${EndIf}
  SendMessage $0 ${WM_SETFONT} $NotepadHFontSmall 1
  !insertmacro NotepadPosAt 204 222 332 16
  Push $0
  Call un.NotepadMoveControl
FunctionEnd

Function un.NotepadPageDone
  ${If} ${Silent}
    Abort
  ${EndIf}

  Call un.NotepadHideFramework
  Call un.NotepadSizeWindow
  Call un.NotepadApplyWindowTheme

  nsDialogs::Create 1018
  Pop $NotepadDialog
  !insertmacro NotepadPosAt 0 0 560 400
  Push $NotepadDialog
  Call un.NotepadMoveControl
  ${If} $NotepadDark == "1"
    SetCtlColors $NotepadDialog "" 0x001C1D24
  ${Else}
    SetCtlColors $NotepadDialog "" 0x00ECEEF3
  ${EndIf}

  Call un.NotepadCreateRail

  !insertmacro NotepadTextAt 204 60 332 32 "$(NotepadUninstalledTitle)" $NotepadHFontTitle 1
  Call un.NotepadCreateText
  Pop $NotepadTitle

  !insertmacro NotepadTextAt 204 100 332 24 "$(NotepadUninstalledBody)" $NotepadHFontBody 2
  Call un.NotepadCreateText
  Pop $NotepadBody

  Call un.NotepadCreateDivider

  !insertmacro NotepadButtonAt 396 352 140 36 "$(NotepadClose)"
  Call un.NotepadCreateActionButton
  Pop $NotepadAction
  ${NSD_OnClick} $NotepadAction un.NotepadCloseClick

  nsDialogs::Show
FunctionEnd

Function un.NotepadCloseClick
  SendMessage $HWNDPARENT ${WM_COMMAND} 1 0
FunctionEnd

!endif ; NOTEPAD_INSTALLER_UI_NSH
