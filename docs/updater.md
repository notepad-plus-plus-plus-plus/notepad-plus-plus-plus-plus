# The Notepad update system

This document describes the architecture, the update manifest format,
the signing format, key management, release publication, channels,
installation behavior, failure recovery, and the exact commands for
local testing and publishing.

## Architecture

The update system lives in the `npp-updater` crate (library) with the
application side in `crates/app/src/update.rs` and the UI wired into
the shell:

| Piece | Where | Responsibility |
| --- | --- | --- |
| Semantic versions, channels, build identity | `npp-updater/src/version.rs` | SemVer 2.0.0 parsing and precedence, stable/beta eligibility, official/development build kinds |
| Update manifest | `npp-updater/src/manifest.rs` | The versioned, signed manifest schema and its validation |
| Release notes | `npp-updater/src/notes.rs` | The structured notes schema, category grouping, fallbacks |
| Verification keys | `npp-updater/src/keys.rs` | The embedded Ed25519 public keys, rotation-ready |
| Verification | `npp-updater/src/verify.rs` | Signature and digest verification, independent of any download path |
| Downloads | `npp-updater/src/download.rs` | Streaming, cancellable, retrying downloads into safe cache temporaries |
| Release discovery | `npp-updater/src/github.rs` | GitHub Releases API discovery, rate-limit and error handling |
| Update cache | `npp-updater/src/cache.rs` | The persistent cache under `%LOCALAPPDATA%\notepadrust\updates` |
| Service | `npp-updater/src/service.rs` | The state machine: check, download, verify, ready |
| Installation | `npp-updater/src/install.rs` | The portable in-place replacement with rollback |
| Platform | `npp-updater/src/platform.rs` | Parent-process wait (Win32), elevation, restart |
| `notepad-updater` binary | `crates/updater/src/bin/notepad-updater.rs` | The separate process that replaces the running executable |
| `release-sign` binary | `crates/updater/src/bin/release-sign.rs` | Offline key generation, signing, and the release acceptance test |
| Application host | `crates/app/src/update.rs` | The service-thread host, phase mirror, schedule, indicator labels |

Design rules:

- No network operation ever runs on the UI thread; the service owns
  one thread and communicates through channels.
- The editor's document functionality has no dependency on the
  update system: a missing cache directory or a dead service leaves
  everything else working.
- Every trust decision goes through the same verification code,
  whether the caller is the application, the updater process, or the
  release pipeline's acceptance test.

## The update manifest

Each release publishes these assets on its GitHub release:

| Asset | Content |
| --- | --- |
| `notepad-x86_64-pc-windows-msvc.zip` | `notepad.exe` and `notepad-updater.exe` |
| `Notepad_<version>_x64-setup.exe` | The Windows installer (built by the release jobs) |
| `SHA256SUMS.txt` | The human-facing digest of the package and installer |
| `update-manifest.json` | The signed schema-1 manifest (portable zip only) |
| `update-manifest.sig` | Its Ed25519 signature (128 hex characters) |
| `update-manifest-v2.json` | The signed schema-2 manifest (adds the installer entry) |
| `update-manifest-v2.sig` | Its Ed25519 signature |
| `release-notes.json` | The structured, signed release notes |
| `release-notes.sig` | Their Ed25519 signature |

The manifest (schema 1):

```json
{
  "schema": 1,
  "product": "notepad",
  "channel": "stable",
  "version": "0.2.0",
  "date": "2026-12-23",
  "architectures": ["x86_64-pc-windows-msvc"],
  "minimum_windows": "10",
  "package": {
    "type": "zip",
    "name": "notepad-x86_64-pc-windows-msvc.zip",
    "url": "https://github.com/notepadrust/notepadrust/releases/download/v0.2.0/notepad-x86_64-pc-windows-msvc.zip",
    "size": 12345678,
    "sha256": "…64 hex characters…"
  },
  "notes": {
    "url": "https://github.com/notepadrust/notepadrust/releases/download/v0.2.0/release-notes.json"
  }
}
```

Validation, before and after signature verification:

- `schema` must be `1`; a newer schema is an unsupported-manifest
  error, never a guess.
- `product` must be `notepad`; the version must be a semantic
  version; the architecture list must contain this build's target.
- `package.type` must be `zip`; the size must be positive; the digest
  must be 64 hex characters.
- Package and notes URLs must be HTTPS GitHub release-asset URLs of
  this repository (`https://github.com/notepadrust/notepadrust/releases/download/…`).
