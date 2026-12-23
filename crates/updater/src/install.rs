//! Installing a verified update: the portable replacement mechanism.
//!
//! The distribution is a portable package — a zip of `notepad.exe`
//! and `notepad-updater.exe` the user extracted wherever they run it
//! — so installation is an in-place upgrade of the executable files
//! next to the running application. Windows does not allow replacing
//! a running executable's file, but it does allow renaming it, so
//! the updater process the application spawns performs the swap:
//!
//! 1. Re-verify the manifest signature and the package hash — the
//!    same checks the application ran, run again immediately before
//!    anything is replaced.
//! 2. Wait for the parent process to exit (a real process wait, not
//!    a delay loop).
//! 3. Stage the new files inside the installation directory.
//! 4. Rename each old file to a backup, move each new file into
//!    place. Any failure restores the backups, so the existing
//!    installation stays usable.
//! 5. Restart the application.
//!
//! The file logic lives here, shared by the updater binary and the
//! tests; only the process wait and elevation are platform-specific
//! (`platform`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::keys::VerificationKeyset;
use crate::manifest::UpdateManifest;
use crate::verify::{verify_manifest, verify_package_hash};

/// The executables the package must contain.
pub const APP_EXECUTABLE: &str = "notepad.exe";
/// The updater's own executable name.
pub const UPDATER_EXECUTABLE: &str = "notepad-updater.exe";

/// The suffix a replaced file keeps until the next successful start.
const BACKUP_SUFFIX: &str = ".update-old";

/// Everything the installer needs.
#[derive(Debug, Clone)]
pub struct InstallRequest {
    /// The downloaded, verified package.
    pub package: PathBuf,
    /// The manifest's exact bytes.
    pub manifest_bytes: Vec<u8>,
    /// The manifest's signature.
    pub manifest_signature: [u8; 64],
    /// The installation directory (the running executable's
    /// directory).
    pub install_dir: PathBuf,
    /// The executable to restart after replacing.
    pub restart_executable: String,
    /// The process id to wait for before replacing files.
    pub parent_pid: u32,
    /// Where the installer writes its diagnostics.
    pub log: PathBuf,
}

impl InstallRequest {
    /// The running executable's directory, or `None` when the
    /// current executable's path cannot be determined.
    pub fn current_install_dir() -> Option<PathBuf> {
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf))
    }
}

/// Why an installation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// The manifest's signature no longer verifies.
    Verification(String),
    /// Waiting for the parent process to exit failed.
    ParentWait(String),
    /// The package could not be read as the expected zip of
    /// `notepad.exe` and `notepad-updater.exe`.
    Package(String),
    /// Replacing a file was denied — the installation directory
    /// needs administrator permission.
    AccessDenied(String),
    /// A file is held open by another program.
    Locked(String),
    /// The replacement failed and the previous files were restored.
    RolledBack(String),
    /// The application could not be restarted.
    Restart(String),
    /// The platform layer failed.
    Platform(String),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallError::Verification(problem) => {
                write!(f, "the package failed verification: {problem}")
            }
            InstallError::ParentWait(problem) => {
                write!(f, "waiting for Notepad to exit failed: {problem}")
            }
            InstallError::Package(problem) => {
                write!(f, "the update package is unusable: {problem}")
            }
            InstallError::AccessDenied(problem) => write!(
                f,
                "replacing the installation needs administrator permission: {problem}"
            ),
            InstallError::Locked(problem) => {
                write!(f, "a program is holding the file open: {problem}")
            }
            InstallError::RolledBack(problem) => write!(
                f,
                "the update failed and the previous files were restored: {problem}"
            ),
            InstallError::Restart(problem) => {
                write!(f, "Notepad could not be restarted: {problem}")
            }
            InstallError::Platform(problem) => write!(f, "the installer failed: {problem}"),
        }
    }
}

impl std::error::Error for InstallError {}

/// The installer's log: appended line by line so a crash leaves the
/// steps taken on disk.
#[derive(Debug, Clone)]
pub struct InstallLog {
    path: PathBuf,
}

impl InstallLog {
    /// A log writing to `path`.
    pub fn new(path: PathBuf) -> Self {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        InstallLog { path }
    }

    /// Appends a line with a UTC timestamp.
    pub fn line(&self, message: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_secs())
            .unwrap_or(0);
        use std::fmt::Write as _;
        let mut entry = String::new();
        let _ = write!(entry, "[{now}] {message}");
        entry.push('\n');
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| {
                use std::io::Write as _;
                file.write_all(entry.as_bytes())
            });
    }
}

