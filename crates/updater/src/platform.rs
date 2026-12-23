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
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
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
    let result;
    // SAFETY: WaitForSingleObject on a process handle returned by
    // OpenProcess with SYNCHRONIZE access is the documented wait; the
    // timeout bounds the call, and the return value is checked.
    let wait = unsafe { WaitForSingleObject(process, timeout.as_millis() as u32) };
    result = if wait == WAIT_OBJECT_0 {
        Ok(())
    } else if wait == windows::Win32::Foundation::WAIT_TIMEOUT {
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
}
