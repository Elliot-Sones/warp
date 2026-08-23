//! Windows-specific utilities.

use std::env;
use std::path::{Path, PathBuf};

/// Attaches the current process to the console of the parent process.
///
/// This is useful for command-line interfaces that need to ensure all standard
/// output gets printed correctly when run from a terminal.
pub fn attach_to_parent_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Returns the default location where the PowerShell 5 executable
/// is usually installed.
pub fn powershell_5_install_path() -> PathBuf {
    let system_root = env::var("SYSTEMROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| Path::new("C:").join("Windows"));
    system_root
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
}

/// Returns the default locations where the PowerShell 7 executable
/// is usually installed.
///
/// The locations to search have been adapted from Windows Terminal:
/// https://github.com/microsoft/terminal/blob/e1be2f4c73b8a8d55e07a9499a72d7b943ac3fe7/src/cascadia/TerminalSettingsModel/PowershellCoreProfileGenerator.cpp#L264-L286
///
/// Adapted under the MIT License, Copyright (c) Microsoft Corporation.  See app/assets/windows/LICENSE-WINDOWS-TERMINAL.
pub fn powershell_7_install_paths() -> impl Iterator<Item = PathBuf> {
    powershell_7_program_files_paths()
        .chain(dotnet_tools_path())
        .chain(scoop_shims_path())
        .chain(microsoft_store_app_path())
}

fn powershell_7_program_files_paths() -> impl Iterator<Item = PathBuf> {
    let program_files = env::var("PROGRAMFILES")
        .map(PathBuf::from)
        .unwrap_or_else(|_| Path::new("C:").join("Program Files"));
    let program_files_paths = find_powershell_7_program_files_paths(program_files);

    // On 64 bit systems, check the "Program Files (x86)" directory.
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    let program_files_paths = {
        let program_files_x86 = env::var("PROGRAMFILES(X86)")
            .map(PathBuf::from)
            .unwrap_or_else(|_| Path::new("C:").join("Program Files (x86)"));
        program_files_paths.chain(find_powershell_7_program_files_paths(program_files_x86))
    };

    // On ARM64 systems, check the "Program Files (Arm)" directory.
    #[cfg(target_arch = "aarch64")]
    let program_files_paths = {
        let program_files_arm = env::var("PROGRAMFILES(ARM)")
            .map(PathBuf::from)
            .unwrap_or_else(|_| Path::new("C:").join("Program Files (Arm)"));
        program_files_paths.chain(find_powershell_7_program_files_paths(program_files_arm))
    };

    program_files_paths
}

/// Given a Program Files directory, return the possible install locations for
/// the PowerShell 7 executable within that directory.
fn find_powershell_7_program_files_paths(program_files: PathBuf) -> impl Iterator<Item = PathBuf> {
    // We could be more robust in our search by iterating over all subdirectories
    // of `{directory}/PowerShell`, but this simplifies the logic and it's highly
    // unlikely that users would have versions other than the hardcoded ones here.
    ["7", "7-preview"]
        .into_iter()
        .map(move |version| program_files.join("PowerShell").join(version))
}

fn dotnet_tools_path() -> Option<PathBuf> {
    env::var("USERPROFILE")
        .map(PathBuf::from)
        .map(|user_profile| user_profile.join(".dotnet").join("tools"))
        .ok()
}

fn scoop_shims_path() -> Option<PathBuf> {
    env::var("USERPROFILE")
        .map(PathBuf::from)
        .map(|user_profile| user_profile.join("scoop").join("shims"))
        .ok()
}

fn microsoft_store_app_path() -> Option<PathBuf> {
    let windows_base_dirs = directories::BaseDirs::new()?;
    let mut microsoft_store_app_path = PathBuf::from(windows_base_dirs.data_local_dir());
    microsoft_store_app_path.push("Microsoft");
    microsoft_store_app_path.push("WindowsApps");
    Some(microsoft_store_app_path)
}