/// The outcome of a successful installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    /// The files were replaced and the application restarted.
    Installed { restarted: bool },
}

/// Runs the whole installation. See the module documentation for the
/// steps.
///
/// `wait_for_parent` is injected so tests can drive the wait without
/// real processes; the binary passes
/// [`crate::platform::wait_for_parent_exit`].
pub fn run_install(
    request: &InstallRequest,
    wait_for_parent: &dyn Fn(u32) -> Result<(), String>,
    restart: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<InstallOutcome, InstallError> {
    let log = InstallLog::new(request.log.clone());
    log.line("update installation started");
    log.line(&format!("install dir: {}", request.install_dir.display()));

    // 1. Re-verify everything the application verified, immediately
    //    before replacing anything.
    let manifest =
        verify_bytes(&request.manifest_bytes, &request.manifest_signature).map_err(|problem| {
            log.line(&format!("verification failed: {problem}"));
            InstallError::Verification(problem)
        })?;
    let package_bytes = fs::read(&request.package).map_err(|error| {
        let failure = InstallError::Package(format!(
            "the package at {} could not be read: {error}",
            request.package.display()
        ));
        log.line(&failure.to_string());
        failure
    })?;
    verify_package_hash(&package_bytes, &manifest).map_err(|error| {
        log.line(&error.to_string());
        InstallError::Verification(error.to_string())
    })?;
    log.line("manifest signature and package hash verified");

    // 2. Wait until the old executable has released its files.
    wait_for_parent(request.parent_pid).map_err(|problem| {
        log.line(&format!("parent wait failed: {problem}"));
        InstallError::ParentWait(problem)
    })?;
    log.line("the previous Notepad exited");

    // 3. Stage the new executables inside the installation
    //    directory, under fresh temporary names.
    let staged = stage(&package_bytes, &request.install_dir).map_err(|problem| {
        log.line(&format!("staging failed: {problem}"));
        InstallError::Package(problem)
    })?;
    log.line("the new executables are staged");

    // 4. Swap each file, restoring the backups on any failure.
    replace_files(&staged, &request.install_dir, &log)?;
    log.line("the files were replaced");

    // 5. Restart.
    let restart_path = request.install_dir.join(&request.restart_executable);
    let restarted = restart(&restart_path).is_ok();
    if restarted {
        log.line("Notepad restarted");
    } else {
        log.line("Notepad could not be restarted; start it manually");
    }
    Ok(InstallOutcome::Installed { restarted })
}

/// Replaces files that an interrupted previous installation left
/// behind (`*.update-old`), and stale staging names. The application
/// calls this at startup; the installer also tries before restarting.
pub fn clean_interrupted_replacements(install_dir: &Path) {
    let Ok(entries) = fs::read_dir(install_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(BACKUP_SUFFIX) || name.starts_with(".update-stage-") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn verify_bytes(bytes: &[u8], signature: &[u8; 64]) -> Result<UpdateManifest, String> {
    let keyset = VerificationKeyset::embedded();
    let verified = verify_manifest(
        bytes,
        signature,
        &keyset,
        crate::manifest::TARGET_ARCHITECTURE,
    )
    .map_err(|error| error.to_string())?;
    Ok(verified.manifest)
}

/// Extracts the two expected entries into fresh staging files and
/// returns them as `(staged path, final name)` pairs.
fn stage(package: &[u8], install_dir: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let reader = std::io::Cursor::new(package);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|error| format!("the zip is unreadable: {error}"))?;
    let expected = [APP_EXECUTABLE, UPDATER_EXECUTABLE];
    let mut staged = Vec::new();
    for name in expected {
        let index = archive
            .index_for_name(name)
            .ok_or_else(|| format!("the package does not contain {name}"))?;
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("the {name} entry is unreadable: {error}"))?;
        let staged_path = install_dir.join(format!(".update-stage-{name}"));
        let mut file = fs::File::create(&staged_path).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut file).map_err(|error| error.to_string())?;
        staged.push((staged_path, name.to_string()));
    }
    Ok(staged)
}

