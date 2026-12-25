; NotepadRust installer utilities (packaging/windows/utils.nsh).
;
; Helpers shared by the installer and the uninstaller, authored for
; Notepad: version comparison, running-instance detection through the
; Restart Manager, shortcut target inspection, and install-size
; accounting. Everything uses only the headers that ship with NSIS
; itself; the Restart Manager and the shell link object are bound
; through System::Call.

!ifndef NOTEPAD_UTILS_NSH
!define NOTEPAD_UTILS_NSH

!include LogicLib.nsh
!include WordFunc.nsh
!include FileFunc.nsh

; The product's process images the Restart Manager watches.
!define NOTEPAD_MAIN_IMAGE    "notepad.exe"
!define NOTEPAD_UPDATER_IMAGE "notepad-updater.exe"

; ---------------------------------------------------------------------------
; Version comparison
;
;   ${NotepadCompareVersions} <left> <right> <out-var>
;
; `out-var` receives left's relation to right:
;   -1  left is older than right
;    0  identical
;    1  left is newer than right
;
; Semantics (SemVer 2.0.0 precedence, the subset the release pipeline
; produces): dotted numeric fields compare pairwise and numerically
; (missing fields are zero); a version with a pre-release suffix sorts
; BELOW the same version without one; two `-dev.N` suffixes compare by
; their numeric counter, so `-dev.9` is older than `-dev.10`.
; ---------------------------------------------------------------------------

!macro NotepadCompareVersionsMacro LEFT RIGHT OUT
  Push "${LEFT}"
  Push "${RIGHT}"
  Call NotepadCompareVersions
  Pop ${OUT}
!macroend
!define NotepadCompareVersions "!insertmacro NotepadCompareVersionsMacro"

Function NotepadCompareVersions
  ; Entry stack (top to bottom): right, left. Exch $R1 takes right,
  ; the bare Exch brings left up, Exch $R0 takes it; the saves left
  ; behind are ordered [R0-old, R1-old], so the exit can park the
  ; result through the final Exch while restoring.
  Exch $R1 ; R1 = right
  Exch
  Exch $R0 ; R0 = left
  Push $R2 ; left numeric part
  Push $R3 ; right numeric part
  Push $R4 ; left suffix
  Push $R5 ; right suffix
  Push $R6 ; field index
  Push $R7 ; left field
  Push $R8 ; right field
  Push $R9 ; result

  StrCpy $R4 ""
  StrCpy $R5 ""

  ; Split "1.2.3-dev.9" into the numeric part and the suffix. A
  ; version without a dash keeps its full text as the numeric part
  ; (WordFind signals the miss through the error flag, but only when
  ; the E option leads the option string; without it the failure is
  ; silent and an error code lands in the output instead).
  ${WordFind} "$R0" "-" "E+1" $R2
  IfErrors 0 +2
    StrCpy $R2 "$R0"
  ${WordFind} "$R1" "-" "E+1" $R3
  IfErrors 0 +2
    StrCpy $R3 "$R1"
  StrLen $R9 $R2
  IntOp $R9 $R9 + 1
  StrCpy $R4 $R0 "" $R9
  StrLen $R9 $R3
  IntOp $R9 $R9 + 1
  StrCpy $R5 $R1 "" $R9

  ; The numeric fields, pairwise. Six fields cover anything this
  ; pipeline produces; an exhausted side contributes zero. IntOp on a
  ; non-numeric field yields zero, so an unparseable version can only
  ; ever compare as equal, never as newer.
  StrCpy $R6 1
_notepad_version_fields:
  ${WordFind} "$R2" "." "E+$R6" $R7
  IfErrors 0 +2
    StrCpy $R7 0
  ${WordFind} "$R3" "." "E+$R6" $R8
  IfErrors 0 +2
    StrCpy $R8 0
  IntOp $R7 "$R7" + 0
  IntOp $R8 "$R8" + 0
  IntCmp $R7 $R8 0 _notepad_version_left_older _notepad_version_left_newer
  IntOp $R6 $R6 + 1
  IntCmp $R6 7 0 _notepad_version_fields _notepad_version_fields

_notepad_version_suffixes:
  ; The numeric parts are equal: a suffix sorts below no suffix, and
  ; two suffixes compare by their numeric counter.
  StrCmp $R4 "" 0 +3
    StrCmp $R5 "" _notepad_version_equal _notepad_version_left_newer
    Goto _notepad_version_done
  StrCmp $R5 "" _notepad_version_left_older 0
  ; Both carry a suffix: the `-dev.N` counter compares numerically.
  StrCpy $R7 $R4 "" 4 ; strip "dev."
  StrCpy $R8 $R5 "" 4
  IntOp $R7 "$R7" + 0
  IntOp $R8 "$R8" + 0
  IntCmp $R7 $R8 _notepad_version_equal _notepad_version_left_older _notepad_version_left_newer

