# Windows packaging (NSIS)

The installer packages the release binaries into
`Notepad_<version>_x64-setup.exe`. It is a fully custom NSIS 3 surface:
every page shares one composition — a dark brand rail on the left
(application icon, accent rule, wordmark, tagline, version) and a
content column on the right with the page's heading, status line,
controls, and a footer divider carrying the secondary and primary
actions bottom-right — with light and dark variants selected from the
system's app theme and all geometry authored in 96-DPI pixels and
scaled per session. The window is 560x400 client pixels at 96 DPI.

## Files

| File | Purpose |
| --- | --- |
| `notepad-installer.nsi` | The template: defines, page order, `.onInit` (arch guard, switches, install-directory restore, existing-install detection, downgrade guard), the install and uninstall sections, and the post-install relaunch. |
| `installer-ui.nsh` | The custom page set (main, progress, finish; uninstall confirm, progress, done) plus the shared helpers: the brand rail (nsDialogs and native-twin variants), theme resolution, fonts, framework hiding, window sizing, and the control constructors. Shared helpers are generated once for the installer and once for the uninstaller from one macro. |
| `utils.nsh` | Version comparison (SemVer 2.0.0 precedence over the subset the release pipeline produces), Restart Manager running-instance detection and shutdown, shortcut-target inspection, install-size accounting, shell refresh. |

## Behavior contract

### Install modes

| Invocation | Behavior |
| --- | --- |
| (interactive) | Main page → progress → finish page. The finish page offers the desktop shortcut (checked) and first launch. |
| `/S` | No UI. NSIS `/D=<dir>` honored. Desktop shortcut created unless `/NS`. |
| `/P` | Passive: no prompts, progress only, auto-closes. Desktop shortcut created unless `/NS`. |
| `/UPDATE` | The in-app updater's invocation: implies `/P`. Skips nothing safety-wise; relaunches via `/R`. |
| `/R /ARGS <args>` | Relaunch `notepad.exe` after a successful install, forwarding `<args>` (the updater passes `--updated`). |
| `/NS` | No shortcuts: neither the Start Menu shortcut nor a desktop shortcut is created, whatever the mode promised. |

Per-machine scope: `RequestExecutionLevel admin`, the default location
is `$PROGRAMFILES64\Notepad`, and the previous installation's location
restores automatically (the vendor registry key's default value).

### Existing installations

`.onInit` reads the uninstall registry key's `DisplayVersion` and
compares it against this build with SemVer precedence (numeric fields
pairwise, pre-releases sort below the plain version, `-dev.N` counters
compare numerically):

- not installed → fresh install
- older installed → **upgrade in place** (no uninstall first)
- same version → reinstall (repair)
- newer installed → **downgrade refused** before any file changes,
  with a message naming the installed version and how to proceed
  (error level 165 for passive/silent runs).

### Safety

- The Restart Manager detects and closes running `notepad.exe` /
  `notepad-updater.exe` processes before files are written; GUI runs
  ask first, silent runs close them. Only the product's own images are
  ever registered with the Restart Manager.
- The registry is written only after the files land, so a failed copy
  never leaves a half-registered installation behind.
- User data (`%APPDATA%\notepadrust`, `%LOCALAPPDATA%\notepadrust`) is
  never touched by installation or uninstallation unless the user
  checks the uninstaller's explicit delete-data box — and a directory
  that survives removal is reported, not claimed as deleted.
- Insufficient disk space and file failures surface through NSIS's own
  checks and `.onInstFailed`'s message; the previous installation stays
  runnable throughout.

### Windows integration

- Uninstall registry key
  `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Notepad`:
  `DisplayName`, `DisplayVersion`, `Publisher`
  (`notepadrust contributors`), `InstallLocation`, `DisplayIcon`,
  `UninstallString`, `NoModify`/`NoRepair`, `EstimatedSize` (KiB,
  computed after the files land), `URLInfoAbout`.
- Start Menu shortcut (all users) unless `/NS`; desktop shortcut per
  the finish page's checkbox (passive/silent: created).
- The uninstaller removes the shortcuts (the desktop entry only when
  it targets this installation) and the registry keys, then the files,
  then the (empty) install directory.
- Icon refresh (`SHChangeNotify(SHCNE_ASSOCCHANGED)`) after install and
  uninstall so a reinstalled binary's icon updates immediately.

### The executable's identity

`crates/app/build.rs` embeds the version resource and the application
icon into `notepad.exe` at build time: `ProductName`/`FileDescription`
`Notepad`, `CompanyName` `notepadrust contributors`,
`ProductVersion` matching the stamped release version (including the
`-dev.N` suffix), and the four-field numeric `FileVersion`. The
resource writer is a pure-Rust compiler (`winresource`), so branding
works on Windows CI and in cross builds without external tooling.

## Release integration

The release jobs (`release-dev`, `release-stable`) install a
version-pinned NSIS through Chocolatey, compile the template with the
release binaries, and run the smoke suite before publishing:

1. silent install into a temporary directory (`/S /D=`),
2. file presence, registry values, shortcut presence, and the
   executable's own version resource assertions,
3. passive install (`/P /NS /D=`): the styled GUI surface (theme,
   fonts, pages) that the silent run never touches, plus the
   auto-close contract — the wait only returns when the installer
   closed itself. While the window lives, the smoke polls it and
   asserts the title bar reads "Notepad Setup" and the progress
   surface carries its "Installing Notepad..." control (a broken
   surface here once blanked the page and poisoned the interactive
   flow),
4. uninstall through the installed `uninstall.exe /S _?=` with polling
   until the key and files are gone,
5. a same-version reinstall over a seeded settings file to prove the
   upgrade path preserves user data.

The installer joins the release assets and `SHA256SUMS.txt`.

## Update switches

The in-app updater (installed edition) downloads and verifies the
installer, then launches it with `/UPDATE /R /ARGS --updated` and exits;
the installer's passive surface runs the upgrade and relaunches
Notepad. See `docs/updater.md` for the full update flow.