/// Moves each staged file over its target, backing the old file up
/// first and restoring every backup when any step fails.
fn replace_files(
    staged: &[(PathBuf, String)],
    install_dir: &Path,
    log: &InstallLog,
) -> Result<(), InstallError> {
    let mut replaced: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (staged_path, name) in staged {
        let target = install_dir.join(name);
        let backup = install_dir.join(format!("{name}{BACKUP_SUFFIX}"));
        if target.exists()
            && let Err(error) = fs::rename(&target, &backup)
        {
            let rolled = restore(&replaced, log, &error.to_string());
            return Err(rolled);
        }
        if let Err(error) = fs::rename(staged_path, &target) {
            let problem = describe_move_error(&error);
            if !target.exists() && backup.exists() {
                // The old file's rename survived; put it back before
                // declaring the failure.
                let _ = fs::rename(&backup, &target);
            }
            let rolled = restore(&replaced, log, &problem);
            return Err(rolled);
        }
        replaced.push((target.clone(), backup));
    }
    Ok(())
}

/// Classifies a file-move failure for the error message: access
/// denied, a lock held by another program, or an ordinary I/O
/// problem.
fn describe_move_error(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        // ERROR_ACCESS_DENIED: the installation directory needs
        // elevation, or the file is in use.
        Some(5) => format!("access denied ({error})"),
        // ERROR_SHARING_VIOLATION: another program holds the file.
        Some(32) => format!("the file is in use by another program ({error})"),
        _ => error.to_string(),
    }
}

