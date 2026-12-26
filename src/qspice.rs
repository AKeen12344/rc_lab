//! Detects a local QSPICE install and opens the download page when it is missing.
//!
//! NOTE: the folder and executable names below are my best guess for a standard Windows
//! install. If your install lives elsewhere, either edit `EXE_NAMES` / `FOLDER_NAMES`, or
//! set the `QSPICE_PATH` environment variable to the full path of the QSPICE executable.
use std::path::PathBuf;

pub const DOWNLOAD_URL: &str =
    "https://www.qorvo.com/design-hub/calculators-simulation/qspice/get-qspice";

/// Executable names to look for.
const EXE_NAMES: [&str; 1] = ["QSPICE64.exe"];
/// Folder names an installer would use under Program Files and similar roots.
#[cfg(windows)]
const FOLDER_NAMES: [&str; 2] = ["QSPICE", "Qorvo\\QSPICE"];

/// Path to the QSPICE executable, if one can be found.
pub fn detect() -> Option<PathBuf> {
    detect_with(std::env::var_os("QSPICE_PATH").map(PathBuf::from))
}

/// [`detect`], given the path `QSPICE_PATH` names, if any.
fn detect_with(explicit: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Some(p);
        }
    }

    #[cfg(windows)]
    {
        let mut roots: Vec<PathBuf> = Vec::new();
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(v) = std::env::var_os(var) {
                roots.push(PathBuf::from(v));
            }
        }
        if let Some(v) = std::env::var_os("LOCALAPPDATA") {
            let v = PathBuf::from(v);
            roots.push(v.join("Programs"));
            roots.push(v);
        }
        for root in &roots {
            for folder in FOLDER_NAMES {
                for exe in EXE_NAMES {
                    let p = root.join(folder).join(exe);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }

    // Finally, anything on PATH.
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for exe in EXE_NAMES {
                let p = dir.join(exe);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Open the QSPICE download page in the default browser.
pub fn open_download() {
    let _ = open::that(DOWNLOAD_URL);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_path_wins() {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(detect_with(Some(exe.clone())), Some(exe));
    }
}
