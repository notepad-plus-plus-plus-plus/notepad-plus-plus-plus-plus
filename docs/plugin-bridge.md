# The Notepad++ plugin bridge

This document is the end-to-end design for the plugin bridge: the layer
that lets existing Notepad++ plugin DLLs load into Notepad and work
against our application without source changes. It covers the
compatibility contract, the architecture, every component, the
threading and memory model, the failure policy, the test programme,
and the milestone plan.

The design follows the repository's reference policy: the Notepad++
plugin interface is treated as an observable behavioural contract.
Message numbers, struct layouts, and call sequences are interface
facts taken from the bundled reference snapshot (Notepad++ 8.9.9.1
master, Scintilla 5.7.0 headers); all prose, architecture, and code
are our own. Nothing is copied from the reference sources.

## 1. Purpose, scope, and compatibility target

**Goal.** A plugin DLL written against the documented Notepad++ plugin
API — the `PluginInterface.h` export set, the `NPPM_*` application
messages, the `SCI_*` editor messages, the `NPPN_*`/`SCN_*`
notifications, and the docking protocol — loads, registers its menu
commands, edits documents, receives notifications, and docks its
panels inside Notepad.

**Compatibility target.**

| Property | Value |
| --- | --- |
| Plugin ABI | x64 Unicode Notepad++ plugin, `__cdecl` exports |
| Reference message surface | Notepad++ 8.9.9.1 bundled snapshot (NPPM/NPPN), Scintilla 5.7.0 (SCI/SCN) |
| Architecture | x64 only; 32-bit plugins are rejected at load like-for-like |
| Unicode | Unicode plugins only; `isUnicode() == FALSE` plugins are rejected |

**Non-goals (v1).**

- Running the Notepad++ *Plugins Admin* dialog or its plugin
  marketplace. Plugin installation in v1 is a DLL drop into the
  `plugins` tree, exactly as before the Plugins Admin existed.
- Out-of-process plugin hosting. v1 hosts plugins in-process, with
  the same blast radius Notepad++ itself has; the out-of-process
  design is sketched as a later hardening phase (Section 10).
- 32-bit (WoW64) plugin support.
- Reimplementing Scintilla's on-screen rendering for plugin-owned
  guest editors beyond what the app surface already renders.

**Why this is tractable.** The first-party engine stack already
carries the compatibility burden:

- `notepadrust-edit` implements 820 of the 829 upstream `SCI_*`
  message numbers behind `Editor::dispatch(message, wparam, lparam,
  io) -> sptr_t`, with upstream `ModificationFlags` notification
  events, upstream undo/selection/search semantics, and an
  `ILexer5`-shaped `LexerInstance` attachment point.
- `notepadrust-syntax` uses upstream lexer names, `SCLEX_*`
  identifiers, `SCE_*` style numbers, word-list slots, and property
  names, and already ships a `Lexilla.h`-compatible C ABI
  (`syntax-cabi`).
- `encode-detect` provides streaming encoding detection with C ABI
  crates.

The bridge therefore does not reimplement the editor's message
semantics; it marshals Win32 `SendMessage` traffic into the engine
and back, and maps the Notepad++ *application* messages onto
application services.

## 2. The contract a Notepad++ plugin expects

This section records the observable contract, verified against the
bundled reference sources (`PowerEditor/src/MISC/PluginsManager/`,
`PowerEditor/src/WinControls/DockingWnd/`, `Scintilla.h`). The bridge
must honor every rule in this section; the coverage matrices in
Section 3 assign each item a tier.

### 2.1 The plugin ABI

A plugin is a PE DLL that exports, `extern "C" __cdecl`, the
following (names are ordinals for resolution; `isUnicode` is queried
first):

| Export | Signature | Meaning |
| --- | --- | --- |
| `isUnicode` | `BOOL ()` | Must return `TRUE`; ANSI plugins are rejected |
| `setInfo` | `void (NppData)` | The one-time handshake; receives the three HWNDs |
| `getName` | `const wchar_t* ()` | Display name; used for the plugin's menu caption |
| `getFuncsArray` | `FuncItem* (int*)` | Command array; the out-int receives the count |
| `beNotified` | `void (SCNotification*)` | Notification sink (application and editor events) |
| `messageProc` | `LRESULT (UINT, WPARAM, LPARAM)` | Sees the main window's message stream |

```c
struct NppData {                       // passed to setInfo
    HWND _nppHandle;                   // the application main window
    HWND _scintillaMainHandle;         // view 0's editor control
    HWND _scintillaSecondHandle;       // view 1's editor control
};

struct ShortcutKey {                   // in FuncItem
    bool _isCtrl, _isAlt, _isShift;    // C++ bool: 1 byte, 0 or 1
    UCHAR _key;                        // virtual-key code
};

struct FuncItem {                      // 64 wchar_t name buffer
    wchar_t _itemName[64];
    void (*_pFunc)();                  // NULL entry = separator
    int   _cmdID;                      // filled in by the host
    bool  _init2Check;                 // start menu item checked
    ShortcutKey* _pShKey;              // optional default shortcut
};
```

An entry with `_pFunc == NULL` renders as a menu separator; a plugin
may change `_itemName` in place later (the host re-reads it when
refreshing menus). `_cmdID` is *written by the host* before the
plugin first needs it; the load order below guarantees the values are
assigned before `NPPN_READY`.

### 2.2 Discovery, loading, and the load order

Plugins live in `plugins/<FolderName>/<FolderName>.dll` (the folder
name must equal the DLL base name), with per-plugin configuration in
`plugins/Config/<PluginName>.ini|xml`. The `Config` and `disabled`
subfolders are never scanned. Both an installation-tree `plugins`
directory and the `%APPDATA%`-style user plugin tree are searched.

The host's load sequence, in order (each failure aborts the plugin,
unloads the DLL, and reports to the user):

1. PE machine-type check: reject a DLL whose architecture does not
   match the host process.
2. `LoadLibraryEx(path, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
   LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)` — the DLL's own directory is on
   the search path, the CWD is not.
3. Resolve and call `isUnicode`; require `TRUE`.
4. Resolve `setInfo` and call it once with the three HWNDs.
5. Resolve `getName`; the returned string is copied immediately.
6. Resolve `beNotified` and `messageProc` (required exports).
7. Resolve `getFuncsArray` and call it; require a non-NULL array and
   a positive count.
8. Assign command IDs: the i-th callable item (in array order,
   counting separators for position) receives
   `ID_PLUGINS_CMD_BASE + running_index`, and the value is written
   back into `FuncItem::_cmdID`.
9. Build the plugin's submenu: the plugin name is the popup caption;
   items insert in array order; separators where `_pFunc` is NULL;
   `_init2Check` items start checked.
10. After all plugins load and the UI is up: broadcast `NPPN_READY`
    (and `NPPN_TBMODIFICATION` earlier, while the toolbar is being
    built).

Command ID ranges (from the reference `resource.h`):

| Range | Use |
| --- | --- |
| `22000–22999` | Plugin menu commands (`ID_PLUGINS_CMD`) |
| `23000–24999` | Dynamically allocated command IDs (`NPPM_ALLOCATECMDID`) |
| Scintilla markers | 1–14 via `NPPM_ALLOCATEMARKER` (reference `IDAllocator(1, 15)`) |
| Scintilla indicators | 9–20 via `NPPM_ALLOCATEINDICATOR` (reference `IDAllocator(9, 21)`) |

### 2.3 The three message channels

A plugin talks to the host exclusively through `SendMessage` on the
three HWNDs it was given, and the host talks back through the three
export callbacks. The bridge must reproduce all three channels.

**Channel A — application messages.** `SendMessage(_nppHandle,
NPPM_*, wParam, lParam)`. `NPPM` messages are `WM_USER + 1000 + n`
(NPPMSG = `WM_USER + 1000`); the "current document convenience"
family (`NPPM_GETFULLCURRENTPATH`, etc.) is `WM_USER + 3000 + n`
(RUNCOMMAND_USER). String results follow one of two documented
protocols, verified in the reference implementation:

- **Capacity-checked copy** (the RUNCOMMAND_USER family,
  `NPPM_GETPLUGINSCONFIGDIR`, `NPPM_GETPLUGINHOMEPATH`, …):
  `wParam` is the buffer capacity in `wchar_t` units (terminator
  included); zero means the legacy trust mode — copy unchecked.
  A non-zero capacity smaller than length+1 returns `FALSE` and
  writes nothing; otherwise the string is copied, NUL-terminated,
  and the message returns `TRUE`.
- **Query-then-copy** (`NPPM_GETLANGUAGENAME`,
  `NPPM_GETLANGUAGEDESC`): a NULL buffer returns the required
  `wchar_t` count (excluding the terminator); a non-NULL buffer is
  filled and the count returned.

**Channel B — editor messages.** `SendMessage(<sci handle>,
SCI_*, wParam, lParam)`. `SCI` messages are numbered 2000–2999 plus
the 4000+ lexer family. Text in/out is UTF-8 bytes in caller-provided
buffers; positions are byte offsets. The engine side of this channel
is exactly what `notepadrust-edit`'s `Editor::dispatch` implements.

**Channel C — the callbacks.** The host calls `beNotified` with a
`SCNotification` for application events (`NPPN_*`, codes 1000+) and
editor events (`SCN_*`, codes 2000+), and relays the main window's
entire message stream to `messageProc`. Two fidelity rules from the
reference implementation:

- Each plugin receives its own **copy** of the notification struct;
  a plugin may scribble in it without corrupting other plugins.
- `WM_COMMAND` items in the plugin command range execute the
  corresponding `FuncItem::_pFunc` directly (the plugin does *not*
  need a `messageProc` case for its own menu items).
- The main window's window procedure calls every plugin's
  `messageProc` for **every message it does not early-return** — the
  relay happens at the end of the procedure, before returning the
  host's own result.
- After `NPPN_SHUTDOWN` has been delivered, no further notification
  is delivered to anyone.

### 2.4 Docking and modeless dialogs

A plugin makes a dialog dockable by sending
`NPPM_DMMREGASDCKDLG` with a `DockedWidgetData` (reference name
`tTbData`):

```c
struct DockedWidgetData {
    HWND  hClient;             // the plugin's dialog (required)
    const wchar_t* pszName;    // panel title (required)
    int   dlgID;               // the FuncItem index that opens it
    UINT  uMask;               // DWS_* flags
    HICON hIconTab;            // optional tab icon
    const wchar_t* pszAddInfo; // optional extra tab text
    RECT  rcFloat;             // internal: last floating rect
    int   iPrevCont;           // internal: previous container
    const wchar_t* pszModuleName; // REQUIRED: the plugin DLL file name
};
```

- `uMask` bits: `DWS_ICONTAB`, `DWS_ICONBAR` (unsupported upstream),
  `DWS_ADDINFO`, `DWS_USEOWNDARKMODE`; the high word carries the
  default container: `CONT_LEFT/RIGHT/TOP/BOTTOM << 28`, or
  `DWS_DF_FLOATING` (`0x80000000`).
- Dock containers are numbered: left 0, right 1, top 2, bottom 3.
- The host re-parents `hClient` into a container window, sizes it
  with `WM_SIZE`, and sends `WM_NOTIFY` to `hClient` with
  `DMN_DOCK`/`DMN_FLOAT` (code = `MAKELONG(DMN_*, container)`) when
  the dock state changes, plus `DMN_SWITCHIN`/`DMN_SWITCHOFF` when
  the tab becomes active/inactive, `DMN_CLOSE` before a panel is
  closed (the plugin may veto), and `DMN_FLOATDROPPED` after a
  floating drop.
