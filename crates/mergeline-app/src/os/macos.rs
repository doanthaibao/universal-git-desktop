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

/// The helper that posts the app's notifications, when the app runs from
/// its bundle: `<App>.app/Contents/Helpers/<Helper>.app`, built from
/// `macos/notifier.swift`. A development build has none.
fn notifier() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let contents = exe.parent()?.parent()?;
    let helper = contents
        .join("Helpers")
        .join(format!("{} Notifications.app", crate::platform::APP_NAME));
    helper
        .join("Contents/MacOS/notifier")
        .is_file()
        .then_some(helper)
}

/// macOS takes notifications only from apps it has on its list of apps.
/// One inside another's bundle is not always there, so it is put there;
/// once a run is enough, and failing costs nothing.
fn make_known(helper: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = Command::new(
            "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister",
        )
        .arg("-f")
        .arg(helper)
        .stdin(std::process::Stdio::null())
        .output();
    });
}

/// Shows a notification, and waits to hear how that went — so call it off
/// the interface's thread. From the app's bundle it is posted by the
/// helper, under the app's own name, and a click on it leads to `click`.
/// A development build falls back to AppleScript, whose notifications
/// belong to Script Editor and lead nowhere.
pub fn show_notification(
    title: &str,
    subtitle: &str,
    body: &str,
    click: Option<&super::Click>,
) -> Result<(), String> {
    let Some(helper) = notifier() else {
        return show_with_applescript(title, subtitle, body);
    };
    make_known(&helper);
    let mut command = Command::new(helper.join("Contents/MacOS/notifier"));
    command.args(["post", title, subtitle, body]);
    if let Some(click) = click {
        command.arg(click.request).arg(click.file);
    }
    let output = command
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|err| format!("The notification could not be shown: {err}."))?;
    let said = String::from_utf8_lossy(&output.stdout).trim().to_string();
    match said.split(':').next().unwrap_or_default() {
        "posted" => Ok(()),
        "denied" => Err(format!(
            "Notifications are turned off for {name}. Allow them in System Settings > Notifications > {name}.",
            name = crate::platform::APP_NAME
        )),
        "undecided" => Err(format!(
            "macOS is asking whether {} may send notifications. Answer it, then try again.",
            crate::platform::APP_NAME
        )),
        _ if said.is_empty() => Err("The notification could not be shown.".to_string()),
        _ => Err(format!("The notification could not be shown: {said}.")),
    }
}

/// The texts are passed as arguments, never pasted into the script, so
/// nothing in a request's title can run as AppleScript.
fn show_with_applescript(title: &str, subtitle: &str, body: &str) -> Result<(), String> {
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
