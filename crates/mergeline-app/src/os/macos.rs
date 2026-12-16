//! macOS: apps are bundles opened with `open`, scripts run in Terminal, and
//! notifications go through AppleScript.

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "macos_update.rs"]
pub mod update;

/// Editors the app can open files in, by the name macOS knows them by.
pub const EDITORS: &[&str] = &[
    "Visual Studio Code",
    "Cursor",
    "Zed",
    "Sublime Text",
    "Xcode",
];
/// Terminal apps the app can open a repository in.
pub const TERMINALS: &[&str] = &["Terminal", "iTerm", "Warp", "Ghostty"];
/// What the system's file manager is called, as in "Show in …".
pub const FILE_MANAGER: &str = "Finder";

/// Whether an app of this name is installed.
pub fn app_installed(name: &str) -> bool {
    let home = dirs::home_dir().unwrap_or_default();
    [
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        home.join("Applications"),
    ]
    .iter()
    .any(|folder| folder.join(format!("{name}.app")).exists())
}

/// Opens `path` in the app called `app`.
pub fn launch_app(app: &str, path: &Path) -> Result<(), String> {
    let status = Command::new("open")
        .arg("-a")
        .arg(app)
        .arg(path)
        .status()
        .map_err(|err| format!("{app} could not be started: {err}."))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{app} did not open {}.", path.display()))
    }
}

/// Opens a web address in the default browser.
pub fn open_in_browser(url: &str) {
    let _ = Command::new("open").arg(url).spawn();
}

/// A shortcut label as this system writes it: macOS keeps its symbols —
/// the text is already written with them.
pub fn shortcut(keys: &str) -> String {
    keys.to_string()
}

/// Shows a folder in the Finder.
pub fn reveal(path: &Path) {
    let _ = Command::new("open").arg(path).spawn();
}

/// Runs a shell script in a new Terminal window, for steps that ask the user
/// questions. A `.command` file opens in Terminal by itself, so the app needs
/// no permission to control another program.
pub fn run_in_terminal(name: &str, script: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("mergeline-{name}.command"));
    std::fs::write(&path, script)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    Command::new("open").arg(&path).spawn().map(drop)
}

/// Shows a notification. The texts are passed as arguments, never pasted
/// into the script, so nothing in a request's title can run as AppleScript.
pub fn show_notification(title: &str, subtitle: &str, body: &str) -> Result<(), String> {
    Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 3 of argv) with title (item 1 of argv) subtitle (item 2 of argv)",
            "-e",
            "end run",
            title,
            subtitle,
            body,
        ])
        .stdin(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|err| format!("The notification could not be shown: {err}."))
}