- Dock state persists across sessions keyed by
  `pszModuleName` + `dlgID`, including container, visibility, and
  floating rect.
- `NPPM_DMMSHOW` / `NPPM_DMMHIDE` / `NPPM_DMMVIEWOTHERTAB` /
  `NPPM_DMMGETPLUGINHWNDBYNAME` manage visibility and lookup.
- Modeless dialogs (non-docked) register via
  `NPPM_MODELESSDIALOG` with `MODELESSDIALOGADD`/`REMOVE` so the host
  routes keyboard messages (TAB, accelerators) to them while they
  own focus.

### 2.5 Notifications a plugin can receive

`SCNotification` (upstream layout, all fields present, unused fields
zeroed):

```c
struct SCNotification {
    NMHDR       nmhdr;      // hwndFrom, idFrom, code
    Sci_Position position;  // byte position
    int ch, modifiers;      // character, keyboard/mouse modifiers
    int modificationType;   // SC_MOD_* flags
    const char* text;
    Sci_Position length, linesAdded;
    int message; uptr_t wParam; sptr_t lParam;   // SCN_MACRORECORD
    Sci_Position line;
    int foldLevelNow, foldLevelPrev;
    int margin, listType, x, y, token;
    Sci_Position annotationLinesAdded;
    int updated;            // SC_UPDATE_* bits (SCN_UPDATEUI)
    int listCompletionMethod;
    int characterSource;    // SCN_CHARADDED input source (Scintilla 5)
};
```

(The host allocates this struct, so the mirror must carry the full
reference field order — including the trailing `characterSource` — to
160 bytes on x64: plugins may copy the whole struct, and a short
allocation would let a plugin read or write past the end. Fields a
given notification does not use are zeroed before delivery; only the
fields up to `listCompletionMethod` are ever non-zero today, but the
size and offsets are the full reference layout.)

Event sources and `nmhdr` conventions:

- `NPPN_*` (1000+): `hwndFrom` = the main window, `idFrom` = BufferID
  or 0; `NPPN_READONLYCHANGED` uses `hwndFrom` = BufferID and
  `idFrom` = status flags; `NPPN_SHORTCUTREMAPPED` uses
  `hwndFrom` = `ShortcutKey*` and `idFrom` = the command ID.
- `SCN_*` (2000+): `hwndFrom` = the sending view's Scintilla handle,
  `idFrom` = the control ID.
- One delivery quirk with real-world impact: by default the host
  forwards `SCN_MODIFIED` to plugins only for the insert, delete,
  undo, redo, and change-indicator flag bits. A plugin opts into more
  flags exactly once via `NPPM_ADDSCNMODIFIEDFLAGS`. Since the
  8.6.4 reference, replace-all operations no longer stream
  `SCN_MODIFIED` at all; plugins listen for `NPPN_GLOBALMODIFIED`
  instead.

## 3. Compatibility surface and coverage tiers

### 3.1 Inventory

| Surface | Count | Owner in our stack |
| --- | --- | --- |
| `SCI_*` messages | 829 defined; 820 implemented by `notepadrust-edit` | engine `Editor::dispatch` |
| `SCN_*` editor notifications | 32 | engine event queue + app surface synthesis |
| `NPPM_*` application messages | 118 (incl. the 12-message RUNCOMMAND_USER family) | bridge NPPM gateway |
| `NPPN_*` application notifications | 32 (plus the `NPPN_FIRST` base) | bridge notification pump |
| Docking messages | 6 `NPPM_DMM*` + 13 `DMM_*` + 6 `DMN_*` | bridge dock host |

### 3.2 Tier definitions

| Tier | Meaning | Ship gate |
| --- | --- | --- |
| **P0** | Required for the most common plugins (text tools, converters, snippets, search add-ons) to function correctly | Milestones M1–M4 |
| **P1** | Required for docking-panel plugins, plugin-to-plugin messaging, guest editors, foreign lexers | M5–M6 |
| **P2** | Cosmetic or niche (dark-mode helpers, toolbar icons, doc-list tweaks, sessions) | M7 |
| **OUT** | Not offered in v1, returns the documented failure value | documented per item |

The rule for an unsupported `NPPM` message: return the value the
reference documentation defines for failure (usually `FALSE`/`0`/`-1`),
never crash, and log to the bridge diagnostics log at first use so
coverage gaps are observable in the field.

### 3.3 NPPM coverage matrix

Legend: P0/P1/P2/OUT as above; "map" names the owning component.

#### Documents, buffers, views

| Message | Tier | Notes / mapping |
| --- | --- | --- |
| `NPPM_GETCURRENTBUFFERID` | P0 | BufferID registry handle for the active document |
| `NPPM_GETBUFFERIDFROMPOS` | P0 | (index, view) → BufferID via host view model |
| `NPPM_GETPOSFROMBUFFERID` | P0 | view in the two high bits, index in the low 30 |
| `NPPM_GETFULLPATHFROMBUFFERID` | P0 | two-call string protocol |
| `NPPM_GETCURRENTSCINTILLA` | P0 | writes 0/1 for the focused view's handle |
| `NPPM_GETCURRENTVIEW` | P0 | 0 or 1 |
| `NPPM_GETCURRENTDOCINDEX` | P0 | −1 when the view is hidden |
| `NPPM_GETNBOPENFILES` | P0 | 0/1/2 = all / main / sub |
| `NPPM_ACTIVATEDOC` | P0 | (view, index) activates a tab |
| `NPPM_SWITCHTOFILE` | P0 | path → activate or open |
| `NPPM_DOOPEN` | P0 | open (or activate) a path |
| `NPPM_RELOADBUFFERID` / `NPPM_RELOADFILE` | P0 | optional user alert param |
| `NPPM_SAVECURRENTFILE` / `NPPM_SAVEALLFILES` / `NPPM_SAVEFILE` / `NPPM_SAVECURRENTFILEAS` | P0 | atomic save path in `npp-core` |
| `NPPM_MAKECURRENTBUFFERDIRTY` | P0 | mark the tab dirty |
| `NPPM_GETBUFFERLANGTYPE` / `NPPM_SETCURRENTLANGTYPE` / `NPPM_SETBUFFERLANGTYPE` | P0 | LangType ↔ `npp-core` language table |
| `NPPM_GETBUFFERENCODING` / `NPPM_SETBUFFERENCODING` | P0 | UniMode mapping via `encode-detect` + `npp-core` encoding |
| `NPPM_GETBUFFERFORMAT` / `NPPM_SETBUFFERFORMAT` | P0 | EolType 0/1/2/3 |
| `NPPM_ENCODESCI` / `NPPM_DECODESCI` | P1 | view-scoped convert to UTF-8 / ANSI |
| `NPPM_SETUNTITLEDNAME` | P1 | rename an untitled tab |
| `NPPM_GETTABCOLORID` | P2 | tab color id query |
| `NPPM_TRIGGERTABBARCONTEXTMENU` | P2 | opens the tab context menu |
| `NPPM_GETOPENFILENAMES*_DEPRECATED` | OUT | returns 0; the buffer-id family replaces them |

#### Convenience getters (RUNCOMMAND_USER family)

| Message | Tier | Notes |
| --- | --- | --- |
| `NPPM_GETFULLCURRENTPATH` / `NPPM_GETFILENAME` / `NPPM_GETNAMEPART` / `NPPM_GETEXTPART` / `NPPM_GETCURRENTDIRECTORY` | P0 | two-call string protocol over the active tab |
| `NPPM_GETCURRENTWORD` / `NPPM_GETCURRENTLINESTR` / `NPPM_GETFILENAMEATCURSOR` | P0 | engine word/line queries |
| `NPPM_GETNPPDIRECTORY` / `NPPM_GETNPPFULLFILEPATH` | P0 | process image location |
| `NPPM_GETCURRENTLINE` / `NPPM_GETCURRENTCOLUMN` | P0 | caret line / column (1-based column, 0-based line, as documented) |

#### Application, UI, and shell

| Message | Tier | Notes |
| --- | --- | --- |
| `NPPM_GETNPPVERSION` | P0 | emulated version (Section 5.5); `HIWORD` major, `LOWORD` minor per the padding flag |
| `NPPM_GETWINDOWSVERSION` | P0 | mapped to `winVer` from the real OS version |
| `NPPM_GETMENUHANDLE` | P0 | returns a synthesized `HMENU` for `NPPPLUGINMENU` (built from our menu model); `NPPMAINMENU` P2 |
| `NPPM_MENUCOMMAND` | P0 | runs an application command by `menuCmdID` (mapped subset, documented) |
| `NPPM_SETSTATUSBAR` | P0 | six status fields (0–5) |
| `NPPM_HIDETABBAR` / `NPPM_ISTABBARHIDDEN` | P1 | tab bar visibility |
| `NPPM_HIDETOOLBAR` / `NPPM_ISTOOLBARHIDDEN` / `NPPM_HIDEMENU` / `NPPM_ISMENUHIDDEN` / `NPPM_HIDESTATUSBAR` / `NPPM_ISSTATUSBARHIDDEN` | P1 | chrome visibility, returns the previous state |
| `NPPM_GETPLUGINSCONFIGDIR` | P0 | our per-user plugin config directory |
| `NPPM_GETPLUGINHOMEPATH` | P0 | the `plugins` root we scan |
| `NPPM_GETNPPSETTINGSDIRPATH` | P1 | active settings directory |
| `NPPM_GETCURRENTCMDLINE` | P1 | our command line |
| `NPPM_GETNATIVELANGFILENAME` / `NPPM_GETCURRENTNATIVELANGENCODING` | P2 | localization: English/0 defaults |
| `NPPM_GETSETTINGSONCLOUDPATH` | OUT | 0 (no cloud settings) |
| `NPPM_DISABLEAUTOUPDATE` | P2 | pauses the `npp-updater` schedule |
| `NPPM_GETAPPDATAPLUGINSALLOWED` | P0 | reflects our user-plugin-tree policy |
| `NPPM_ISDARKMODEENABLED` / `NPPM_GETDARKMODECOLORS` / `NPPM_DARKMODESUBCLASSANDTHEME` | P2 | theme system mapping |
| `NPPM_ISAUTOINDENTON` | P2 | preferences query |
| `NPPM_SETSMOOTHFONT` / `NPPM_SETEDITORBORDEREDGE` | P2 | editor appearance settings |
| `NPPM_SETLINENUMBERWIDTHMODE` / `NPPM_GETLINENUMBERWIDTHMODE` | P2 | gutter width mode |
| `NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR` / `NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR` | P2 | theme colors in `0x00bbggrr` |
| `NPPM_GETTOOLBARICONSETCHOICE` | P2 | icon-set id |
| `NPPM_SHOWDOCLIST` / `NPPM_ISDOCLISTSHOWN` / `NPPM_DOCLISTDISABLEEXTCOLUMN` / `NPPM_DOCLISTDISABLEPATHCOLUMN` | P2 | document list panel |
| `NPPM_LAUNCHFINDINFILESDLG` | P1 | opens our Find in Files dialog prefilled |

#### IDs, allocation, and plugin-to-plugin

