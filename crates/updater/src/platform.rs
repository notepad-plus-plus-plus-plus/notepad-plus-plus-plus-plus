//! Platform helpers for the updater process: waiting for the parent
//! and restarting the application.
//!
//! Windows uses the real Win32 primitives — `OpenProcess` +
//! `WaitForSingleObject` for the parent wait (never delay loops) and
//! `ShellExecuteW` for the elevation prompt and restart. Other
//! platforms get portable fallbacks so the installer logic builds
//! and tests everywhere.
//!
//! This is the only module in the workspace with `unsafe` blocks.
//! The workspace forbids unsafe; this crate opts out narrowly,
//! because the Win32 surface has no safe wrapper, and keeps every
//! unsafe block to one isolated FFI call with its error handling
//! right beside it.

use std::path::Path;
use std::time::Duration;

/// How long the updater waits for the parent to exit before
/// declaring failure.
const PARENT_WAIT_TIMEOUT: Duration = Duration::from_secs(30);

/// Waits until the process with `pid` exits, with
/// [`PARENT_WAIT_TIMEOUT`] as the bound. This is process
/// synchronization, not an arbitrary delay.
pub fn wait_for_parent_exit(pid: u32) -> Result<(), String> {
    wait_for_parent_exit_within(pid, PARENT_WAIT_TIMEOUT)
}

/// The testable core: waits for `pid` to exit within `timeout`.
pub fn wait_for_parent_exit_within(pid: u32, timeout: Duration) -> Result<(), String> {
    #[cfg(windows)]
    {
        wait_for_parent_exit_windows(pid, timeout)
    }
    #[cfg(not(windows))]
    {
        wait_for_parent_exit_portable(pid, timeout)
    }
}

/// Waits for a child process to exit, so tests can drive this without
/// spawning real Notepad instances.
pub fn wait_for_process_exit(pid: u32) -> Result<(), String> {
    wait_for_parent_exit_within(pid, PARENT_WAIT_TIMEOUT)
}

#[cfg(windows)]
fn wait_for_parent_exit_windows(pid: u32, timeout: Duration) -> Result<(), String> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    // SAFETY: OpenProcess with PROCESS_SYNCHRONIZE only opens a
    // handle to an existing process; a NULL return is handled below,
    // and the handle is closed on every path that acquires it.
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) };
    let Ok(process) = process else {
        // The process is already gone: that is success for our
        // purpose.
        return Ok(());
    };
    // SAFETY: WaitForSingleObject on a process handle returned by
    // OpenProcess with SYNCHRONIZE access is the documented wait; the
    // timeout bounds the call, and the return value is checked.
    let wait = unsafe { WaitForSingleObject(process, timeout.as_millis() as u32) };
    let result = if wait == WAIT_OBJECT_0 {
        Ok(())
    } else if wait == WAIT_TIMEOUT {
        Err(format!(
            "Notepad (process {pid}) did not exit within {} seconds",
            timeout.as_secs()
        ))
    } else {
        Err(format!("waiting for Notepad (process {pid}) failed"))
    };
    // SAFETY: CloseHandle on a handle OpenProcess returned is the
    // documented cleanup.
    unsafe {
        let _ = CloseHandle(process);
    }
    result
}