_notepad_version_left_older:
  StrCpy $R9 "-1"
  Goto _notepad_version_done
_notepad_version_left_newer:
  StrCpy $R9 "1"
  Goto _notepad_version_done
_notepad_version_equal:
  StrCpy $R9 "0"

_notepad_version_done:
  ; The result rides $R0: after the saves' pops, the entry's leftovers
  ; are [R0-old, R1-old] with R0-old on top; $R1 restores from its
  ; leftover first, and the final Exch parks the result on the stack
  ; while restoring $R0, leaving the result for the caller's pop.
  StrCpy $R0 $R9
  Pop $R9
  Pop $R8
  Pop $R7
  Pop $R6
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Exch $R0
FunctionEnd

; ---------------------------------------------------------------------------
; Running-instance detection
;
;   ${NotepadAppRunning} <image-name> <out-count-var>
;
; Registers `$INSTDIR\<image-name>` with the Restart Manager and
; reports how many running processes match. The session is closed
; before returning; `${NotepadAppShutdown}` ends the matched processes
; through a fresh session. Only the product's own images are ever
; registered, so nothing else can be enumerated or closed.
; ---------------------------------------------------------------------------

!macro NotepadAppRunningMacro IMAGE OUT
  Push "${IMAGE}"
  Call NotepadAppRunning
  Pop ${OUT}
!macroend
!macro NotepadUnAppRunningMacro IMAGE OUT
  Push "${IMAGE}"
  Call un.NotepadAppRunning
  Pop ${OUT}
!macroend
!define NotepadAppRunning "!insertmacro NotepadAppRunningMacro"
!define NotepadUnAppRunning "!insertmacro NotepadUnAppRunningMacro"

!define NOTEPAD_RM_BUFFER 16384

; The helpers below exist once per context: NSIS only accepts calls to
; "un."-prefixed functions from the uninstall section, so each function
; is generated from the same body for the installer ("") and the
; uninstaller ("un.").
!macro NotepadAppRunningFunc PREFIX
Function ${PREFIX}NotepadAppRunning
  Exch $R0 ; image name
  Push $R1 ; session handle
  Push $R2 ; session key / process buffer
  Push $R3 ; path buffer
  Push $R4 ; pointer array
  Push $R5 ; needed count
  Push $R6 ; matched count
  Push $R7 ; reboot reasons
  Push $R8 ; result

  ; Early exits skip whole stages; zeroed scratch keeps the frees and
  ; the reported count meaningful on every path.
  StrCpy $R1 0
  StrCpy $R2 0
  StrCpy $R3 0
  StrCpy $R4 0
  StrCpy $R5 0
  StrCpy $R6 0
  StrCpy $R7 0
  StrCpy $R8 0

  System::Alloc 128
  Pop $R2
  System::Call "rstrtmgr::RmStartSession(*i .R1, i 0, p $R2) i .R8"
  IntCmp $R8 0 0 _notepad_rm_done _notepad_rm_done

  ; The registered path: one PCWSTR in an array of one.
  System::Alloc 2048
  Pop $R3
  System::Call "kernel32::GetFullPathNameW(t '$INSTDIR\$R0', i 1024, p $R3, i 0) i ."
  System::Alloc 16
  Pop $R4
  System::Call "*$R4(p $R3)"
  System::Call "rstrtmgr::RmRegisterResources(i $R1, i 1, p $R4, i 0, i 0, i 0, i 0) i .R8"
  IntCmp $R8 0 0 _notepad_rm_session _notepad_rm_session

  System::Alloc ${NOTEPAD_RM_BUFFER}
  Pop $R2
  StrCpy $R5 0
  StrCpy $R6 0
  StrCpy $R7 0
  System::Call "rstrtmgr::RmGetList(i $R1, *i .R5, *i .R6, p $R2, *i .R7) i .R8"
  IntCmp $R8 0 0 _notepad_rm_session _notepad_rm_session

_notepad_rm_session:
  System::Call "rstrtmgr::RmEndSession(i $R1) i ."

_notepad_rm_done:
  ; Either count being positive means the image is running (an
  ; over-long list reports what it needed, not what it returned).
  IntCmp $R6 0 0 +2 0
  StrCpy $R6 $R5
  ; The count rides $R0 home: its save (from the entry Exch) is the
  ; only one left once the pops are done, so the final Exch parks the
  ; count on the stack while restoring $R0, and the caller's pop
  ; takes the count.
  StrCpy $R0 $R6
  System::Free $R2
  System::Free $R3
  System::Free $R4
  Pop $R8
  Pop $R7
  Pop $R6
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Exch $R0
FunctionEnd
!macroend
!insertmacro NotepadAppRunningFunc ""
!insertmacro NotepadAppRunningFunc "un."