| Message | Tier | Notes |
| --- | --- | --- |
| `NPPM_ALLOCATECMDID` | P0 | the 23000–24999 allocator, `start` out-param |
| `NPPM_ALLOCATEMARKER` | P0 | marker ids from 16 |
| `NPPM_ALLOCATEINDICATOR` | P0 | indicator ids from 7 |
| `NPPM_GETBOOKMARKID` | P1 | our bookmark marker id |
| `NPPM_MSGTOPLUGIN` | P1 | `CommunicationInfo` routed by module name |
| `NPPM_SETMENUITEMCHECK` | P0 | check state for a plugin command |
| `NPPM_GETSHORTCUTBYCMDID` / `NPPM_REMOVESHORTCUTBYCMDID` | P1 | shortcut table |
| `NPPM_ADDSCNMODIFIEDFLAGS` | P0 | notification mask widening (once per plugin) |
| `NPPM_ADDTOOLBARICON_FORDARKMODE` (`_DEPRECATED` variant too) | P2 | toolbar icon registration |
| `NPPM_GETCURRENTMACROSTATUS` | P2 | macro recorder state |
| `NPPM_GETEXTERNALLEXERAUTOINDENTMODE` / `SETEXTERNALLEXERAUTOINDENTMODE` | P2 | external lexer indent policy |

#### Editors, lexers, and docking

| Message | Tier | Notes |
| --- | --- | --- |
| `NPPM_CREATESCINTILLAHANDLE` | P1 | guest editor: a fresh hidden bridge HWND backed by a dedicated engine `Editor` |
| `NPPM_DESTROYSCINTILLAHANDLE_DEPRECATED` | P1 | no-op returning `TRUE` (reference behavior) |
| `NPPM_CREATELEXER` | P1 | `syntax-capi` `CreateLexer`-equivalent for foreign and first-party lexers |
| `NPPM_GETLANGUAGENAME` / `NPPM_GETLANGUAGEDESC` | P1 | two-call protocol, our language table |
| `NPPM_GETNBUSERLANG` | OUT | 0 in v1 (no user-defined languages) |
| `NPPM_DMMREGASDCKDLG` | P1 | docking registration (Section 5.7) |
| `NPPM_DMMSHOW` / `NPPM_DMMHIDE` / `NPPM_DMMUPDATEDISPINFO` / `NPPM_DMMVIEWOTHERTAB` / `NPPM_DMMGETPLUGINHWNDBYNAME` | P1 | dock panel management |
| `NPPM_MODELESSDIALOG` | P1 | register/unregister for keyboard routing |
| `NPPM_SAVESESSION` / `NPPM_LOADSESSION` / `NPPM_SAVECURRENTSESSION` / `NPPM_GETNBSESSIONFILES` / `NPPM_GETSESSIONFILES` | P2 | our session store format |

### 3.4 SCI coverage by family

The engine implements 820 of 829 upstream messages with upstream
semantics. The bridge adds nothing to those semantics; it adds
*marshaling* (raw pointers ↔ `MessageIO`) and *liveness* (widget
sync, Section 5.4). Family-level notes:

| Family (SCI range) | Examples | Bridge tier | Notes |
| --- | --- | --- | --- |
| Text buffer (2000s) | `GETTEXT`, `GETLENGTH`, `INSERTTEXT`, `APPENDTEXT`, `DELETERANGE`, `GETCHARAT`, `GETLINE` | P0 | engine-native |
| Positions/lines (2100s/2600s) | `POSITIONFROMLINE`, `LINEFROMPOSITION`, `GETLINECOUNT`, `TEXTRANGE`, `GETSELTEXT` | P0 | engine-native; byte positions |
| Selection/caret (2600s) | `GETCURRENTPOS`, `SETSEL`, `GETSELECTIONS`, multiple-selection family | P0 | engine-native |
| Undo (2000s) | `UNDO`, `REDO`, `CANUNDO`, `BEGINUNDOACTION` | P0 | engine-native |
| Search/target (2600s) | `SEARCHINTARGET`, `SETTARGETRANGE`, `REPLACE TARGET`, `FINDTEXT` (struct) | P0 | engine-native (flags are upstream) |
| Markers/margins (2200s) | `MARKERADD`, `MARKERDEFINE`, `SETMARGINWIDTHN`, `MARGINCOUNT` | P0 | engine state + renderer mapping |
| Indicators (2500s) | `INDICATORFILLRANGE`, `INDICSETSTYLE` | P0 | engine state + renderer mapping |
| Folding (2200s/2600s) | `SETFOLDLEVEL`? (engine stores), `FOLDLINE`, `FOLDCHILDREN`, `GETFOLDLEVEL`? | P0/P1 | via engine fold levels + app fold UI |
| Styles/lexing (2400s/4000s) | `STYLESETFORE`, `GETSTYLEAT`, `SETLEXERLANGUAGE`, `SETKEYWORDS`, `SETPROPERTY` | P1 | style *writes* are theme-owner; queries engine-native; lexer family routes to `notepadrust-syntax` |
| Autocomplete/calltips (2100s) | `AUTOCSHOW`, `AUTOCACTIVE`, `CALLTIPSHOW` | P1 | engine state + app completion UI |
| Commands (2300s) | key command family (`LINEDOWN`, `CHARLEFT`, …) | P0 | engine command semantics; UI feedback through the app surface |
| View state (2500s/2600s) | `SETZOOM`, `SETWRAPMODE`, `SCROLLCARET`, `SETFIRSTVISIBLELINE` | P1 | engine stores; app renders |
| Direct access | `GETDIRECTPOINTER`, `GETDIRECTSTATUSPOINTER` | P1 | direct-access adapter (Section 5.10) |
| Macro record | `STARTRECORD`/`STOPRECORD` | P1 | engine-native, notifications forwarded |
| Printing (2900s) | `SETPRINTMAGNIFICATION` etc. | OUT | stored no-ops |
| `SCI_SETILEXER` (4033) | pointer handoff | P1 | wrapped pointer from our own `NPPM_CREATELEXER` registry (Section 5.9) |

### 3.5 Notification matrix

#### NPPN (application), all delivered with `beNotified`

| Notification | Tier | Synthesized from |
| --- | --- | --- |
| `NPPN_READY` | P0 | app startup complete (after menu build) |
| `NPPN_TBMODIFICATION` | P1 | toolbar construction moment |
| `NPPN_FILEBEFOREOPEN` / `NPPN_FILEOPENED` / `NPPN_FILEBEFORELOAD` / `NPPN_FILELOADFAILED` | P0 | document open workflow |
| `NPPN_FILEBEFORESAVE` / `NPPN_FILESAVED` | P0 | save workflow |
| `NPPN_FILEBEFORECLOSE` / `NPPN_FILECLOSED` | P0 | close workflow |
| `NPPN_BUFFERACTIVATED` | P0 | tab activation |
| `NPPN_LANGCHANGED` | P0 | language switch |
| `NPPN_WORDSTYLESUPDATED` | P2 | theme dialog apply |
| `NPPN_SHORTCUTREMAPPED` | P1 | shortcut editor |
| `NPPN_READONLYCHANGED` | P0 | read-only or dirty flag change |
| `NPPN_DOCORDERCHANGED` | P1 | tab drag reorder |
| `NPPN_SHUTDOWN` / `NPPN_BEFORESHUTDOWN` / `NPPN_CANCELSHUTDOWN` | P0 | app shutdown sequence |
| `NPPN_DARKMODECHANGED` | P2 | theme switch |
| `NPPN_GLOBALMODIFIED` | P1 | bulk replace (replace-all) |
| `NPPN_CMDLINEPLUGINMSG` | P2 | `-pluginMessage` argument |
| `NPPN_EXTERNALLEXERBUFFER` | P1 | foreign lexer applied |
| `NPPN_SNAPSHOTDIRTYFILELOADED` / file rename/delete family | OUT | no snapshot/rename-delete features in v1 |

#### SCN (editor)

| Notification | Tier | Source |
| --- | --- | --- |
| `SCN_MODIFIED` | P0 | engine modification queue, default 5-flag filter, `NPPM_ADDSCNMODIFIEDFLAGS` widening, batched |
| `SCN_CHARADDED` | P0 | caret insertion events from the app surface |
| `SCN_SAVEPOINTREACHED` / `SCN_SAVEPOINTLEFT` | P0 | document dirty-state transitions |
| `SCN_UPDATEUI` | P0 | coalesced per user action; `SC_UPDATE_*` bits |
| `SCN_MODIFYATTEMPTRO` | P0 | edit attempt on a read-only document |
| `SCN_KEY`, `SCN_DOUBLECLICK`, `SCN_MARGINCLICK`, `SCN_MARGINRIGHTCLICK` | P1 | input events on the editor surface |
| `SCN_STYLENEEDED` | OUT (v1) | our styling is engine-driven, not container-driven; documented difference |
| `SCN_MACRORECORD` | P1 | engine record queue |
| `SCN_AUTOC*`, `SCN_USERLISTSELECTION` | P1 | completion events |
| `SCN_ZOOM`, `SCN_FOCUSIN`/`OUT`, `SCN_DWELL*`, `SCN_HOTSPOT*`, `SCN_INDICATOR*`, `SCN_NEEDSHOWN`, `SCN_PAINTED`, `SCN_URIDROPPED` | P1/P2 | per-feature integration |
| `SCN_CALLTIPCLICK` | P2 | call tip UI |

## 4. Architecture

### 4.1 Crate layout

One new workspace crate, `npp-plugin-bridge`, plus a small amount of
app-side integration. The bridge owns everything Windows- and
plugin-specific; the application implements one trait.

| Module | Responsibility | Platform |
| --- | --- | --- |
| `abi` | `#[repr(C)]` structures, calling conventions, message constants, struct-offset tables | portable (unit-tested everywhere) |
| `marshal` | pointer/string marshaling: the two-call string protocol, `wchar_t` ↔ UTF-8, buffer truncation rules, `Sci_TextRange`/`Sci_TextToFind` struct IO | portable |
| `host` | plugin discovery, PE check, `LoadLibraryEx`, export resolution, the load protocol, command ID allocation, exception guards | Windows |
| `sink` | the HWND registry and the window procedures: main-window subclass, `SciCompat` window class, guest editors | Windows |
| `sci` | the Scintilla gateway: `SendMessage` → `Editor::dispatch` translation, live-state sync, view/buffer routing | portable core, Windows shell |
| `nppm` | the NPPM gateway: message dispatch onto host services, BufferID registry, version emulation | portable core |
| `notify` | the notification pump: event sources → `SCNotification` synthesis, batching, per-plugin copy delivery, shutdown gating | portable |
| `dock` | docking protocol: panel registry, native hosting, DMN notifications, persistence | Windows |
| `menu` | `FuncItem` → menu model, check states, shortcuts | portable |
| `guest` | guest Scintillas (plugin-owned editors) and the foreign-lexer adapter | Windows |
| `direct` | the `IDocument`-shaped direct-access vtable over the engine | Windows |
| `interop` | the `BridgeHost` trait and DTOs the application implements | portable |

The workspace sets `unsafe_code = "forbid"`. The bridge crate
**declares its own lint table** — `[lints.rust] unsafe_code = "deny"`
with `#[allow(unsafe_code)]` on exactly four modules (`host`, `sink`,
`guest`, `direct`) where raw FFI is unavoidable, each unsafe block
carrying a safety comment. No other crate in the workspace relaxes
the forbid. This is the isolation pattern the repository's policy
requires: justified, isolated, and documented.

Windows-only code lives behind `#[cfg(windows)]` so the portable
modules (`abi`, `marshal`, `sci`, `nppm`, `notify`, `menu`,
`interop`) compile and are tested on Linux CI too.

### 4.2 Window topology and message flow

