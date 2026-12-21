//! Linux: apps are programs on the `PATH`, folders open with `xdg-open`,
//! and notifications go through `notify-send`.
//!
//! Installing updates is not written yet; it says so instead of pretending.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::on_path;

/// Editors the app can open files in.
pub const EDITORS: &[&str] = &["Visual Studio Code", "Cursor", "Zed", "Sublime Text"];
/// Terminals the app can open a repository in.
pub const TERMINALS: &[&str] = &[
    "Ptyxis",
    "GNOME Terminal",
    "Konsole",
    "Xfce Terminal",
    "kitty",
    "Alacritty",
    "Ghostty",
    "WezTerm",
];
/// What the system's file manager is called, as in "Show in …".
pub const FILE_MANAGER: &str = "file manager";

/// The commands an app may be installed as, in the order to look for them.
fn commands(name: &str) -> &'static [&'static str] {
    match name {
        "Visual Studio Code" => &["code"],
        "Cursor" => &["cursor"],
        // Distributions rename Zed's launcher, since `zed` was taken.
        "Zed" => &["zed", "zeditor"],
        "Sublime Text" => &["subl"],
        "Ptyxis" => &["ptyxis"],
        "GNOME Terminal" => &["gnome-terminal"],
        "Konsole" => &["konsole"],
        "Xfce Terminal" => &["xfce4-terminal"],
        "kitty" => &["kitty"],
        "Alacritty" => &["alacritty"],
        "Ghostty" => &["ghostty"],
        "WezTerm" => &["wezterm"],
        _ => &[],
    }
}

/// The program behind an app's name, if it is installed.
fn program(name: &str) -> Option<PathBuf> {
    commands(name).iter().find_map(|command| on_path(command))
}

/// Whether an app of this name is installed.
pub fn app_installed(name: &str) -> bool {
    program(name).is_some()
}

/// How each app is told where to open.
fn arguments(app: &str, path: &Path) -> Vec<std::ffi::OsString> {
    let folder = |flag: &str| {
        let mut joined = std::ffi::OsString::from(flag);
        joined.push(path);
        joined
    };
    match app {
        "Ptyxis" | "GNOME Terminal" | "Xfce Terminal" | "Ghostty" => {
            vec![folder("--working-directory=")]
        }
        "Konsole" => vec!["--workdir".into(), path.into()],
        "kitty" => vec!["--directory".into(), path.into()],
        "Alacritty" => vec!["--working-directory".into(), path.into()],
        "WezTerm" => vec!["start".into(), "--cwd".into(), path.into()],
        _ => vec![path.into()],
    }
}

/// Opens `path` in the app called `app`.
pub fn launch_app(app: &str, path: &Path) -> Result<(), String> {
    let program = program(app).ok_or_else(|| format!("{app} is not installed."))?;
    Command::new(program)
        .args(arguments(app, path))
        .spawn()
        .map(drop)
        .map_err(|err| format!("{app} could not be started: {err}."))
}

/// Opens a web address in the default browser.
pub fn open_in_browser(url: &str) {
    let _ = Command::new("xdg-open").arg(url).spawn();
}

/// Shows a folder in the file manager.
pub fn reveal(path: &Path) {
    let _ = Command::new("xdg-open").arg(path).spawn();
}

/// A shortcut label as this system writes it: the macOS symbols in the
/// text become names on a Linux keyboard.
pub fn shortcut(keys: &str) -> String {
    super::shortcut_text(keys)
}

/// How each terminal is told to run `script` and stay open after it: `sh`
/// reads the file, then an interactive shell takes over so the last thing
/// it printed stays on screen.
fn script_command(terminal: &str, script: &Path) -> Vec<std::ffi::OsString> {
    let quoted = script.display().to_string().replace('\'', r"'\''");
    let command = format!("sh '{quoted}'; exec \"${{SHELL:-/bin/sh}}\"");
    let run = |flag: &str| -> Vec<std::ffi::OsString> {
        [flag, "sh", "-c", command.as_str()]
            .iter()
            .map(std::ffi::OsString::from)
            .collect()
    };
    match terminal {
        "Ptyxis" | "GNOME Terminal" => run("--"),
        "Konsole" | "Alacritty" | "Ghostty" => run("-e"),
        "Xfce Terminal" => run("-x"),
        "WezTerm" => ["start", "--"]
            .iter()
            .chain(["sh", "-c", command.as_str()].iter())
            .map(std::ffi::OsString::from)
            .collect(),
        "kitty" => ["sh", "-c", command.as_str()]
            .iter()
            .map(std::ffi::OsString::from)
            .collect(),
        _ => vec![],
    }
}

/// Runs a shell script in a new window of the chosen terminal, for steps
/// that ask the user questions.
pub fn run_in_terminal(name: &str, script: &str) -> std::io::Result<()> {
    let path = std::env::temp_dir().join(format!("mergeline-{name}.sh"));
    std::fs::write(&path, script)?;
    let found = crate::platform::chosen_app(TERMINALS, &crate::platform::prefs().terminal)
        .and_then(|terminal| program(terminal).map(|program| (terminal, program)));
    let Some((terminal, program)) = found else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no terminal app was found to run the sign-in in",
        ));
    };
    Command::new(program)
        .args(script_command(terminal, &path))
        .spawn()
        .map(drop)
}