; ---------------------------------------------------------------------------
; Running-instance shutdown
;
;   ${NotepadAppShutdown} <image-name>
;
; Opens a fresh Restart Manager session for `<image-name>` and shuts
; the matched processes down (RmForceShutdown). Only the product's own
; images are ever registered, so nothing else can be closed.
; ---------------------------------------------------------------------------

!macro NotepadAppShutdownMacro IMAGE
  Push "${IMAGE}"
  Call NotepadAppShutdown
!macroend
!macro NotepadUnAppShutdownMacro IMAGE
  Push "${IMAGE}"
  Call un.NotepadAppShutdown
!macroend
!define NotepadAppShutdown "!insertmacro NotepadAppShutdownMacro"
!define NotepadUnAppShutdown "!insertmacro NotepadUnAppShutdownMacro"

!macro NotepadAppShutdownFunc PREFIX
Function ${PREFIX}NotepadAppShutdown
  Exch $R0 ; image name
  Push $R1 ; session handle
  Push $R2 ; session key / process buffer
  Push $R3 ; path buffer
  Push $R4 ; pointer array
  Push $R5 ; needed count
  Push $R6 ; matched count
  Push $R7 ; reboot reasons
  Push $R8 ; result

  ; Early exits skip whole stages; zeroed scratch keeps the frees
  ; meaningful on every path.
  StrCpy $R1 0
  StrCpy $R2 0
  StrCpy $R3 0
  StrCpy $R4 0
  StrCpy $R5 0
  StrCpy $R6 0
  StrCpy $R7 0
  StrCpy $R8 0

  System::Alloc 128
  Pop $R2
  System::Call "rstrtmgr::RmStartSession(*i .R1, i 0, p $R2) i .R8"
  IntCmp $R8 0 0 _notepad_rm_shutdown_done _notepad_rm_shutdown_done

  System::Alloc 2048
  Pop $R3
  System::Call "kernel32::GetFullPathNameW(t '$INSTDIR\$R0', i 1024, p $R3, i 0) i ."
  System::Alloc 16
  Pop $R4
  System::Call "*$R4(p $R3)"
  System::Call "rstrtmgr::RmRegisterResources(i $R1, i 1, p $R4, i 0, i 0, i 0, i 0) i .R8"
  IntCmp $R8 0 0 _notepad_rm_shutdown_session _notepad_rm_shutdown_session

  System::Alloc ${NOTEPAD_RM_BUFFER}
  Pop $R2
  StrCpy $R5 0
  StrCpy $R6 0
  StrCpy $R7 0
  System::Call "rstrtmgr::RmGetList(i $R1, *i .R5, *i .R6, p $R2, *i .R7) i .R8"
  IntCmp $R8 0 0 _notepad_rm_shutdown_session _notepad_rm_shutdown_session
  IntCmp $R6 0 _notepad_rm_shutdown_session _notepad_rm_shutdown_session 0
  System::Call "rstrtmgr::RmShutdown(i $R1, i 1, i 0) i .R8" ; RmForceShutdown

_notepad_rm_shutdown_session:
  System::Call "rstrtmgr::RmEndSession(i $R1) i ."

_notepad_rm_shutdown_done:
  System::Free $R2
  System::Free $R3
  System::Free $R4
  Pop $R8
  Pop $R7
  Pop $R6
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd
!macroend
!insertmacro NotepadAppShutdownFunc ""
!insertmacro NotepadAppShutdownFunc "un."

; ---------------------------------------------------------------------------
; Shortcut target inspection
;
;   ${NotepadShortcutTargets} <lnk-path> <image-path> <out-bool>
;
; Resolves `<lnk-path>`'s target through the shell link object and
; sets `out-bool` to 1 when it names `<image-path>` (case-insensitive).
; A shortcut that cannot be resolved never matches.
; ---------------------------------------------------------------------------

!macro NotepadShortcutTargetsMacro LNK IMAGE OUT
  ; IMAGE first so the lnk path sits on top: the function's entry
  ; takes the lnk into $R0 and the image into $R1, and the target
  ; comparison in the body runs against the image.
  Push "${IMAGE}"
  Push "${LNK}"
  Call NotepadShortcutTargets
  Pop ${OUT}
!macroend
!macro NotepadUnShortcutTargetsMacro LNK IMAGE OUT
  Push "${IMAGE}"
  Push "${LNK}"
  Call un.NotepadShortcutTargets
  Pop ${OUT}
!macroend
!define NotepadShortcutTargets "!insertmacro NotepadShortcutTargetsMacro"
!define NotepadUnShortcutTargets "!insertmacro NotepadUnShortcutTargetsMacro"