```
   Notepad (GPUI main window, one HWND created by GPUI)
   ┌──────────────────────────────────────────────────────┐
   │  npp_main_proc  (subclassed onto the GPUI window)    │
   │  ─ handles NPPM_* / RUNCOMMAND_USER ranges           │
   │  ─ handles WM_COMMAND in 22000–24999 → run _pFunc    │
   │  ─ relays every message to each plugin messageProc   │
   │  ─ else → original GPUI window procedure             │
   │                                                      │
   │  [hidden children, class "NotepadSciCompat"]         │
   │   ├─ hwnd_sci_main    → view 0 (primary editor)      │
   │   └─ hwnd_sci_second  → view 1 (split pane)          │
   │                                                      │
   │  [dock panel hosts, WS_CHILD, visible when docked]   │
   │   ├─ panel_host #1  ← SetParent(plugin hClient)      │
   │   └─ ... positioned over GPUI-reserved placeholder   │
   │                                                      │
   │  [guest editors, class "NotepadSciCompat", hidden]   │
   │   └─ one HWND + one engine Editor per                │
   │      NPPM_CREATESCINTILLAHANDLE request             │
   └──────────────────────────────────────────────────────┘
```

The three `NppData` HWNDs are real: the GPUI main window handle, and
two hidden child windows we create. A plugin's
`SendMessage(_scintillaMainHandle, SCI_*)` therefore lands in a
genuine `WndProc` on the UI thread — Windows itself provides the
cross-thread marshaling, the blocking semantics, and the reentrancy
a plugin expects. No plugin-visible behavior depends on GPUI
internals.

The `SciCompat` windows are real `WS_CHILD` windows (hidden, zero
size until needed) rather than message-only windows, because plugins
in the wild call `GetParent`, `GetWindowRect`, and occasionally
subclass the editor handle; real children behave sanely for all
three.

Message flow, one `SCI_INSERTTEXT` end to end:

```
plugin thread or UI thread
  SendMessage(hwnd_sci_main, SCI_INSERTTEXT, len, ptr)
    → SciCompat WndProc (UI thread)
      → sci::route(view 0)
        → live-state sync: widget→engine mirror if stale
        → Editor::dispatch(SCI_INSERTTEXT, len, 0, io)   // io reads the plugin's buffer
        → drain engine events
        → engine→widget patch apply through BridgeHost
        → notify::publish(SCN_MODIFIED, …) → beNotified copies
    → LRESULT back to SendMessage caller
```

### 4.3 The host application contract

The application side of the bridge is one trait plus registration
calls. Nothing else in the application learns that plugins exist.

```rust
/// The application services the bridge drives. Implemented by the
/// app shell; every method runs on the UI thread.
pub trait BridgeHost {
    // --- Views and documents ------------------------------------
    /// The active tab of `view`, as the bridge's opaque document key.
    fn active_document(&self, view: ViewId) -> Option<DocKey>;
    /// All tabs of `view`, in tab-bar order (used by GETNBOPENFILES,
    /// GETBUFFERIDFROMPOS, GETCURRENTDOCINDEX…).
    fn documents(&self, view: ViewId) -> Vec<DocKey>;
    /// Resolve a DocKey for display: full path or untitled title.
    fn document_info(&self, key: DocKey) -> Option<DocInfo>;
    /// Activate a tab; returns success.
    fn activate_document(&mut self, view: ViewId, index: usize) -> bool;
    /// Open a file (or activate it if already open); returns success.
    fn open_file(&mut self, path: &Path) -> bool;
    /// Save: current, all, a specific path, save-as(-copy).
    fn save(&mut self, scope: SaveScope) -> bool;
    /// Reload a document from disk (alert flag honored by the app).
    fn reload(&mut self, key: DocKey, alert: bool) -> bool;
    /// Language, encoding, EOL format get/set.
    fn buffer_lang(&self, key: DocKey) -> Option<LangType>;
    fn set_buffer_lang(&mut self, key: DocKey, lang: LangType) -> bool;
    fn buffer_encoding(&self, key: DocKey) -> Option<UniMode>;
    fn set_buffer_encoding(&mut self, key: DocKey, mode: UniMode) -> bool;
    fn buffer_format(&self, key: DocKey) -> Option<EolType>;
    fn set_buffer_format(&mut self, key: DocKey, format: EolType) -> bool;
    /// Mark a tab dirty / read-only state / dirty query.
    fn set_dirty(&mut self, key: DocKey, dirty: bool) -> bool;
    fn read_only(&self, key: DocKey) -> Option<bool>;
    fn set_read_only(&mut self, key: DocKey, ro: bool) -> bool;

    // --- The live editor surface (see 5.4) -----------------------
    /// Subscribe to incremental edits of `view`'s widget.
    fn on_widget_edits(&mut self, view: ViewId, sink: WidgetEditSink);
    /// Push engine-originated patches into the widget and refresh.
    fn apply_patches(&mut self, view: ViewId, patches: &[TextPatch]);
    /// Snapshot selection/caret for mirror sync.
    fn selection(&self, view: ViewId) -> SelectionSnapshot;
    fn set_selection(&mut self, view: ViewId, sel: SelectionSnapshot);
    /// Scroll / zoom / wrap requests that the engine stores but the
    /// app renders.
    fn scroll_caret(&mut self, view: ViewId);
    fn set_viewport(&mut self, view: ViewId, vp: ViewportRequest);

    // --- UI services ---------------------------------------------
    fn set_statusbar(&mut self, field: StatusField, text: &str) -> bool;
    fn run_command(&mut self, cmd: AppCommand) -> bool;   // NPPM_MENUCOMMAND
    fn menu_handle(&mut self, which: MenuHandle) -> isize; // synthesized HMENU
    fn is_visible(&self, chrome: Chrome) -> bool;
    fn set_visible(&mut self, chrome: Chrome, show: bool) -> bool;
    fn theme_colors(&self) -> ThemeColors;                 // 0x00bbggrr values
    fn launch_find_in_files(&mut self, dir: Option<&str>, filter: Option<&str>);

    // --- Events the app raises into the pump ---------------------
    fn events(&mut self) -> Vec<HostEvent>;   // drained by the pump each idle
}
```

`DocKey` is a generation-stamped handle the app mints; the bridge's
BufferID registry (Section 5.5) is a one-to-one mapping between
BufferID values and `DocKey`s. The app-side implementation is a thin
adapter over `AppShell`, `npp-core`, and `npp-settings` services —
all the operations already exist as application features; the trait
exists so the bridge never depends on GPUI types.

### 4.4 Threading and concurrency model

- **One UI thread owns everything.** Plugin callbacks
  (`setInfo`, `_pFunc`, `beNotified`, `messageProc`) are invoked on
  the UI thread, exactly as in the reference. Worker threads inside
  a plugin that call `SendMessage` are marshaled onto the UI thread
  by Windows itself — the blocking `SendMessage` semantics the
  plugin expects come for free because the HWNDs are real.
- **No locks across plugin calls.** The bridge never holds a borrow
  or lock of application state while calling into a plugin: state is
  snapshotted (or accessed through GPUI `Entity::update` closures
  that complete before the call), the plugin is invoked, and results
  are written back in a new closure. Reentrancy (a plugin sending
  messages from inside `beNotified`) re-enters the dispatch path
  cleanly because every dispatch re-derives its state.
- **Plugin load and file scanning happen off the UI thread** where
  they are pure I/O (directory enumeration, PE header reads);
  `LoadLibrary` and all export calls still run on the UI thread.
- **The notification pump runs after each interaction batch**, not
  per keystroke: editor change events accumulate and are delivered
  coalesced on the idle tick (or immediately for synchronous
  plugin-initiated edits, since the plugin is already on the UI
  thread and expects to observe its own effects via `beNotified`
  reentrancy — the reference behaves the same way).

### 4.5 Unicode and data conversion rules

- All plugin-facing strings are UTF-16 (`wchar_t*`); the app and
  engines are UTF-8. Conversion happens exactly once, at the
  `marshal` boundary, with lossless checks: an unpaired surrogate or
  over-long conversion is an error, returned as the message's
  documented failure value, never a lossy rewrite.
- SCI text parameters/results are UTF-8 bytes, NUL-terminated into
  the caller's buffer when there is room (the engine's `MessageIO`
  already implements the truncation rules).
- `Sci_Position` is `intptr_t` (byte offsets). The app's rope is
  char-indexed; **byte offsets are the bridge's canonical exchange
  unit** and all conversions go through the engine's own byte-based
  document — the engine *is* the byte-position authority, which
  eliminates a whole class of off-by-N bugs at UTF-8 boundaries.

## 5. Component design

### 5.1 `abi` — the wire format

Every struct the plugin can see is mirrored `#[repr(C)]`, and every
mirror is locked by a layout test that asserts `size_of` and each
field offset against the values the reference compiler produces.
The authoritative values come from the reference headers themselves
(field order, widths of `HWND`/`UINT_PTR`/`Sci_Position` on x64);
the tests hard-code the x64 numbers so a struct change cannot slip
in silently:

| Struct | Size (x64) | Locks |
| --- | --- | --- |
| `NppData` | 24 | three HWNDs, order fixed |
| `FuncItem` | 152 | name[64] × 2 + fn ptr + int + bool + pad + ptr |
| `ShortcutKey` | 4 | three bools + `UCHAR` |
| `SCNotification` | 160 (full reference layout) | field order through `characterSource` |
| `DockedWidgetData` | 72 | exact field order incl. `RECT` and both string pointers |
| `CommunicationInfo` | 24 | `long` + two pointers |
| `Sci_CharacterRange`, `Sci_TextRange`, `Sci_TextToFind` | 16/24/40 | position pairs, `lpstrText` handling |
| `toolbarIconsWithDarkMode` | 24 | three GDI handles |

Message constants live in one `constants` module generated from the
reference headers by a checked-in script (`tools/gen_constants.py`)
so the numbers are facts, not transcriptions: the generator's output
is committed and a CI step re-runs it and diffs, failing on drift.
This covers `NPPM_*`, `NPPN_*`, `SCI_*` (the engine already carries
its own locked enum), `DMM_*`/`DMN_*`, `SC_MOD_*`, `SC_UPDATE_*`,
`LangType`, `UniMode`, `EolType`, `winVer`.

Calling conventions: plugin exports are `__cdecl` (x64 collapses to
the single calling convention; the declaration still documents
intent). `FuncItem::_pFunc` is a naked `void(*)()`.

### 5.2 `host` — the plugin manager

`PluginSet` is the bridge's root object:

```rust
pub struct PluginSet {
    plugins: Vec<Plugin>,          // load order = scan order (sorted by name)
    commands: Vec<PluginCommand>,  // cmd ID 22000 + i, flat across plugins
    alloc: DynamicAlloc,           // 23000–24999, markers, indicators
    npp_data: NppData,             // the three HWNDs
    shutdown_sent: bool,           // NPPN_SHUTDOWN gate
    mod_flag_masks: PerPluginMask, // widened SCN_MODIFIED masks
}

struct Plugin {
    module_path: PathBuf,
    module_name: String,           // "Plugin.dll" — the registry key
    display_name: String,          // getName() copy (owned, never borrowed)
    lib: HMODULE,                  // valid until unload
    funcs: Vec<FuncItemMirror>,    // owned copies: name, cmd id, shortcut
    exports: PluginExports,        // the five fn pointers
    loaded_from_appdata: bool,
}

struct FuncItemMirror {           // owned mirror of the plugin's array
    name: String,                 // copied at load; re-read on menu refresh
    cmd_id: u32,
    separator: bool,              // _pFunc == NULL
    init_checked: bool,
    shortcut: Option<ShortcutKey>,
    func: Option<extern "C" fn()>,
}
```

