use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};
use std::{env, path};

use anyhow::{Result, anyhow};
pub use warp_util::windows::{powershell_5_install_path, powershell_7_install_paths};
use warpui::{AppContext, SingletonEntity};

use crate::system::SystemInfo;
use crate::util::path::{file_exists_and_is_executable, resolve_executable};

const KASPERSKY_PROCESS_NAME: &str = "avp";
const PWSH_EXE: &str = "pwsh.exe";
const POWERSHELL_EXE: &str = "powershell.exe";
const WSL_EXE: &str = "wsl.exe";

static POWERSHELL_7_PATH: LazyLock<Option<PathBuf>> = LazyLock::new(find_powershell_7_path);
static POWERSHELL_5_PATH: LazyLock<Option<PathBuf>> = LazyLock::new(find_powershell_5_path);
static WSL_PATH: LazyLock<Option<PathBuf>> = LazyLock::new(find_wsl_path);

/// Returns the location which Warp was installed to.
#[cfg(feature = "local_fs")]
pub fn install_dir() -> Result<path::PathBuf> {
    let current_exe = env::current_exe()?;
    current_exe
        .parent()
        .map(ToOwned::to_owned)
        .ok_or(anyhow!("Unable to get install dir"))
}

/// Returns the path to the PowerShell 7 executable on the user's machine, if we
/// were able to find one.
pub fn powershell_7_path() -> Option<&'static PathBuf> {
    POWERSHELL_7_PATH.as_ref()
}

/// Returns the path to the PowerShell 5 executable on the user's machine, if we
/// were able to find one.
pub fn powershell_5_path() -> Option<&'static PathBuf> {
    POWERSHELL_5_PATH.as_ref()
}

/// Returns the path to the a PowerShell 7 or PowerShell 5 executable on the
/// user's machine, if we were able to find one. Prefers PowerShell 7.
pub fn any_powershell_path() -> Option<&'static PathBuf> {
    if let Some(path) = POWERSHELL_7_PATH.as_ref() {
        return Some(path);
    }
    POWERSHELL_5_PATH.as_ref()
}

/// Returns the path to the WSL executable on the user's machine, if we were able
/// to find one.
pub fn wsl_path() -> Option<&'static PathBuf> {
    WSL_PATH.as_ref()
}

/// Searches the user's system for a PowerShell 7 executable and returns the
/// full path to the executable.
fn find_powershell_7_path() -> Option<PathBuf> {
    for install_path in powershell_7_install_paths() {
        let exe_path = install_path.join(PWSH_EXE);
        if file_exists_and_is_executable(&exe_path) {
            return Some(exe_path);
        }
    }

    // Check if the executable is in the PATH.
    let resolved_executable = resolve_executable(PWSH_EXE).map(|path| path.into_owned());
    if resolved_executable.is_some() {
        return resolved_executable;
    }

    log::warn!("Failed to find pwsh.exe on system");
    None
}

/// Searches the user's system for a PowerShell 5 executable and returns the
/// full path to the executable.
fn find_powershell_5_path() -> Option<PathBuf> {
    // Check the default install location.
    let exe_path = powershell_5_install_path().join(POWERSHELL_EXE);
    if file_exists_and_is_executable(&exe_path) {
        return Some(exe_path);
    }

    // Check if the executable is in the PATH.
    let resolved_executable = resolve_executable(POWERSHELL_EXE).map(|path| path.into_owned());
    if resolved_executable.is_some() {
        return resolved_executable;
    }

    log::warn!("Failed to find powershell.exe on system");
    None
}

fn find_wsl_path() -> Option<PathBuf> {
    // Check the default install location.
    let system_root = std::env::var("SYSTEMROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| Path::new("C:").join("Windows"));
    let wsl_path = system_root.join("System32").join(WSL_EXE);
    if file_exists_and_is_executable(&wsl_path) {
        return Some(wsl_path);
    }

    // Check if the executable is in the PATH.
    let resolved_executable = resolve_executable(WSL_EXE).map(|path| path.into_owned());
    if resolved_executable.is_some() {
        return resolved_executable;
    }

    None
}

static KASPERSKY_RUNNING: OnceLock<bool> = OnceLock::new();

/// Determines if Kaspersky is currently running by checking if there is a
/// process with the name "avp" running.
///
/// The result is cached for the lifetime of the process: antivirus presence does not meaningfully
/// change mid-session, and the full process-table enumeration this requires is expensive enough on
/// Windows that repeating it per session bootstrap can trip the DPC watchdog.
pub fn is_kaspersky_running(ctx: &mut AppContext) -> bool {
    if let Some(cached) = KASPERSKY_RUNNING.get() {
        return *cached;
    }

    let running = SystemInfo::handle(ctx).update(ctx, |system_info, _| {
        system_info.refresh_all_processes();
        system_info
            .processes_by_name(KASPERSKY_PROCESS_NAME)
            .next()
            .is_some()
    });

    *KASPERSKY_RUNNING.get_or_init(|| running)
}