!macro NotepadShortcutTargetsFunc PREFIX
Function ${PREFIX}NotepadShortcutTargets
  ; Entry stack (top to bottom): lnk path, image path. Exch $R1 takes
  ; the lnk, the bare Exch brings the image up, Exch $R0 takes it;
  ; the saves left behind are ordered [R0-old, R1-old] with R0-old on
  ; top, so the exit's final Exch can park the result while
  ; restoring.
  Exch $R1 ; R1 = lnk path
  Exch
  Exch $R0 ; R0 = image path
  Push $R2 ; shell link object
  Push $R3 ; vtable pointer
  Push $R4 ; GetPath slot address
  Push $R5 ; path buffer
  Push $R6 ; resolved target
  Push $R7 ; slot scratch
  Push $R8 ; slot scratch
  Push $R9 ; result / compare scratch

  StrCpy $R9 0
  StrCpy $R2 0

  ; COM init and object creation report through R8: R9 carries the
  ; result, and S_FALSE from CoInitializeEx (COM already initialized)
  ; must read as no-match, not as a match.
  System::Call "ole32::CoInitializeEx(i 0, i 2) i .R8" ; APARTMENTTHREADED
  IntCmp $R8 0 0 _notepad_lnk_done _notepad_lnk_done
  System::Call "ole32::CoCreateInstance(g '{00021401-0000-0000-C000-000000000046}', i 0, i 1, g '{000214F9-0000-0000-C000-000000000046}', *i .R2) i .R8"
  IntCmp $R8 0 0 _notepad_lnk_done _notepad_lnk_done
  IntCmp $R2 0 _notepad_lnk_done _notepad_lnk_done _notepad_lnk_done

  ; IShellLinkW::GetPath lives in vtable slot 3 (after QueryInterface,
  ; AddRef, Release) with the signature (this, pszFile, cch, pfd,
  ; fFlags); SLGP_RAWPATH = 4, and the find-data pointer may be null.
  System::Alloc 1040
  Pop $R5
  System::Call "*$R2(i .R3)"
  System::Call "*$R3(i .R7, i .R8, i .R9, i .R4)"
  System::Call "$R4(p $R2, p $R5, i 512, i 0, i 4) i .R9"
  IntCmp $R9 0 _notepad_lnk_read 0 0
  StrCpy $R9 0
  Goto _notepad_lnk_release

_notepad_lnk_read:
  System::Call "*$R5(&t512 .R6)"
  System::Call "kernel32::lstrcmpiW(t '$R6', t '$R0') i .R7"
  StrCpy $R9 0
  IntCmp $R7 0 0 +2 +2
    StrCpy $R9 1

_notepad_lnk_release:
  ; IShellLinkW::Release lives in vtable slot 2.
  System::Call "*$R2(i .R3)"
  System::Call "*$R3(i .R7, i .R8, i .R4)"
  System::Call "$R4(i R2) i ."
  System::Free $R5

_notepad_lnk_done:
  System::Free $R2
  System::Call "ole32::CoUninitialize()"
  ; The result rides $R0: after the saves' pops, the entry's
  ; leftovers are [R0-old, R1-old] with R0-old on top; $R1 restores
  ; from its leftover first, and the final Exch parks the result on
  ; the stack while restoring $R0, leaving the result for the
  ; caller's pop.
  StrCpy $R0 $R9
  Pop $R9
  Pop $R8
  Pop $R7
  Pop $R6
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Exch $R0
FunctionEnd
!macroend
!insertmacro NotepadShortcutTargetsFunc ""
!insertmacro NotepadShortcutTargetsFunc "un."

; ---------------------------------------------------------------------------
; Install size accounting
;
;   ${NotepadInstallSize} <out-kb-var>
;
; Reports the installed footprint in KiB for the uninstall registry's
; EstimatedSize value (the ARP display convention).
; ---------------------------------------------------------------------------

!macro NotepadInstallSizeMacro OUT
  ; GetSize delivers three results: the size first, then the file and
  ; directory counts. Sharing one variable for all three keeps only
  ; the last count (the directory count, zero for a flat install) and
  ; reports a zero EstimatedSize, so the counts land in scratch
  ; registers this macro preserves.
  Push $R1
  Push $R2
  ${GetSize} "$INSTDIR" "/S=0K" ${OUT} $R1 $R2
  Pop $R2
  Pop $R1
!macroend
!define NotepadInstallSize "!insertmacro NotepadInstallSizeMacro"

; ---------------------------------------------------------------------------
; Shell notification
;
; Refreshes the shell's view of the product's files so a reinstalled
; binary's icon updates immediately.
; ---------------------------------------------------------------------------

!macro NotepadRefreshIcons
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)" ; SHCNE_ASSOCCHANGED
!macroend
!define NotepadRefreshIcons "!insertmacro NotepadRefreshIcons"

!endif ; NOTEPAD_UTILS_NSH