Load protocol (Section 2.2) with the failure UX of the reference: a
load failure shows the plugin name and offers to remove the DLL from
the tree so the message does not recur. The `isUnicode` gate rejects
ANSI plugins before `setInfo`.

Plugin exceptions: the bridge cannot catch C++ exceptions in Rust.
Every plugin callback runs inside `npp_seh_guard` — a tiny
MSVC-compiled shim (`host/sehguard.c`, built by CI) that wraps the
call in `__try/__except`, maps the faulting address to the plugin
module, reports "plugin X crashed in function Y" with the same
user-facing behavior as the reference (a message box naming the
plugin), then terminates. Non-plugin-address exceptions continue the
search to the default handler. Rust panics cannot occur in this path
(the bridge itself contains no `unwrap`); `panic = "abort"` remains
the workspace policy.

The command dispatch table is flat and stable:
`NPPM_ALLOCATECMDID` hands out from the same 23000–24999 pool the
reference uses, so a plugin's dynamically-created menu items get
`WM_COMMAND` ids that never collide with the 22000-based menu items
or the application's own command space.

### 5.3 `sink` — HWNDs and window procedures

**Main window subclass.** After GPUI creates the main window, the
bridge subclasses it with `SetWindowLongPtrW(GWLP_WNDPROC)`.
`npp_main_proc`:

1. `WM_COMMAND` with `LOWORD(wParam)` in `[22000, 23000)` → run the
   mapped plugin command (synchronous `_pFunc` call inside the SEH
   guard), return `TRUE` (no relay — the reference returns early for
   this range).
1b. `WM_COMMAND` with `LOWORD(wParam)` in `[23000, 25000)` → the
   dynamically allocated range: relay `WM_COMMAND` to every plugin's
   `messageProc` (the allocating plugin handles its own ids), return
   `TRUE` — the reference's exact behavior for this range.
2. Messages in the NPPM ranges (`NPPMSG … NPPMSG+119`,
   `RUNCOMMAND_USER …`) → `nppm::dispatch`, return its result, and
   relay to `messageProc`.
3. `WM_COMMAND` focus tracking that maps the focused SciCompat child
   to the current view (mirrors the reference's SCEN_SETFOCUS
   handling).
4. Otherwise: call the original procedure, then relay the message to
   every plugin's `messageProc` (the reference relays at the end of
   its procedure for every message that reaches the default path),
   and return the original result.

The subclass is installed once and removed before GPUI destroys the
window at shutdown, strictly after `NPPN_SHUTDOWN` delivery and
plugin unload.

**`SciCompat` windows.** A registered class, created as `WS_CHILD`
(hidden) windows of the main window. `WM_GETTEXT`/`WM_SETTEXT` are
not implemented (Scintilla does not implement them either). `WM_NOTIFY`
is *sent from* these windows (forwarded as beNotified events), never
received.

**Handle registry.** `SinkRegistry` maps HWND → `Target`:

```rust
enum Target {
    View(ViewId),                  // hwnd_sci_main / hwnd_sci_second
    GuestEditor(GuestId),          // NPPM_CREATESCINTILLAHANDLE
    DockContainer(ContainerId),    // DMN_ notification source
}
```

The registry is the only place raw HWNDs are interpreted; every
WndProc is a thin shim that looks up the target and calls into the
portable core (`sci` / `dock`), which keeps the unsafe surface
minimal and the logic testable without windows.

### 5.4 `sci` — the Scintilla gateway and the live-state strategy

This component answers the hardest question in the bridge: the
plugin's editor messages must operate on the *live, visible* text,
while the application's live text today lives in the GPUI editor
widget's rope, with engine documents materialized on demand. The
design has two phases with the same external contract.

#### The view stack

```rust
pub struct ScintillaView {
    id: ViewId,                       // Main | Sub
    engine: Editor,                   // the plugin-facing engine state
    buffer: Option<DocKey>,           // which document this view shows
    widget_ahead: bool,               // widget has edits not yet in engine
    pending_patches: Vec<TextPatch>,  // engine edits not yet in widget
    selection_mirror: SelectionSnapshot,
}
```

#### Widget → engine sync (forward)

The app subscribes the bridge to its editor widget's edit events
(the widget already emits `InputEdit` events; the split pane mirror
consumes the same stream today). Each edit is applied to the view's
engine `Editor` as an `SCI_INSERTTEXT`/`SCI_DELETERANGE` pair
*without* notification generation (the engine's undo collection is
suppressed during mirror sync; the widget is the transaction owner).
`widget_ahead` collapses to false after the batch. Selection and
caret are mirrored on demand from `BridgeHost::selection` right
before any plugin query that reads them.

#### Engine → widget sync (reverse)

After a plugin message mutates the engine document, the bridge drains
the engine's modification events and converts them into `TextPatch`
operations, then calls `BridgeHost::apply_patches`. Patches are
applied to the widget through its native range-edit API in one
transaction, so the widget's own undo coalescing matches the
engine's undo steps (see the undo rule below). The bridge then
pumps the coalesced `SCN_MODIFIED` notifications (Section 5.6) — the
plugin sees its own edit reflected immediately, and so does the
user.

#### The undo rule

Notepad++ plugins expect plugin edits to be undoable *as one step*
(when wrapped in `SCI_BEGINUNDOACTION`/`ENDUNDOACTION`) and to
compose with user edits. The engine's undo stack is the authority:
the mirror sync marks widget-originated edits as no-undo engine
steps (they already live in the widget's undo), and plugin-originated
engine undo steps are translated to widget patches on `SCI_UNDO`.
Milestone M2 contains the acceptance test for the three-way undo
interleave (user types, plugin edits, user hits Ctrl+Z twice → state
matches the reference).

#### Positions and encoding

The engine document is UTF-8, and `Sci_Position` values are byte
offsets into exactly that document — plugin positions need no
translation. The app's char-based rope interacts with the engine
only through patches, whose offsets are engine byte offsets; the
app-side adapter converts with its rope's own offset math (the
existing `line_start_offset`/`offset_to_point` APIs).

#### Phase B — engine-native views

The project's stated direction is that the engine document becomes
the single live representation ("one engine document per document").
When the editor widget renders from the engine directly, the mirror
machinery in this section collapses: `Editor::dispatch` becomes the
only path, `widget_ahead`/`pending_patches` disappear, and undo is
engine-native on both sides. The bridge's external contract
(`ScintillaView` behavior, message results, notifications) is
identical in both phases; only the internal sync strategy differs.
The milestone plan assumes Phase A ships the bridge; Phase B lands
as an application refactor tracked separately, and the bridge
deletes code rather than changes behavior when it arrives.

#### Dispatch mechanics

```rust
// sink.rs (Windows): the WndProc for SciCompat
unsafe extern "system" fn sci_proc(hwnd, msg, wparam, lparam) -> LRESULT {
    let bridge = bridge_from_hwnd(hwnd);
    let target = bridge.sink.lookup(hwnd);
    match target {
        Some(Target::View(view)) => {
            // Read text-bearing parameters BEFORE dispatch: some
            // messages carry input bytes at lparam (or wparam for
            // sized inputs); the reader copies them into the IO.
            let mut call = bridge.sci.prepare(view, msg, wparam, lparam);
            let result = bridge.sci.dispatch(view, msg, wparam, lparam, &mut call);
            // Write output buffers after dispatch (never while the
            // engine is borrowed).
            call.flush_outputs();
            bridge.sci.after_dispatch(view);
            result
        }
        Some(Target::GuestEditor(g)) => bridge.guest.dispatch(g, msg, wparam, lparam),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
```

The `prepare`/`flush_outputs` split is the crucial safety property:
no plugin pointer is dereferenced while the engine or app state is
mutably borrowed, and no pointer outlives the message. The reader
for each message id comes from a generated table keyed by the same
facts the engine's `MessageIO` uses (input-by-wparam vs
input-by-lparam, output-to-lparam, sized vs NUL-terminated).

**Per-message buffer conventions** (locked by tests, from the
upstream documented protocol):

- `SCI_GETTEXT(len, buf)`: copies min(len-1, doclen) bytes +
  terminator; returns the copied length.
- `SCI_GETSELTEXT(0, buf)`: returns the selected text length.
- `SCI_GETCURLINE(buf, len)`: same shape, current line.
- `SCI_GETLINE(line, buf)`: wparam = line; returns line length
  without the terminator; the buffer receives text + terminator.
- `SCI_TEXTRANGE(0, Sci_TextRange*)`: struct IO in place.
- `SCI_GETTARGET` and the styled-text family: the engine handles
  semantics; the marshal layer handles the pointers.
- `SCI_SEARCHINTARGET`, `SCI_FINDTEXT`: flags map to engine search
  flags 1:1 (upstream bit values).

### 5.5 `nppm` — the application gateway

A pure dispatch function over `&mut Bridge`:

```rust
pub fn dispatch(bridge: &mut Bridge, msg: u32, w: usize, l: isize) -> isize
```

Key sub-systems:

**BufferID registry.** `BufferId(u64)` values are minted
monotonically per document and *never reused within a session*.
`DocKey ↔ BufferId` is 1:1; a document shown in both panes (our
split view) has one BufferId — the reference behaves the same for a
cloned document. Closing a tab removes the mapping; a reopened file
gets a fresh id (the reference's buffer ids are pointer-valued and
equally single-shot).

**Version emulation.** `NPPM_GETNPPVERSION` returns the emulated
8.9.9.1 pair — `HIWORD` = 8, `LOWORD` = 991 (padding-insensitive
because the minor triplet has no trailing zero) — configurable in
preferences (`pluginBridge.emulatedNppVersion`) because plugins gate
features on it and the right value moves as our coverage grows. The emulated
value must never exceed the reference snapshot whose interface we
actually implement; the constant cites the snapshot version in a
comment and the conformance suite asserts the constant equals the
documented one.

**String protocol helper.** One generic implementation of the
two-call pattern:

```rust
fn out_wstr(call: &mut Call, produce: impl FnOnce() -> String) -> isize
```

First call (buffer NULL): returns the `wchar_t` count; second call:
copies, NUL-terminates, returns the count (`TRUE` for BOOL-typed
messages). Every NPPM string message routes through it, so the
protocol is uniform and tested once.

**Menu handle synthesis.** `NPPM_GETMENUHANDLE(NPPPLUGINMENU)`
returns an `HMENU` the bridge builds with the Win32 menu API from
its own plugin menu model — plugins use it to append their own
items via `AppendMenu`, and our synthesized menu makes those calls
real. `NPPMAINMENU` returns a synthesized read-only model of the
application menu (P2). The bridge refreshes the synthesized menu
lazily after model changes, and the GPUI "Plugins" menu renders from
the same model — both stay consistent because there is one source of
truth (`menu::Model`).

**Command execution.** `NPPM_MENUCOMMAND` maps a documented subset
of `menuCmdID` values (file/edit/search/view commands the app
already has) onto `BridgeHost::run_command`; unmapped ids return
`FALSE` with a diagnostic log entry. The mapped subset is generated
from the app's own command registry, so the mapping cannot drift
from reality.

### 5.6 `notify` — the notification pump

Sources → `SCNotification` synthesis → per-plugin copy delivery.

```rust
pub enum SourceEvent {
    EngineDoc { view: ViewId, events: Vec<DocModification> },
    EngineAutoc { view: ViewId, event: AutoCNotification },
    EngineMacroRecord { view: ViewId, step: MacroRecordNotification },
    WidgetInput { view: ViewId, kind: InputKind },   // CHARADDED, KEY, DOUBLECLICK…
    WidgetSelection { view: ViewId, sel: SelectionSnapshot },
    Host(HostEvent),                                  // NPPN_* from the app
    Savepoint { view: ViewId, dirty: bool },
    UpdateUi { view: ViewId, bits: u32 },
}
```