#[cfg(not(windows))]
fn wait_for_parent_exit_portable(pid: u32, timeout: Duration) -> Result<(), String> {
    // How often the portable parent wait polls, on platforms without
    // a wait handle.
    const POLL_INTERVAL: Duration = Duration::from_millis(50);
    let start = std::time::Instant::now();
    while process_alive(pid) {
        if start.elapsed() > timeout {
            return Err(format!(
                "Notepad (process {pid}) did not exit within {} seconds",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    Ok(())
}

#[cfg(not(windows))]
fn process_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// Starts the application at `path`, detached from the updater.
pub fn restart_application(path: &Path) -> Result<(), String> {
    let program = path.to_path_buf();
    let display = program.display().to_string();
    std::thread::spawn(move || std::process::Command::new(&program).spawn().map(|_| ()))
        .join()
        .map_err(|_| "the restart thread failed".to_string())?
        .map_err(|error| format!("could not start {display}: {error}"))
}

#[cfg(windows)]
pub use windows_only::*;

#[cfg(windows)]
mod windows_only {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    /// Relaunches this updater with an administrator prompt, keeping
    /// every argument and marking the relaunch elevated, so the
    /// elevated copy restarts Notepad as the original user. The user
    /// declining the prompt returns `false` with the previous
    /// installation untouched.
    pub fn relaunch_self_elevated() -> Result<bool, String> {
        let executable = std::env::current_exe()
            .map_err(|error| format!("the updater path is unknown: {error}"))?;
        let mut arguments = Vec::new();
        for argument in std::env::args_os().skip(1) {
            arguments.push(argument.to_string_lossy().into_owned());
        }
        arguments.push("--elevated".to_string());
        let joined = arguments.join(" ");
        relaunch_elevated(&executable, &joined)
    }

    /// Runs `program` with `arguments` under the runas verb.
    pub fn relaunch_elevated(program: &std::path::Path, arguments: &str) -> Result<bool, String> {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::PCWSTR;

        let verb: Vec<u16> = OsStr::new("runas")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file: Vec<u16> = OsStr::new(program)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let parameters: Vec<u16> = OsStr::new(arguments)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: ShellExecuteW with a null-terminated verb, file,
        // and parameters is the documented elevation prompt; the
        // result value is checked below.
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR(parameters.as_ptr()),
                None,
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW returns a value > 32 on success; the
        // "canceled by user" outcome is SE_ERR_ACCESSDENIED (5).
        let code = result.0 as isize;
        if code > 32 {
            Ok(true)
        } else if code == 5 {
            Ok(false)
        } else {
            Err(format!("the administrator prompt failed (code {code})"))
        }
    }
}

/// Starts the application through Explorer so it runs as the
/// original user, not elevated, after an elevated installation.
/// Explorer hands the launch to the shell, which starts the target
/// as the logged-in user.
#[cfg(windows)]
pub fn restart_as_user_via_explorer(path: &Path) -> Result<(), String> {
    let shown = path.to_string_lossy().into_owned();
    std::process::Command::new("explorer.exe")
        .arg(&shown)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("could not start Notepad through Explorer: {error}"))
}

/// The edition this executable belongs to. An installed edition lives
/// in the directory the uninstall registry key records; a portable
/// edition is any other copy, wherever it runs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    /// The directory matches the uninstall registration.
    Installed,
    /// No matching installation registration: a portable or
    /// development copy.
    Portable,
}

/// Detects the edition by comparing this executable's directory with
/// the installed edition's registered install location (the
/// per-machine uninstall key's `InstallLocation`, read from the
/// 64-bit registry view). Detection never fails: an unreadable
/// registry means portable.
pub fn detect_edition() -> Edition {
    detect_edition_from(
        current_install_location().as_deref(),
        current_exe_dir().as_deref(),
    )
}

/// The testable core: an installed edition's registry location and
/// this executable's directory must name the same folder.
fn detect_edition_from(registered: Option<&str>, running: Option<&str>) -> Edition {
    let (Some(registered), Some(running)) = (registered, running) else {
        return Edition::Portable;
    };
    // Path equality on Windows is case-insensitive; the registry value
    // carries a trailing separator sometimes, so both sides normalize.
    let normalize = |path: &str| {
        path.trim_end_matches(['\\', '/'])
            .to_ascii_lowercase()
            .trim_end_matches(['\\', '/'])
            .to_string()
    };
    if normalize(registered) == normalize(running) && !normalize(registered).is_empty() {
        Edition::Installed
    } else {
        Edition::Portable
    }
}

/// This executable's directory.
fn current_exe_dir() -> Option<String> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|dir| dir.to_string_lossy().into_owned())
}

