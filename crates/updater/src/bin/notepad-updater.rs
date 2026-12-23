//! The update installer process.
//!
//! The application spawns this binary to replace its own executable
//! files, which Windows forbids a running process from doing. The
//! process re-verifies everything before touching a file, waits for
//! the parent to exit, swaps the files with rollback on failure, and
//! restarts Notepad.
//!
//! Exit codes:
//!
//! - 0: installed (whether Notepad restarted on its own)
//! - 2: invalid arguments
//! - 3: verification failed
//! - 4: waiting for Notepad to exit failed
//! - 5: the package was unusable
//! - 6: the installation needs an administrator, and the prompt was
//!   declined
//! - 7: the replacement failed and the previous files were restored
//! - 8: the files were replaced but Notepad could not be restarted

use std::path::{Path, PathBuf};

use npp_updater::install::{self, InstallRequest};
use npp_updater::platform;

/// The restart function the installer uses: an elevated copy
/// relaunches Notepad as the original user through Explorer; every
/// other copy starts it directly.
fn restart_function(elevated: bool) -> &'static dyn Fn(&Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        if elevated {
            return &platform::restart_as_user_via_explorer;
        }
    }
    let _ = elevated;
    &platform::restart_application
}

const EXIT_OK: i32 = 0;
const EXIT_BAD_ARGUMENTS: i32 = 2;
const EXIT_VERIFICATION: i32 = 3;
const EXIT_PARENT_WAIT: i32 = 4;
const EXIT_PACKAGE: i32 = 5;
const EXIT_ELEVATION_DECLINED: i32 = 6;
const EXIT_ROLLED_BACK: i32 = 7;
const EXIT_RESTART: i32 = 8;

struct Arguments {
    manifest: PathBuf,
    signature: PathBuf,
    package: PathBuf,
    install_dir: PathBuf,
    restart_executable: String,
    parent_pid: u32,
    log: PathBuf,
    version: bool,
    elevated: bool,
}

fn parse_arguments() -> Result<Arguments, String> {
    let mut manifest = None;
    let mut signature = None;
    let mut package = None;
    let mut install_dir = None;
    let mut restart_executable = None;
    let mut parent_pid = None;
    let mut log = None;
    let mut version = false;
    let mut elevated = false;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = |name: &str| {
            arguments
                .next()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match argument.as_str() {
            "--manifest" => manifest = Some(PathBuf::from(value("--manifest")?)),
            "--signature" => signature = Some(PathBuf::from(value("--signature")?)),
            "--package" => package = Some(PathBuf::from(value("--package")?)),
            "--install-dir" => install_dir = Some(PathBuf::from(value("--install-dir")?)),
            "--restart" => restart_executable = Some(value("--restart")?),
            "--wait-pid" => {
                let raw = value("--wait-pid")?;
                parent_pid = Some(
                    raw.parse()
                        .map_err(|_| format!("--wait-pid needs a process id, found {raw}"))?,
                );
            }
            "--log" => log = Some(PathBuf::from(value("--log")?)),
            "--version" | "-v" => version = true,
            "--elevated" => elevated = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if version {
        return Ok(Arguments {
            version: true,
            ..placeholder()
        });
    }
    let manifest = manifest.ok_or("missing --manifest")?;
    let signature = signature.ok_or("missing --signature")?;
    let package = package.ok_or("missing --package")?;
    let install_dir = install_dir.ok_or("missing --install-dir")?;
    let restart_executable = restart_executable.ok_or("missing --restart")?;
    let parent_pid = parent_pid.ok_or("missing --wait-pid")?;
    let log = log.ok_or("missing --log")?;
    Ok(Arguments {
        manifest,
        signature,
        package,
        install_dir,
        restart_executable,
        parent_pid,
        log,
        version,
        elevated,
    })
}

fn placeholder() -> Arguments {
    Arguments {
        manifest: PathBuf::new(),
        signature: PathBuf::new(),
        package: PathBuf::new(),
        install_dir: PathBuf::new(),
        restart_executable: String::new(),
        parent_pid: 0,
        log: PathBuf::new(),
        version: true,
        elevated: false,
    }
}

fn main() {
    let arguments = match parse_arguments() {
        Ok(arguments) => arguments,
        Err(problem) => {
            eprintln!("notepad-updater: {problem}");
            std::process::exit(EXIT_BAD_ARGUMENTS);
        }
    };
    if arguments.version {
        println!("notepad-updater {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let manifest_bytes = match std::fs::read(&arguments.manifest) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!(
                "notepad-updater: could not read {}: {error}",
                arguments.manifest.display()
            );
            std::process::exit(EXIT_VERIFICATION);
        }
    };
    let signature_text = match std::fs::read_to_string(&arguments.signature) {
        Ok(text) => text,
        Err(error) => {
            eprintln!(
                "notepad-updater: could not read {}: {error}",
                arguments.signature.display()
            );
            std::process::exit(EXIT_VERIFICATION);
        }
    };
    let signature = match npp_updater::keys::decode_signature(signature_text.trim()) {
        Ok(signature) => signature,
        Err(problem) => {
            eprintln!("notepad-updater: the manifest signature is malformed: {problem:?}");
            std::process::exit(EXIT_VERIFICATION);
        }
    };
    let request = InstallRequest {
        package: arguments.package,
        manifest_bytes,
        manifest_signature: signature,
        install_dir: arguments.install_dir,
        restart_executable: arguments.restart_executable,
        parent_pid: arguments.parent_pid,
        log: arguments.log,
    };
    // An elevated copy of this process restarts Notepad as the
    // original user through Explorer, so the editor never runs with
    // administrator rights just because its folder needed them.
    let restart = restart_function(arguments.elevated);
    match install::run_install(&request, &platform::wait_for_parent_exit, restart) {
        Ok(outcome) => match outcome {
            install::InstallOutcome::Installed { restarted: true } => {
                install::clean_interrupted_replacements(&request.install_dir);
                std::process::exit(EXIT_OK);
            }
            install::InstallOutcome::Installed { restarted: false } => {
                eprintln!(
                    "notepad-updater: installed, but Notepad did not restart; start it manually"
                );
                std::process::exit(EXIT_RESTART);
            }
        },
        Err(error) => {
            // Windows: a replacement that was denied may need
            // elevation. Relaunch this process with the runas prompt;
            // when the user declines, the previous installation stays
            // and the update remains cached for a retry.
            #[cfg(windows)]
            {
                if matches!(error, install::InstallError::AccessDenied(_))
                    && platform::relaunch_self_elevated().unwrap_or(false)
                {
                    // The elevated copy carries --elevated through the
                    // relaunch and continues the installation.
                    return;
                }
            }
            eprintln!("notepad-updater: {error}");
            let log_hint = format!("details: {}", request.log.display());
            eprintln!("notepad-updater: {log_hint}");
            let code = match error {
                install::InstallError::Verification(_) => EXIT_VERIFICATION,
                install::InstallError::ParentWait(_) => EXIT_PARENT_WAIT,
                install::InstallError::Package(_) => EXIT_PACKAGE,
                install::InstallError::AccessDenied(_) => EXIT_ELEVATION_DECLINED,
                install::InstallError::Locked(_) => EXIT_ROLLED_BACK,
                install::InstallError::RolledBack(_) => EXIT_ROLLED_BACK,
                install::InstallError::Restart(_) | install::InstallError::Platform(_) => {
                    EXIT_RESTART
                }
            };
            std::process::exit(code);
        }
    }
}