/// The arguments for `notify-send`. With `wait_for_click` it stays until
/// the notification is closed and prints `default` if it was clicked.
fn notify_arguments(title: &str, subtitle: &str, body: &str, wait_for_click: bool) -> Vec<String> {
    let mut arguments = vec![
        "--app-name".to_string(),
        crate::platform::APP_NAME.to_string(),
    ];
    if wait_for_click {
        arguments.extend(["--action=default=Open".to_string(), "--wait".to_string()]);
    }
    arguments.extend([
        "--".to_string(),
        title.to_string(),
        format!("{subtitle}\n{body}"),
    ]);
    arguments
}

/// Shows a notification through `notify-send`, which desktops ship with
/// their notification service. The texts are arguments, never a script.
///
/// With `click`, `notify-send` is asked to wait and say whether the
/// notification was clicked (it can since libnotify 0.7.10); a thread
/// waits with it and writes the request where the app looks. An older
/// `notify-send` refuses those options, and the notification is shown
/// without them.
pub fn show_notification(
    title: &str,
    subtitle: &str,
    body: &str,
    click: Option<&super::Click>,
) -> Result<(), String> {
    let send = on_path("notify-send")
        .ok_or("Notifications need notify-send (the libnotify tools), which is not installed.")?;
    let plain = {
        let send = send.clone();
        let arguments = notify_arguments(title, subtitle, body, false);
        move || {
            Command::new(send)
                .args(arguments)
                .stdin(std::process::Stdio::null())
                .spawn()
                .map(drop)
                .map_err(|err| format!("The notification could not be shown: {err}."))
        }
    };
    let Some(click) = click else {
        return plain();
    };
    let arguments = notify_arguments(title, subtitle, body, true);
    let (request, file) = (click.request.to_string(), click.file.to_path_buf());
    std::thread::spawn(move || {
        let waited = Command::new(send)
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .output();
        match waited {
            Ok(output) if output.status.success() => {
                if String::from_utf8_lossy(&output.stdout).trim() == "default" {
                    let _ = std::fs::write(file, request);
                }
            }
            // An older notify-send, or one that could not wait: show it plainly.
            _ => {
                let _ = plain();
            }
        }
    });
    Ok(())
}

/// Installing an update from inside the app: not written yet, so the app
/// offers the release's page instead.
pub mod update {
    use std::path::{Path, PathBuf};

    const NOT_YET: &str = "Installing updates from inside the app is not available on Linux yet. Use the release page.";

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
    fn each_terminal_is_told_the_folder_its_own_way() {
        let path = Path::new("/home/ada/code");
        assert_eq!(
            arguments("Ptyxis", path),
            ["--working-directory=/home/ada/code"]
        );
        assert_eq!(
            arguments("GNOME Terminal", path),
            ["--working-directory=/home/ada/code"]
        );
        assert_eq!(arguments("Konsole", path), ["--workdir", "/home/ada/code"]);
        assert_eq!(
            arguments("WezTerm", path),
            ["start", "--cwd", "/home/ada/code"]
        );
        assert_eq!(arguments("Visual Studio Code", path), ["/home/ada/code"]);
    }

    #[test]
    fn each_terminal_runs_the_script_its_own_way() {
        let path = Path::new("/tmp/mergeline-sign-in-gh.sh");
        let command = |terminal: &str| {
            script_command(terminal, path)
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(command("Ptyxis")[..3], ["--", "sh", "-c"]);
        assert_eq!(command("GNOME Terminal")[..3], ["--", "sh", "-c"]);
        assert_eq!(command("Konsole")[0], "-e");
        assert_eq!(command("Alacritty")[0], "-e");
        assert_eq!(command("Xfce Terminal")[0], "-x");
        assert_eq!(command("WezTerm")[..2], ["start", "--"]);
        assert_eq!(command("kitty")[..2], ["sh", "-c"]);
        // Whatever the terminal, the script runs and a shell keeps the
        // window open for what it printed.
        let last = command("GNOME Terminal").pop().unwrap();
        assert!(last.contains("sh '/tmp/mergeline-sign-in-gh.sh'"), "{last}");
        assert!(last.contains("exec"), "{last}");
    }

    #[test]
    fn a_notification_that_leads_somewhere_waits_to_hear_of_a_click() {
        let plain = notify_arguments("Review requested", "acme/app#7", "Add search", false);
        assert!(!plain.iter().any(|a| a == "--wait"));
        let waiting = notify_arguments("Review requested", "acme/app#7", "Add search", true);
        assert!(waiting.contains(&"--action=default=Open".to_string()));
        assert!(waiting.contains(&"--wait".to_string()));
        // The texts come after `--`, so a title starting with a dash is a title.
        let dash = waiting.iter().position(|a| a == "--").unwrap();
        assert_eq!(waiting[dash + 1], "Review requested");
        assert_eq!(waiting[dash + 2], "acme/app#7\nAdd search");
    }

    #[test]
    fn every_listed_app_has_a_command_to_look_for() {
        // Whether it is installed here does not matter; a name without a
        // command would be a row in Settings that can never be chosen.
        for name in EDITORS.iter().chain(TERMINALS) {
            assert!(!commands(name).is_empty(), "{name} has no command");
        }
    }
}