- The optional `minimum_updater` rejects releases an installed
  updater is too old to install; the optional `mandatory` field is
  reserved for genuinely critical compatibility situations and is
  never set by this pipeline.

Schema 2 adds one optional field, `installer`, a second package
description whose `type` is `nsis`. It is published as
`update-manifest-v2.json` beside the unchanged schema-1 manifest, so
every client ever published keeps parsing the release: schema-1
clients never see the v2 file, and current clients prefer it and fall
back. The installer's URL, size, and digest satisfy the same rules as
the zip's, and the signature covers them the same way.

## Signing format and key management

Signatures are Ed25519 over the exact bytes of the file they
accompany. The public verification keys are embedded in
`crates/updater/src/keys.rs` (`KEYS`, a list, so key rotation is a new
release appending a key). The private key:

1. Never lives in any repository or commit.
2. Lives in the GitHub Actions secret
   `NOTEPAD_UPDATE_SIGNING_KEY` for release jobs, which are the only
   jobs that reference it; the ordinary build and test job never
   touches signing credentials.
3. Should be kept offline by the maintainer as the recovery copy.

The signature binds the package hash, version, architecture, and
package type, because all of them live inside the signed manifest; a
checksum published beside the executable could be replaced together
with it, a signature cannot.

### Recovery and rotation

- **Compromised key**: ship a release signed with the next key (append
  the new public key to `KEYS` in the same release), then remove the
  old key once every installed version is older than the first
  release signed only with the new key.
- **Lost private key**: the same procedure — generate a new keypair,
  embed the new public key, and sign the next release with it.
- **Bad release published**: delete the GitHub release. The
  application purges a cached update a later successful check cannot
  find (withdrawn), so removal propagates automatically.

## Channels and versions

- The version authority is the workspace manifest's
  `[workspace.package] version`; every crate inherits it, the
  executable embeds it through `CARGO_PKG_VERSION`, and CI verifies
  the release tag against it.
- The release pipeline stamps development prereleases: a code push to
  `develop` publishes `v{version}-dev.N`, built with
  `NOTEPAD_BUILD_PRERELEASE=-dev.N` so the executable reports the full
  version. Dispatching the CI workflow on `develop` publishes the next
  dev build the same way, without needing a placeholder commit. A beta
  release is a version that already carries a pre-release
  (`0.2.0-beta.1`), published under its own tag.
- **Stable channel** (default): only stable releases are considered.
- **Beta channel**: stable releases plus pre-releases (including
  `-dev.N` builds). Switching from Beta back to Stable never offers a
  downgrade: the installed beta outranks every older stable release.
- Local `cargo build` output is a **development build**
  (`NOTEPAD_OFFICIAL_BUILD` unset): it never checks on a schedule, is
  never treated as an officially released version, and shows as a
  development build in the About dialog and the Preferences pane.

## What the application shows

The update dialog reads before it installs, like the release page:

- **The version jump** is the headline: the running version beside
  the offered one, the offered one accented.
- **Fact chips** name what the offer is: the channel, the release
  date, the package size, and, once the package is on disk, the
  signature check in green.
- **Kind tags** summarise the signed notes: a dot, the group's label
  and the number of changes for features, improvements,
  performance, fixes, breaking changes and upgrade notes, each kind
  in its own hue that the grouped lists keep.
- The notes themselves follow, newest release first, each release
  foldable, covering every release between the running version and
  the offered one.
- The actions of the phase sit beside a release-page link, so the
  update's source is one click away at every step: download,
  restart-and-update, "Don't remind me about this version", or
  another check.

An **offer is announced once per version**: the in-app notice names
the version and where the changes are when the offer is found or the
installer is ready, whichever comes first — it never repeats for a
version the user already heard about, and never names a version the
user dismissed. The status-bar indicator stays until the update is
installed or dismissed either way. `Preferences → Updates` turns the
notices, the scheduled checks, the automatic download and the
What's New presentation off individually.

## Release publication

Pushes to `develop` publish a development prerelease; pushes to
`main` publish the stable release. Both run the same pipeline in
`release-dev`/`release-stable`:

1. Build both executables with `NOTEPAD_OFFICIAL_BUILD=1` (and the
   pre-release stamp on the dev channel).
2. Verify `notepad.exe --version` matches the tag.
3. Package and hash the zip.
4. Sign the manifest and the notes with the secret's key through
   `release-sign sign`, which re-verifies its own output before
   reporting success.
