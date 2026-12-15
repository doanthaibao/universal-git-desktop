//! Windows: apps are programs on the `PATH`, started without the console
//! window a command-line program would otherwise flash up.
//!
//! Signing in through a terminal, notifications and installing updates are
//! not written yet; each says so instead of pretending.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::on_path;

/// Start a program with no console window of its own.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Start a console program in a new console window.
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// Editors the app can open files in.
pub const EDITORS: &[&str] = &["Visual Studio Code", "Cursor", "Zed", "Sublime Text"];
/// Terminals the app can open a repository in.
pub const TERMINALS: &[&str] = &[
    "Windows Terminal",
    "PowerShell",
    "Command Prompt",
    "Git Bash",
];

/// The commands an app may be installed as, in the order to look for them.
fn commands(name: &str) -> &'static [&'static str] {
    match name {
        "Visual Studio Code" => &["code"],
        "Cursor" => &["cursor"],
        "Zed" => &["zed"],
        "Sublime Text" => &["subl"],
        "Windows Terminal" => &["wt"],
        "PowerShell" => &["pwsh", "powershell"],
        "Command Prompt" => &["cmd"],
        "Git Bash" => &["git-bash"],
        _ => &[],
    }
}

/// The program behind an app's name, if it is installed.
fn program(name: &str) -> Option<PathBuf> {
    commands(name)
        .iter()
        .find_map(|command| on_path(command))
        .or_else(|| match name {
            "Windows Terminal" => windows_terminal_alias(),
            "Git Bash" => git_bash_beside_git(),
            _ => None,
        })
}

/// Windows Terminal is on the `PATH` as an "app execution alias", a kind of
/// link that does not always read as an ordinary file.
fn windows_terminal_alias() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join("wt.exe"))
        .find(|alias| alias.symlink_metadata().is_ok())
}

/// Git Bash sits beside Git, which puts only its `cmd` folder on the `PATH`.
fn git_bash_beside_git() -> Option<PathBuf> {
    let git = on_path("git")?;
    let bash = git.parent()?.parent()?.join("git-bash.exe");
    bash.is_file().then_some(bash)
}

/// Whether an app of this name is installed.
pub fn app_installed(name: &str) -> bool {
    program(name).is_some()
}

/// Opens `path` in the app called `app`.
pub fn launch_app(app: &str, path: &Path) -> Result<(), String> {
    let program = program(app).ok_or_else(|| format!("{app} is not installed."))?;
    let mut command = Command::new(program);
    match app {
        "Windows Terminal" => {
            command.arg("-d").arg(path);
        }
        "PowerShell" | "Command Prompt" => {
            command.current_dir(path).creation_flags(CREATE_NEW_CONSOLE);
        }
        "Git Bash" => {
            command.arg(format!("--cd={}", path.display()));
        }
        // Editors start through a small script (`code.cmd`), whose console
        // has nothing to show.
        _ => {
            command.arg(path).creation_flags(CREATE_NO_WINDOW);
        }
    }
    command
        .spawn()
        .map(drop)
        .map_err(|err| format!("{app} could not be started: {err}."))
}

/// Opens a web address in the default browser. The address goes straight to
/// the system's handler for addresses — never through `cmd`, where an `&`
/// in it would start a second command.
pub fn open_in_browser(url: &str) {
    let _ = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
}

/// Shows a folder in File Explorer.
pub fn reveal(path: &Path) {
    let _ = Command::new("explorer").arg(path).spawn();
}

/// Not written yet: the sign-in scripts are for a Unix shell.
pub fn run_in_terminal(_name: &str, _script: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "signing in from the app is not available on Windows yet; run the tool's own sign-in in a terminal, or paste a token",
    ))
}

/// Not written yet.
pub fn show_notification(_title: &str, _subtitle: &str, _body: &str) -> Result<(), String> {
    Err("Notifications are not available on Windows yet.".to_string())
}

/// Installing an update from inside the app: not written yet, so the app
/// offers the release's page instead.
pub mod update {
    use std::path::{Path, PathBuf};

    const NOT_YET: &str = "Installing updates from inside the app is not available on Windows yet. Use the release page.";

    pub fn target() -> Result<PathBuf, String> {
        Err(NOT_YET.to_string())
    }

    pub fn install(_download: &Path, _target: &Path) -> Result<(), String> {
        Err(NOT_YET.to_string())
    }

    pub fn relaunch(_target: &Path) -> ! {
        std::process::exit(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_app_has_a_command_to_look_for() {
        // Whether it is installed here does not matter; a name without a
        // command would be a row in Settings that can never be chosen.
        for name in EDITORS.iter().chain(TERMINALS) {
            assert!(!commands(name).is_empty(), "{name} has no command");
        }
    }

    #[test]
    fn the_command_prompt_is_always_there() {
        assert!(app_installed("Command Prompt"));
    }
}