/// The installed edition's registered install location, when the
/// uninstall registry key is present and records one.
#[cfg(windows)]
pub fn current_install_location() -> Option<String> {
    use windows::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegGetValueW,
    };

    const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Notepad";
    const VALUE: &str = "InstallLocation";
    let key: Vec<u16> = KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = VALUE.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = [0u16; 512];
    let mut size = (buffer.len() * 2) as u32;
    let mut kind = REG_VALUE_TYPE(0);
    // SAFETY: RegGetValueW with a fixed buffer and its size is the
    // documented single-value read; the key handle is internal and
    // needs no close.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows::core::PCWSTR(key.as_ptr()),
            windows::core::PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            Some(&mut kind),
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    let text = text.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(not(windows))]
pub fn current_install_location() -> Option<String> {
    None
}

/// Launches the downloaded and verified Windows installer in its
/// update mode: passive UI, no downgrade prompts beyond the
/// installer's own, and a relaunch of Notepad afterwards. The
/// installer's requested execution level triggers the elevation
/// prompt; the user declining yields `Ok(false)` with the previous
/// installation untouched.
pub fn launch_installer(setup_path: &Path) -> Result<bool, String> {
    #[cfg(windows)]
    {
        launch_installer_windows(setup_path)
    }
    #[cfg(not(windows))]
    {
        let _ = setup_path;
        Err("the Windows installer only runs on Windows".to_string())
    }
}

#[cfg(windows)]
fn launch_installer_windows(setup_path: &Path) -> Result<bool, String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    if !setup_path.is_file() {
        return Err(format!(
            "the downloaded installer {} is missing",
            setup_path.display()
        ));
    }
    let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = setup_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // The installer's own update switches: passive UI, relaunch after
    // install, forwarding --updated to the relaunched application.
    let parameters: Vec<u16> = "/UPDATE /R /ARGS --updated"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: ShellExecuteW with null-terminated verb, file, and
    // parameters is the documented launch; the result is checked.
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(parameters.as_ptr()),
            None,
            SW_SHOWNORMAL,
        )
    };
    let code = result.0 as isize;
    if code > 32 {
        Ok(true)
    } else if code == 5 {
        // SE_ERR_ACCESSDENIED: the elevation prompt was declined.
        Ok(false)
    } else {
        Err(format!("the installer could not be launched (code {code})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn waiting_for_a_dead_process_succeeds() {
        // This process's own pid is definitely alive; a pid that
        // does not exist is not. Pid 0 never exists as a process we
        // can wait for.
        let never = 0;
        assert!(wait_for_parent_exit_within(never, PARENT_WAIT_TIMEOUT).is_ok());
    }

    #[test]
    fn waiting_for_a_live_process_times_out() {
        // This test's own process is alive; a tiny timeout must fail
        // promptly rather than hang.
        let own = std::process::id();
        let started = Instant::now();
        let result = wait_for_parent_exit_within(own, Duration::from_millis(200));
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn restarting_a_missing_file_reports_the_reason() {
        let error = restart_application(Path::new("/definitely/not/notepad.exe"))
            .expect_err("missing file");
        assert!(error.contains("could not start"));
    }

    #[test]
    fn edition_detection_compares_directories_case_insensitively() {
        assert_eq!(
            detect_edition_from(
                Some("C:\\Program Files\\Notepad"),
                Some("C:\\Program Files\\Notepad"),
            ),
            Edition::Installed
        );
        assert_eq!(
            detect_edition_from(
                Some("c:\\program files\\notepad\\"),
                Some("C:\\PROGRAM FILES\\NOTEPAD"),
            ),
            Edition::Installed
        );
        assert_eq!(
            detect_edition_from(
                Some("C:\\Program Files\\Notepad"),
                Some("C:\\Downloads\\Notepad"),
            ),
            Edition::Portable
        );
        assert_eq!(detect_edition_from(None, Some("C:\\x")), Edition::Portable);
        assert_eq!(detect_edition_from(Some("C:\\x"), None), Edition::Portable);
        assert_eq!(detect_edition_from(Some(""), Some("")), Edition::Portable);
    }
}