5. Publish the GitHub release with every asset.
6. Run the acceptance test: `release-sign verify --tag v…` downloads
   the published manifest anonymously through the same API path the
   application uses, verifies both signatures, downloads the package,
   and checks its digest.

Stable releases additionally require the curated notes file
`release-notes/v{version}.json`; dev builds publish a minimal note
unless one exists.

The signing secret is required: a release without it fails, which is
the intended behavior. Ordinary development builds never need signing
credentials.

## Installation behavior

Two editions install differently. The edition is detected at startup:
an installed edition is one whose executable directory matches the
`InstallLocation` of the uninstall registry key
(`HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Notepad`);
everything else — a zip extract, a build, any other copy — is
portable.

### Installed editions: the signed Windows installer

1. The application saves session state exactly like a normal exit and
   asks once when documents have unsaved changes.
2. It launches the downloaded, hash-verified `Notepad_<version>_x64-setup.exe`
   with `/UPDATE /R /ARGS --updated` off the UI thread (the
   installer's requested execution level triggers the elevation
   prompt; declining it cancels the update and Notepad stays running).
   It then quits.
3. The installer shows its passive progress surface, closes a still
   running copy through the Restart Manager, replaces the binaries in
   place, refreshes the shortcuts and icons, and relaunches Notepad
   with `--updated`.
4. The installer's own downgrade guard refuses an older release
   before touching anything.
5. On the next start, Notepad offers the What's New dialog once for
   the new version.

### Portable editions: the in-place zip swap

The zip flow is an in-place upgrade next to wherever the user runs
Notepad:

1. The application saves session state exactly like a normal exit
   (window placement, open tabs, snapshots of unsaved work through the
   crash-recovery store) and asks once when documents have unsaved
   changes.
2. It spawns `notepad-updater.exe` with the verified package, the
   signed manifest, and its own process id.
3. The updater re-verifies the manifest signature and the package
   digest, waits for the parent to exit (a real Win32 wait, not a
   delay loop), stages the new executables, renames the old ones to
   `*.update-old`, moves the new ones into place, and restarts
   Notepad. Any failure restores the previous files, so the existing
   installation stays usable; the details land in
   `updates/updater.log`.
4. When the installation directory needs administrator permission,
   the updater relaunches itself with the runas prompt; declining it
   leaves the previous installation and the cached update in place.
   The elevated copy restarts Notepad as the original user through
   Explorer.
5. On the next start, Notepad offers the What's New dialog once for
   the new version, and cleans leftovers (`*.update-old`) of any
   interrupted replacement.

## Failure recovery

- Offline or rate-limited checks: silent for scheduled checks,
  retried six hours later; manual checks report the reason.
- Invalid signature, hash mismatch, wrong architecture, or an
  update older than the installed version: rejected before anything
  is downloaded or installed.
- Interrupted download: the temporary `.download-*.part` file is
  cleaned on the next run; a verified package stays cached across
  restarts.
- Withdrawn release: a later successful check that cannot find the
  cached update removes it safely.
- Installation failure: rollback to the previous files; the
  failure reason and the log path are reported; a retry is one click
  away.
- Multiple application instances: each instance updates its own view
  of the cache; the first one to install replaces the files while the
  other keeps running, exactly like replacing any running
  application's files.
- Settings migration: update preferences are part of the ordinary
  settings file with per-field defaults, so older files gain the
  section without a migration step.

## Local testing

```powershell
# The full check suite
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets

# The application's version output
cargo run -- -v

# Generate a keypair (prints the public key; writes the private half
# to a file you keep offline)
cargo run -p npp-updater --bin release-sign -- keygen --private key.txt

# Sign a package with a local key (CI uses the secret instead)
cargo run -p npp-updater --bin release-sign -- sign `
  --package notepad-x86_64-pc-windows-msvc.zip `
  --version 0.2.0 --channel beta --date 2026-12-23 `
  --notes release-notes/v0.2.0.json --out dist-signed `
  --key key.txt

# Verify a published release exactly like the application does
cargo run -p npp-updater --bin release-sign -- verify --tag v0.2.0

# The updater process itself
cargo build -p npp-updater
target/debug/notepad-updater --version
```

The unit tests never touch GitHub: download tests run against a local
HTTP server, discovery tests against an in-memory scripted source,
and lifecycle tests drive the service state machine directly. The
release acceptance test in CI is the only step that verifies a real
published release — through the same anonymous API path the
application uses.