Rules, each locked by a test:

- **Batching.** Engine `DocModification`s from one message dispatch
  are coalesced into one `SCN_MODIFIED` per insert/delete run (the
  engine already coalesces runs); widget-originated edit events from
  one user action batch into one notification per run on the idle
  tick.
- **Default flag filter.** Only `INSERT | DELETE | UNDO | REDO |
  CHANGEINDICATOR` events are delivered unless a plugin widened the
  mask with `NPPM_ADDSCNMODIFIEDFLAGS` (per-plugin mask stored in
  the pump; the widening is idempotent, applied once, exactly as
  documented).
- **Replace-all.** Bulk app-level replaces emit
  `NPPN_GLOBALMODIFIED` and suppress `SCN_MODIFIED` streaming,
  matching the 8.6.4+ reference behavior.
- **`nmhdr` conventions.** Per Section 2.5: `SCN_*` carries the
  SciCompat HWND of the originating view; `NPPN_*` carries the main
  window. `idFrom` = BufferID for document events, 0 otherwise
  (except the documented exceptions in 2.5).
- **Copy-per-plugin.** Each `beNotified` call gets its own struct
  copy; a plugin writing into it cannot affect others.
- **Shutdown gate.** After `NPPN_SHUTDOWN` is delivered, the pump
  refuses all further publishes (the reference's
  `_noMoreNotification` rule).
- **Delivery is synchronous on the UI thread**, in plugin load
  order; a plugin sending messages from inside `beNotified` works
  (reentrant dispatch), and a plugin *modifying documents* from
  inside notifications re-enters patch application through the
  normal path. The pump guards against unbounded reentrancy with a
  depth counter that converts further publishes from the same origin
  to queued delivery (protecting against plugin feedback loops, a
  real-world failure mode the reference tolerates by luck).

**`SCN_CHARADDED`.** Synthesized from the widget's typed-character
classification (the app already distinguishes typed-character edits
from programmatic edits for macro recording; the same classifier
feeds the pump), with `ch` carrying the code unit per the reference
rule of one notification per input character.

### 5.7 `dock` — docking and the native panel host

The reference docking model is native Win32: the host re-parents the
plugin's dialog into a dock container window and sizes it. Our
application renders with GPUI, which owns the whole client area —
but native child HWNDs placed over GPUI content work (the classic
"airspace" pattern). The dock host therefore:

1. **Registers** a panel from `NPPM_DMMREGASDCKDLG`: validates
   `hClient`/`pszName`/`pszModuleName`, copies the strings it must
   own (`pszName`, `pszAddInfo`; `pszModuleName` is the persistence
   key), records `dlgID` → the plugin command that toggles it.
2. **Creates a panel host window** per registered panel: a real
   `WS_CHILD` window of the main window. The plugin's `hClient` is
   re-parented into the host window with `SetParent`, exactly as the
   reference does.
3. **Asks the application for layout**: the app exposes a
   `BridgePanelSlot` in its dock model (left/right/top/bottom strips
   and center-right tab groups, mirroring the reference's
   containers). GPUI renders a placeholder (title strip, close
   button, tab when shared) and reports the placeholder's pixel
   rect; the bridge calls `MoveWindow` on the panel host to match.
   The rect sync runs on every layout change (GPUI effect hook) and
   on panel show/hide — the panel visually behaves as a docked pane.
4. **Sends the docking notifications** to `hClient` as `WM_NOTIFY`
   with `NMHDR::hwndFrom` = the dock manager window and
   `code = MAKELONG(DMN_*, container)`: `DMN_DOCK`/`DMN_FLOAT` on
   state change, `DMN_SWITCHIN`/`DMN_SWITCHOFF` on tab activation,
   `DMN_CLOSE` before hiding a panel at shutdown (a non-zero return
   defers the close, as in the reference), `DMN_FLOATDROPPED` after
   a floating drop.
5. **Floating state**: a panel switched to float becomes an owned
   top-level window (`WS_OVERLAPPEDWINDOW`) at `rcFloat`, re-parenting
   `hClient` into it. Dragging between containers is host-driven
   (drag handle in the placeholder strip) and ends with the
   `DMN_DOCK`/`DMN_FLOAT` notifications.
6. **Persistence**: dock state (container, visibility, floating rect,
   tab order) is stored in our settings store keyed by
   `pszModuleName` + `dlgID` — the same key the reference persists —
   and restored at startup before `NPPN_READY`, so plugins observe
   their panel re-docked correctly on the next launch.

Sizing: on `WM_SIZE` of the host window the bridge sizes `hClient`
to the client rect (the reference does the same; dialogs written
against the reference expect this). `NPPM_DMMUPDATEDISPINFO`
re-reads `pszAddInfo` and refreshes the tab caption.

`NPPM_DMMGETPLUGINHWNDBYNAME(windowName, moduleName)` resolves over
the panel registry; `NPPM_DMMVIEWOTHERTAB(name)` activates the panel
with that title. Modeless (non-docked) dialogs registered with
`NPPM_MODELESSDIALOG` are tracked in a set: while a registered
dialog `IsWindowEnabled`, the app's keyboard pre-dispatch forwards
`WM_KEYDOWN`/accelerators through `IsDialogMessage` for that HWND —
the reference's reason for the API, reproduced with the same
registration calls.

### 5.8 `menu` — menus, shortcuts, and command routing

One model, two projections:

```rust
pub struct Model {
    plugins: Vec<PluginMenu>,         // ordered by plugin name
}
pub struct PluginMenu {
    name: String,                     // getName() caption
    items: Vec<MenuItem>,             // array order
}
pub struct MenuItem {
    caption: String,                  // re-read from FuncItem memory on refresh
    cmd_id: u32,                      // 22000 + running index
    checked: bool,                    // NPPM_SETMENUITEMCHECK target
    shortcut: Option<ShortcutKey>,
    separator: bool,
}
```

- The GPUI "Plugins" menu renders from `Model`; a menu click runs
  `PluginSet::run_command(cmd_id)` → `_pFunc` under the SEH guard.
- The synthesized `HMENU` (Section 5.5) is built from the same
  `Model`, so plugin-side `AppendMenu`/`CheckMenuItem` calls on the
  returned handle are folded back into the model by hooking the
  menu-object's message path (the handle is owned by a bridge menu
  window that reflects Win32 menu mutations into `Model`), and the
  GPUI menu re-renders. Both projections stay consistent because
  `Model` is the single truth.
- Shortcut registration: `FuncItem::_pShKey` entries become keymap
  bindings at load (mapped to the app's keymap system); conflicts
  follow the app's existing conflict resolution. `NPPN_SHORTCUTREMAPPED`
  is emitted when the user remaps one in the shortcut editor, with
  `hwndFrom` = a `ShortcutKey` pointer the plugin may read
  synchronously.
- `NPPM_SETMENUITEMCHECK` sets `MenuItem::checked`; the GPUI menu
  renders the check mark, and the synthesized HMENU reflects it.

### 5.9 `guest` — guest editors and foreign lexers

**Guest Scintillas.** `NPPM_CREATESCINTILLAHANDLE(parent)` creates a
hidden `SciCompat` window backed by its own engine `Editor`
(`GuestId`-keyed). Guest editors are plugin-owned surfaces: the
bridge dispatches their SCI traffic 1:1 into the engine with no
application sync, no notification fanning beyond `beNotified` for
the guest's own events (`hwndFrom` = the guest HWND), and no
interaction with views. This gives plugins fully functional embedded
editors (the engine is a complete editor) with our styling/undo
semantics. The plugin parents the HWND into its own dialog and
shows it; the engine keeps all state. Rendering of guest editors is
*not* provided in v1 — a guest editor window has no pixel content
(plugins that show guest editors to users are a documented gap until
the engine gains a native Win32 renderer, tracked as an open
question; the common plugin use — off-screen text processing — works
perfectly).

**Foreign lexers.** A plugin DLL may itself export the Lexilla
protocol (`GetLexerCount`/`GetLexerName`/`CreateLexer`). The loader
detects those exports at load, exactly as the reference's plugin
loader does. For each foreign lexer:

- `CreateLexer` returns a C++ `ILexer5*` (vtable object).
- The bridge's `foreign-lexer` adapter wraps that pointer into an
  Edit `LexerInstance` implementation: the adapter is the mirror
  image of the `syntax-cabi` crate — it calls *into* a foreign
  vtable (the layout is pinned by the same `ILexer.h` facts) and
  presents the host `Document` to the lexer through an
  `IDocument`-shaped vtable the adapter implements.
- The engine attaches the adapted lexer with `Editor::set_lexer`;
  `SCI_SETILEXER` on a guest/view then routes the wire pointer
  through the bridge's created-lexer registry (only pointers minted
  by `NPPM_CREATELEXER` or a detected plugin export are accepted;
  arbitrary pointers are rejected as invalid).
- First-party lexers are available through the same registry by
  name (`NPPM_CREATELEXER(L"cpp")` returns a wrapper around
  `notepadrust_syntax::create_lexer("cpp")`), and
  `SCI_SETLEXERLANGUAGE` routes by name to the first-party catalogue.
- `NPPN_EXTERNALLEXERBUFFER` is emitted when a foreign lexer becomes
  active on a document.

This keeps `notepadrust-syntax` the styling authority for built-in
languages while honoring plugin-provided lexers — no competing
engine, one attachment contract (`LexerInstance`).

### 5.10 `direct` — the direct-access adapter

Performance-minded plugins use `SCI_GETDIRECTPOINTER` to get an
`IDocument`-ish pointer and call its methods directly
(`SCI_GETDIRECTSTATUSPOINTER` similarly). The bridge implements an
`IDocument4`-shaped `#[repr(C)]` vtable object over the engine's
document operations:

| Direct method | Engine mapping |
| --- | --- |
| `GetCharAndPointer` equivalent (`CharacterAt`, `StyleAt`) | O(1) engine queries |
| `Length` | `SCI_GETLENGTH` |
| `GetLineRange` variants | line index math |
| `InsertString`/`DeleteChars`/`Undo`/`Redo`/`SavePoint` ops | same SCI paths (full sync + notifications fire) |
| `SetErrorStatus` | engine status |

Every mutating direct call goes through the same gateway as the
message (single choke point: no side door around notification and
widget sync). Pointer lifetime: the object lives as long as the
view's engine instance; `Release` is a no-op (the reference ties it
to the document lifetime too). The adapter is only handed out for
view and guest targets.

## 6. End-to-end sequences

### 6.1 Startup

```
app boots → GPUI window created
  bridge.attach(window):
    register SciCompat class
    create hwnd_sci_main / hwnd_sci_second (hidden children)
    subclass main window → npp_main_proc
  scan plugins tree (off-thread) → ordered load list
  for each plugin (UI thread, sehguard):
    PE check → LoadLibraryEx → isUnicode → setInfo(npp_data)
    → getName → getFuncsArray → assign cmd ids → build menu model
  app builds "Plugins" menu from bridge menu::Model
  plugins receive NPPN_TBMODIFICATION (P1)
  plugin dock panels restored from settings (before READY)
  broadcast NPPN_READY to every plugin
```

### 6.2 A plugin command runs