fn restore(replaced: &[(PathBuf, PathBuf)], log: &InstallLog, problem: &str) -> InstallError {
    for (target, backup) in replaced.iter().rev() {
        let _ = fs::rename(backup, target);
    }
    log.line(&format!(
        "replacement failed, previous files restored: {problem}"
    ));
    InstallError::RolledBack(problem.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    /// Builds a real package zip containing the given entries, the
    /// way the release pipeline packages them.
    fn package_zip(dir: &Path, contents: &[(&str, &[u8])]) -> Vec<u8> {
        let zip_path = dir.join("package-source.zip");
        let file = fs::File::create(&zip_path).expect("create");
        let mut writer = zip::ZipWriter::new(file);
        let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
        for (name, bytes) in contents {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(bytes).expect("content");
        }
        let _file = writer.finish().expect("zip finished");
        fs::read(&zip_path).expect("zip bytes")
    }

    fn standard_package(dir: &Path) -> Vec<u8> {
        package_zip(
            dir,
            &[
                (APP_EXECUTABLE, b"new notepad bytes".as_slice()),
                (UPDATER_EXECUTABLE, b"new updater bytes".as_slice()),
            ],
        )
    }

    #[test]
    fn a_real_package_stages_both_executables() {
        let dir = tempfile::tempdir().expect("temp");
        let bytes = standard_package(dir.path());
        let staged = stage(&bytes, dir.path()).expect("stages");
        assert_eq!(staged.len(), 2);
        let names: Vec<String> = staged.iter().map(|(_, name)| name.clone()).collect();
        assert!(names.contains(&APP_EXECUTABLE.to_string()));
        assert!(names.contains(&UPDATER_EXECUTABLE.to_string()));
        // The staged files carry the package's content.
        let app = staged
            .iter()
            .find(|(_, name)| name == APP_EXECUTABLE)
            .expect("app staged");
        assert_eq!(
            fs::read(&app.0).expect("staged content"),
            b"new notepad bytes"
        );
    }

    #[test]
    fn a_package_missing_an_executable_is_rejected() {
        let dir = tempfile::tempdir().expect("temp");
        let bytes = package_zip(dir.path(), &[(APP_EXECUTABLE, b"only app".as_slice())]);
        let error = stage(&bytes, dir.path()).expect_err("missing entry");
        assert!(error.contains(UPDATER_EXECUTABLE));
    }

    /// A zip that tries to escape the installation directory cannot:
    /// only the two expected entry names are extracted, so nothing
    /// else is ever written.
    #[test]
    fn packages_with_unexpected_entries_are_ignored() {
        let dir = tempfile::tempdir().expect("temp");
        let bytes = package_zip(
            dir.path(),
            &[
                (APP_EXECUTABLE, b"app".as_slice()),
                (UPDATER_EXECUTABLE, b"updater".as_slice()),
                ("../escape.txt", b"no".as_slice()),
            ],
        );
        let staged = stage(&bytes, dir.path()).expect("stages");
        assert_eq!(staged.len(), 2);
        assert!(!dir.path().join("escape.txt").exists());
    }

    #[test]
    fn staged_files_replace_the_old_ones() {
        let dir = tempfile::tempdir().expect("temp");
        let install = dir.path();
        fs::write(install.join(APP_EXECUTABLE), b"old app").expect("old app");
        fs::write(install.join(UPDATER_EXECUTABLE), b"old updater").expect("old updater");

        let staged = vec![
            (
                install.join(".update-stage-notepad.exe"),
                APP_EXECUTABLE.to_string(),
            ),
            (
                install.join(".update-stage-notepad-updater.exe"),
                UPDATER_EXECUTABLE.to_string(),
            ),
        ];
        fs::write(&staged[0].0, b"new app").expect("stage app");
        fs::write(&staged[1].0, b"new updater").expect("stage updater");
        let log = InstallLog::new(install.join("updater.log"));
        replace_files(&staged, install, &log).expect("replaces");
        assert_eq!(
            fs::read(install.join(APP_EXECUTABLE)).expect("app"),
            b"new app"
        );
        assert_eq!(
            fs::read(install.join(UPDATER_EXECUTABLE)).expect("updater"),
            b"new updater"
        );
    }

    #[test]
    fn a_failed_replacement_restores_the_previous_files() {
        let dir = tempfile::tempdir().expect("temp");
        let install = dir.path();
        fs::write(install.join(APP_EXECUTABLE), b"old app").expect("old app");
        fs::write(install.join(UPDATER_EXECUTABLE), b"old updater").expect("old updater");
        // Only the first executable is staged: the second step fails.
        let staged = vec![
            (
                install.join(".update-stage-notepad.exe"),
                APP_EXECUTABLE.to_string(),
            ),
            (
                install.join(".update-stage-notepad-updater.exe"),
                UPDATER_EXECUTABLE.to_string(),
            ),
        ];
        fs::write(&staged[0].0, b"new app").expect("stage app");
        let log = InstallLog::new(install.join("updater.log"));
        let error = replace_files(&staged, install, &log).expect_err("second file missing");
        assert!(matches!(error, InstallError::RolledBack(_)));
        // The original installation still works.
        assert_eq!(
            fs::read(install.join(APP_EXECUTABLE)).expect("app"),
            b"old app"
        );
        assert_eq!(
            fs::read(install.join(UPDATER_EXECUTABLE)).expect("updater"),
            b"old updater"
        );
    }

    #[test]
    fn interrupted_replacements_are_cleaned() {
        let dir = tempfile::tempdir().expect("temp");
        let install = dir.path();
        let backup = install.join(format!("{APP_EXECUTABLE}{BACKUP_SUFFIX}"));
        let staged = install.join(".update-stage-notepad.exe");
        fs::write(&backup, b"old").expect("write");
        fs::write(&staged, b"new").expect("write");
        let keep = install.join(APP_EXECUTABLE);
        fs::write(&keep, b"current").expect("write");
        clean_interrupted_replacements(install);
        assert!(!backup.exists());
        assert!(!staged.exists());
        assert!(keep.exists());
    }

    /// The full run starts by re-verifying; unsigned input never
    /// reaches the file operations. The signed happy path is the
    /// release pipeline's acceptance test, which signs with the
    /// private key this repository never holds.
    #[test]
    fn run_install_refuses_unsigned_input() {
        let dir = tempfile::tempdir().expect("temp");
        let request = InstallRequest {
            package: dir.path().join("missing.zip"),
            manifest_bytes: Vec::new(),
            manifest_signature: [0u8; 64],
            install_dir: dir.path().to_path_buf(),
            restart_executable: APP_EXECUTABLE.to_string(),
            parent_pid: 0,
            log: dir.path().join("updater.log"),
        };
        let error =
            run_install(&request, &|_| Ok(()), &|_| Ok(())).expect_err("verification fails");
        assert!(matches!(error, InstallError::Verification(_)));
        // Nothing was staged.
        assert!(!dir.path().join(".update-stage-notepad.exe").exists());
    }

    #[test]
    fn the_log_writes_lines() {
        let dir = tempfile::tempdir().expect("temp");
        let log = InstallLog::new(dir.path().join("logs").join("updater.log"));
        log.line("first");
        log.line("second");
        let content =
            fs::read_to_string(dir.path().join("logs").join("updater.log")).expect("log exists");
        assert!(content.contains("first\n"));
        assert!(content.contains("second\n"));
    }
}