```
user clicks "Convert to Upper" in Plugins ▸ ExamplePlugin
  GPUI menu action → PluginSet::run_command(cmd_id)
    → sehguard(_pFunc())
       plugin: SendMessage(sci, SCI_GETSELTEXT …)
         → SciCompat WndProc → sync widget→engine → dispatch → copy out
       plugin: SendMessage(sci, SCI_REPLACESEL …)
         → dispatch → engine events → TextPatch → apply_patches
         → SCN_MODIFIED (batched) → beNotified(copy per plugin)
       plugin: SendMessage(npp, NPPM_SETSTATUSBAR …)
         → nppm::dispatch → host.set_statusbar → relay messageProc
  return to menu action; app re-renders
```

### 6.3 The user types, plugins watch

```
keystroke → widget edits (app) → editor change events
  → bridge forward-sync (no notifications)
  → idle tick: pump synthesizes SCN_CHARADDED + SCN_MODIFIED(batched,
    default 5-flag filter per plugin) + SCN_UPDATEUI once
  → each plugin gets its copies, in load order
  → savepoint transitions → SCN_SAVEPOINTLEFT (dirty indicator)
```

### 6.4 A plugin docks a panel

```
plugin command → CreateDialog (plugin-owned HWND)
  SendMessage(npp, NPPM_DMMREGASDCKDLG, 0, &tTbData)
    → dock::register: validate + copy strings; SetParent(hClient, host)
    → app: slot allocated in dock model; GPUI renders placeholder
    → layout effect reports rect → MoveWindow(host, rect) → WM_SIZE →
      plugin hClient sized
    → WM_NOTIFY(DMN_DOCK, container) sent to hClient
  plugin dialog proceeds normally (its own message pump via the host's)
```

### 6.5 Shutdown

```
user closes app
  broadcast NPPN_BEFORESHUTDOWN (v1: never cancelled)
  save session, close documents:
    per document: NPPN_FILEBEFORECLOSE → close → NPPN_FILECLOSED
  for each dock panel: DMN_CLOSE (plugin may veto once; second pass forces)
  broadcast NPPN_SHUTDOWN → pump sealed
  FreeLibrary each plugin (order: reverse load)
  remove main-window subclass → GPUI destroys window
```

## 7. Memory, ownership, and failure policy

**Ownership rules** (each locked by a test):

| Object | Owner | Lifetime |
| --- | --- | --- |
| `FuncItem` array + `_itemName` buffers | plugin | plugin-controlled; host only reads and copies |
| Strings returned by `getName` | plugin | host copies at load; never held |
| Two-call output buffers | plugin | message-scoped; never stored |
| `DockedWidgetData` | plugin (stack) | message-scoped; strings copied by the host |
| `hClient` HWNDs | plugin | host re-parents but never destroys |
| Synthesized HMENU, panel hosts, guest HWNDs | bridge | shutdown order in 6.5 |
| BufferID values | bridge registry | unique per session |
| Engine `Editor` instances | bridge | view/guest lifetime |

**Failure policy.**

- Load failures: dialog naming the plugin with an offer to remove
  the DLL (reference UX); the application continues without the
  plugin.
- Message failures: documented failure values, first-use diagnostic
  log, never a crash.
- Pointer faults: any invalid plugin pointer in a message is caught
  by the SEH guard and reported as a plugin crash (Section 5.2).
- A crashing plugin terminates the process (reference parity); the
  out-of-process hardening sketch (Section 10) is the future fix.
- Bridge invariants (HWND registry state, buffer id mapping) are
  checked with `debug_assert!` in debug builds; release builds fail
  closed to the documented failure values.

## 8. Testing and conformance

### 8.1 Layered test strategy

| Layer | Runs on | What it proves |
| --- | --- | --- |
| ABI layout tests | all platforms | every `#[repr(C)]` mirror matches the x64 reference layout (sizes + offsets) |
| Marshal unit tests | all platforms | two-call protocol, truncation, terminator rules, UTF-16↔UTF-8 edges, struct IO round-trips |
| Gateway logic tests | all platforms | NPPM dispatch table behavior against a mock `BridgeHost`; notification batching/filtering; BufferID registry; ID allocators; menu model |
| Mirror tests | all platforms | forward/reverse sync patch math, undo interleave, position byte-vs-char correctness (fake widget + real engine `Editor`) |
| Conformance plugin (C) | Windows CI | a real DLL compiled with MSVC, exercising load handshake, every P0 message family with assertions, docking, notifications |
| Scenario plugins (C) | Windows CI | one plugin per persona: text transformer, docked panel, listener (notifications), lexer provider |
| Golden traces | all platforms | recorded `(message, wparam, lparam, result)` sequences for scripted scenarios, diffed on change |
| Soak/perf | Windows CI | 20 plugins × 10k edit events: notification fan-out and sync overhead within budget |

The conformance plugin's assertions are derived from the reference
header documentation (the `wParam`/`lParam`/return contracts
recorded in Section 2 and the matrices in Section 3) — behavioural
requirements written as tests first, per the repository's reference
workflow. The plugin source is original C written for this
repository (GPL-incompatible reuse is not an issue since nothing is
copied).

### 8.2 CI integration

- The Windows job gains a step that compiles
  `tests/plugins/*.c` with `cl.exe` (the MSVC toolchain is already
  present) into `plugins/<Name>/<Name>.dll` inside the test app's
  portable tree, then runs the conformance binary (a tiny test shell
  hosting `npp-plugin-bridge` with a real window).
- Linux jobs compile and run the portable layers (abi, marshal,
  gateway logic, mirror math) — the bridge crate's non-Windows
  modules are first-class citizens, not dead code behind cfg.
- The constant-generator diff (Section 5.1) runs first and fails the
  job on drift.

### 8.3 Performance budgets

Measured with the soak plugin set, enforced as CI annotations:

- Idle with 20 loaded plugins: no measurable UI-thread work (pump is
  event-driven).
- Keystroke with plugins subscribed: notification synthesis +
  fan-out < 0.1 ms median on the reference CI runner.
- `SCI_GETTEXT` on a 100 MB document through the bridge: within 2×
  of the engine's native path (marshaling cost only).
- Mirror sync on a large paste: incremental, proportional to the
  edit, never a full-document copy (asserted by instrumented tests).

## 9. Milestones

Each milestone lands on `develop` green (fmt, clippy, tests, build)
and carries its acceptance tests in the same change.

| ID | Scope | Acceptance |
| --- | --- | --- |
| M0 | `abi` + `marshal` + constant generator | layout/protocol tests pass on Linux and Windows; zero unsafe |

M0 is implemented: `crates/plugin-bridge` ships `abi` (struct mirrors
+ `tools/gen_constants.py`-generated constants), `marshal` (both
string protocols, lossless UTF-16 conversion), and the layout and
constant conformance tests. The generator's committed output is
rustfmt-stable; regenerating requires the reference snapshot headers
outside the repository (the CI diff step starts when the snapshot is
hosted; until then the conformance tests pin the values).

| M1 | `host` + `sink` + `menu` + app `BridgeHost` skeleton | the "hello" conformance plugin loads, its menu items appear and run, `isUnicode` rejection and PE-arch rejection verified |

M1 is in progress. Landed so far, in two tranches:

- Tranche 1 (portable, below the Win32 boundary): the id allocators
  (`alloc`), the PE machine-type reader (`pe`), the plugin tree scan
  (`discovery`), and the menu model (`menu`).
- Tranche 2 (the plugin manager): `host::PluginSet` implements the
  full load protocol of §2.2 over the new `host::PluginModule` /
  `host::PluginLoader` abstractions — the `isUnicode` gate, the
  `setInfo` handshake, the `getName` copy with a folder-name
  fallback, the `getFuncsArray` read with the command-id assignment
  and write-back, the flat command table, `NPPN_TBMODIFICATION` /
  `NPPN_READY` / `NPPN_SHUTDOWN` delivery (one shared, mutable
  notification struct per wave, like the reference), the
  `messageProc` relay, and id-pool rollback on failed loads. The
  protocol is pinned by `tests/host_protocol.rs` with a scripted
  module double on Linux. `host::win` (cfg(windows)) is the real
  loader: the PE gate from file bytes, `LoadLibraryExW` with the
  reference's search flags, export resolution in protocol order, the
  FuncItem array read and write-back at byte level through the
  locked `abi` offsets, and command invocation. `sink` carries the
  HWND-to-target registry.

- Tranche 3 (the window sinks): `sink::win` (cfg(windows))
  subclasses the main window with the routing procedure of §5.3 —
  `WM_COMMAND` in the menu range runs the mapped command and returns
  without relay; the dynamic range relays to every `messageProc` and
  returns `TRUE`; everything else calls the original procedure and
  relays after it — and creates the two hidden `WS_CHILD`
  "NotepadSciCompat" editor windows registered in the sink registry
  (the class name is our own; the windows are real so plugins can
  `SendMessage`, `GetParent`, and subclass them like the reference's
  editor handles). The `Attached` token owns the subclass lifetime:
  drop restores the original procedure and destroys the children.
  Each message re-derives the routing state from the thread's sink
  slot (the "every dispatch re-derives its state" rule); the full
  no-borrow-spans-a-plugin-call hardening belongs to the M2
  notification core.

- Tranche 4 (the application wiring, design §11 steps 1–3):
  `crates/app/src/plugin_bridge.rs` is the adapter — the only new app
  file. The window-open callback starts the bridge after the shell
  entity exists: `create()` places the plugin set at its final
  address (the entity field — the sinks hold the set's address, so
  the set must never move after attach), `attach_sinks()` subclasses
  the main window and creates the editor children with the handles
  from gpui's raw window handle, the scan runs on the background
  executor, and the load finishes on the UI thread with the Plugins
  menu rebuilt and `NPPN_READY` delivered. `RunPluginCommand`
  actions carry the bridge's command ids from the menu into
  `PluginSet::run_command` (the same ids the WM_COMMAND router
  recognizes). `prepare_exit` owns the shutdown ordering:
  `NPPN_SHUTDOWN`, sink detach, module release — before the window
  is destroyed. M1 scan scope is the installation tree's `plugins`
  directory; load failures report to stderr (the dialog with the
  reference's remove-offer is a later tranche).

- Tranche 5 (the M1 acceptance run): `tools/conformance/` carries
  two original C plugins (hello.c, ansi.c — written against the
  documented interface, not derived from any third-party template)
  and `build.cmd`, which locates the MSVC toolchain via vswhere and
  compiles them into a plugin tree under `target/conformance`.
  `tests/conformance_hello.rs` (Windows-only, skipped when the tree
  is absent) scans that tree plus two synthetic candidates, loads
  everything through the real `WinLoader`, and asserts the M1
  acceptance line: the hello plugin loads with its menu model intact
  (two commands, one separator, the checked flag, the id write-back
  — the plugin itself reports `cmd 22001` from its own array
  memory), `setInfo` delivered the exact handles (reported in hex
  by the plugin), `NPPN_READY` and `NPPN_SHUTDOWN` waves arrived,
  commands run, the ANSI plugin was refused before `setInfo`, and
  the wrong-architecture and malformed candidates were refused at
  the loader gates. CI builds the tree before `cargo test`.

M1's engineering is complete; its acceptance is proven by the
conformance run in Windows CI.

M2 is in progress. Landed so far:

- Tranche 1 (the portable core, Linux-testable): `interop` (the
  `BridgeHost` trait's §5.4 subset — document binding, seed text,
  dirty state, patch application, selection, caret scrolling — plus
  the DTOs: `TextPatch`, `SelectionSnapshot`, `WidgetEdit(Batch)`
  with the app's typed-character classification and
  `SC_PERFORMED_*` attribution); `marshal::text_range` (the
  `Sci_TextRange`/`Sci_TextToFind` wire split/build helpers for the
  struct-IO messages); `notify` (the pump: source-event synthesis
  into per-notification-copy delivery, the §2.5 `nmhdr`
  conventions, the default five-bit `SCN_MODIFIED` filter with
  per-plugin idempotent widening, the view event-mask filter, the
  shutdown gate, the reentrancy depth counter with queued delivery
  and a bounded drain, and NUL-terminated text payloads owned by
  the publish call); and `sci` (the gateway: `Bridge` holding the
  two `ScintillaView` mirrors plus the pump; the forward path —
  widget batches queued and synthesized immediately, flushed into
  the engine lazily before the next plugin message as no-undo,
  unrecorded mirror steps with a sentinel-NUL convention; the
  reverse path — engine modifications become sequential
  `TextPatch`es pushed as one widget transaction; the undo pairing
  ledger — plugin-originated transactions are tracked with their
  exact undo edits, and a widget undo that matches replays the
  engine's `SCI_UNDO`/`SCI_REDO` instead of mirroring, so the two
  stacks stay coherent; the per-message IO classification table
  keyed on the engine's own message enum; the
  `prepare`/`dispatch`/`flush`/`after_dispatch` split so no plugin
  pointer is touched while engine or host state is borrowed;
  `SCI_GETMODIFY` answered from the host's dirty state; selection
  mirrored on demand before selection-reading messages and pushed
  back after selection-moving ones; autoc and macro-record drains
  into the pump). `tests/sci_gateway.rs` drives all of it through
  a scripted host, a scripted plugin, and a scripted plugin memory
  arena — including the M2 undo-interleave acceptance (user types,
  plugin edits, Ctrl+Z twice: the engine and widget agree with the
  reference outcome), plugin-undo-to-patches, the text-family
  buffer conventions, `Sci_TextRange`/`Sci_TextToFind` round trips,
  the flag filter, the seal, and re-binding. Remaining for M2: the
  application adapter implementing `BridgeHost`, and the
  text-transformer conformance plugin in Windows CI.

- Tranche 2 (the Windows shell): `sci::win` (cfg(windows)) —
  `WinCallMemory` reads and writes the caller's buffers through
  `VirtualQuery`-probed accesses (a wild pointer is an unreadable
  buffer, not a host crash), and the SciCompat window procedure now
  routes the engine's message space (the 2000-range `SCI_*` numbers
  and the 4000-range lexer properties) through the gateway's four
  steps over real plugin memory, falling back to the default
  procedure for window-manager traffic exactly as before. The sink
  state gained the core and host pointers (re-derived per message,
  the every-dispatch rule); `attach_bridge` is the M2 entry while
  the M1 `attach` delegates with the gateway unwired. The two
  children now carry control ids 0 and 1 — the `idFrom` the
  notification headers report. The pump's delivery was hardened to
  the design's §4.4 no-borrow-spans-a-plugin-call rule: each
  notification copy is delivered through the module's raw pointer
  with the plugin-set borrow already closed, so a plugin that
  reenters the message loop from inside `beNotified` re-derives the
  set's state cleanly.

- Tranche 3 (the application wiring, §11's M2 steps): the app's
  `plugin_bridge.rs` gained the bridge core and the host adapter.
  The adapter follows §4.4's context discipline — the window
  procedures run without a GPUI context, so queries (text,
  selection, dirty state) are served from a snapshot the shell
  refreshes on every editor notification, and mutations (patches,
  plugin-moved selections) are queued for the shell's drain, which
  runs where a window and context exist: after a plugin menu
  command returns (same stack, after the plugin's code is done) and
  on every render. The drain is engine-authoritative: the queued
  widget edits flush into the engine, then its text lands as one
  whole-buffer transaction through the same single-undoable
  replacement path the split view uses — the exact shape the
  pairing ledger's whole-buffer mode matches, so a widget undo of
  a plugin edit replays the engine's `SCI_UNDO` (`ApplyStyle`
  declares the shape; a portable test locks both styles). The
  shell's edit-event subscription pushes widget edit batches into
  the gateway (with the typed-character classification driving
  `SCN_CHARADDED`), the dirty-flag flip pushes the savepoint
  transition, tab switches re-bind the view, the drain marks
  plugin-edited tabs modified (the restoring guard suppresses the
  echo back into the engine), and `attach_bridge` receives the
  core and host pointers (stable addresses inside the shell
  entity's field, the same rule the plugin set follows).

- Tranche 4 (the M2 acceptance run): `tools/conformance/transform`
  carries the text-transformer plugin (original C, per the
  provenance rules) — its "Upper-case the selection" command reads
  the live document's selection through real `SendMessage` traffic
  (`GETSELECTIONSTART`/`END`, `GETSELTEXT`), upper-cases the bytes,
  and writes them back through the target range
  (`SETTARGETSTART`/`END` + `REPLACETARGET`); its "Report
  observations" command writes its own `beNotified` counters (the
  `SCN_MODIFIED` and `SCN_CHARADDED` counts, the last added
  character, `SCI_GETMODIFY`, `SCI_GETLENGTH`) to the marker file.
  `build.cmd` compiles it into the tree alongside the M1 plugins.
  `tests/conformance_transform.rs` (Windows-only, skipped when the
  tree is absent) creates a real Win32 main window, attaches the
  bridge with the M2 gateway wiring, loads the plugin through the
  real `WinLoader`, and proves the M2 acceptance line end to end:
  the user types `!` (the plugin observes `SCN_CHARADDED` and the
  typed insert's `SCN_MODIFIED`), the user selects "hello", the
  plugin's command upper-cases it through genuine message traffic
  and the edit reaches the live document (the plugin observes the
  replacement's delete+insert modifications and reports the live
  length and dirty state over the same traffic), then the user hits
  Ctrl+Z twice — the first undo matches the pairing ledger's
  whole-buffer shape and replays the engine's `SCI_UNDO`, the
  second comes back through the plain mirror, and the engine and
  the widget agree with the reference outcome at every step, with
  the plugin counting the undo notifications too.

M2's engineering is complete; its acceptance is the conformance run
in Windows CI.
| M2 | `sci` Phase A (view mirrors, text family, undo rule) + `notify` core | text-transformer plugin edits the live document and observes `SCN_MODIFIED`/`SCN_CHARADDED`; undo interleave test passes |
| M3 | search/selection/marker/indicator/margin families + allocations | the reference search-and-mark plugin behavior passes conformance; `NPPM_ALLOCATE*` round-trips |
| M4 | `nppm` document services (open/save/reload/switch/encoding/format/lang) + BufferID registry + statusbar + version/dirs | the document-persona plugin passes: open, save, reload, encoding queries, tab activation |
| M5 | `dock` + panel host + modeless dialogs + `NPPM_MSGTOPLUGIN` | docked-panel plugin passes: register, dock left/right/top/bottom, float, persist across restart, DMN notifications |
| M6 | `guest` editors + foreign-lexer adapter + `NPPM_CREATELEXER` + direct access | guest-editor plugin does off-screen text processing; a foreign-lexer plugin styles a document |
| M7 | P2 surface: dark mode, toolbar icons, doclist, sessions, chrome visibility | matrix rows marked P2 flip to "covered" in the conformance suite |
| M8 | hardening: crash policy, fuzz the marshal layer, soak tests, documentation (user guide page, plugin-compat statement) | soak budgets met; crash reports name the plugin; docs published |

Estimated engineering size: M0–M2 are the spine (roughly a quarter
of the total effort); M3–M6 are breadth; M7–M8 are polish. The
milestones are safely interruptible: every green milestone leaves
the application fully working with the covered plugin population.

## 10. Future hardening: out-of-process hosting (sketch)

The v1 bridge hosts plugins in-process. The known long-term
improvement is an out-of-process host:

- A `notepad-plugin-host.exe` process loads the plugin DLLs; the
  bridge keeps all HWND ownership in the app process and proxies
  `SendMessage` traffic over an LRPC-style channel with the same
  wire order as Win32.
- HWND brokering: plugin dialogs are created in the host process and
  parented cross-process (Windows supports cross-process
  `SetParent` with `AttachThreadInput` caveats; the host process
  owns the message loop).
- A crash in a plugin kills only the host process; the app restarts
  it and reloads plugins, with the notification stream resumed.

Honest limits: full transparency is impossible — plugins that reach
arbitrary Win32 state of the main process (window subclassing of
app-owned HWNDs, direct memory reads of returned pointers outside
the documented protocols) cannot be proxied perfectly. The design
above (all documented traffic through real HWNDs and documented
protocols) is exactly what makes the proxy feasible later; the
choke-point discipline in Sections 5.4/5.10 is deliberate.

## 11. Application-side integration steps

Ordered changes to the application repository (no bridge code lives
outside `crates/plugin-bridge`):

1. `crates/plugin-bridge` added to the workspace with its own lint
   table (unsafe confined to the four FFI modules).
2. `crates/app` implements `BridgeHost` over `AppShell` + services
   (a new `src/plugin_bridge.rs` adapter, ~the only new app file).
3. The shell's startup hooks: `bridge.attach(window)` after window
   creation; plugin scan off-thread; menu build; `NPPN_READY` after
   the first paint.
4. The dock model gains `BridgePanelSlot` (placeholder rendering +
   rect reporting) — one element type in the existing layout.
5. The editor surface adapter wires the existing edit-event stream
   and range-edit API to `on_widget_edits`/`apply_patches`.
6. Settings gain the `pluginBridge` section (enabled, scan roots,
   emulated version, per-plugin enable/disable).
7. The user documentation gains a plugin-compatibility page listing
   covered surface and known gaps.

## 12. Risks and open questions

| # | Risk / question | Mitigation / decision needed |
| --- | --- | --- |
| 1 | Widget↔engine mirror cost on huge documents with chatty plugins | incremental patches everywhere; budgets in 8.3; Phase B removes the mirror |
| 2 | Plugin assumes N++'s two views have independent tab sets; our split is a mirror of one document | v1 answers sub-view queries from the same document set (documented); a true second tab strip is an application feature decision |
| 3 | Guest editors have no on-screen renderer in v1 | documented gap; native Win32 renderer for the engine is a separate, already-plausible project |
| 4 | `SCI_STYLENEEDED` never fires (engine styling is push, not container) | documented difference; container-lexer plugins are rare and detectable at load (report, don't load) |
| 5 | Plugins subclass our SciCompat HWNDs | works (real windows); documented as best-effort like the reference |
| 6 | Menu-handle synthesis + reflection adds complexity | only P1 plugins use it; the reflection window is a fixed, tested surface |
| 7 | Emulated version choice affects plugin feature gating | preference + constant tied to the reference snapshot; reviewed per milestone |
| 8 | Notepad++ license questions | none: interface facts only, original prose and code, GPL headers not copied into our tree; the conformance plugin is original |
| 9 | GPUI window creation timing (subclass must happen after HWND exists) | `bridge.attach` is called from the window-open callback where the handle is already valid |
| 10 | SEH shim depends on MSVC | CI builds it; local builds without MSVC get a stub that reports "unknown origin" crashes |

## 13. Provenance note

- The Notepad++ and Scintilla bundled sources were used as
  behavioural references only, per the repository's reference
  implementation policy. Message ordinals, struct field orders, and
  call-sequence facts are unprotectable interface requirements; all
  prose, architecture, and Rust code in the bridge and this document
  are original to this project.
- No reference source file, comment, or generated file was copied
  into this repository. The constant generator reads interface facts
  (names and numeric values) from the reference headers at build
  time and emits original Rust.
- The conformance test plugin is original C written against the
  documented plugin interface, not derived from any third-party
  plugin template.
