//! Windows: apps are programs on the `PATH`, started without the console
//! window a command-line program would otherwise flash up.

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
/// What the system's file manager is called, as in "Show in …".
pub const FILE_MANAGER: &str = "File Explorer";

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

/// A shortcut label as this system writes it: the macOS symbols in the
/// text become names on a Windows keyboard.
pub fn shortcut(keys: &str) -> String {
    super::shortcut_text(keys)
}

/// Runs a command script in a new Command Prompt window, for steps that
/// ask the user questions. `/k` keeps the window open when the script is
/// done, so the last thing it printed stays on screen.
pub fn run_in_terminal(name: &str, script: &str) -> std::io::Result<()> {
    let path = std::env::temp_dir().join(format!("mergeline-{name}.cmd"));
    std::fs::write(&path, script)?;
    Command::new("cmd")
        .arg("/k")
        .arg(&path)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(drop)
}

/// Shows a notification through a NotifyIcon balloon tip, which Windows
/// turns into a toast. The texts go to the PowerShell as environment
/// variables, so nothing in them is ever read as script. The toast is
/// attributed to PowerShell, not the app — naming the app needs the
/// NotifyIcon call made in this process, and unsafe code is out.
///
/// With `click`, the PowerShell stays for a minute to hear whether the
/// toast is clicked, and then writes the request where the app looks.
pub fn show_notification(
    title: &str,
    subtitle: &str,
    body: &str,
    click: Option<&super::Click>,
) -> Result<(), String> {
    const SCRIPT: &str = concat!(
        "Add-Type -AssemblyName System.Windows.Forms; ",
        "Add-Type -AssemblyName System.Drawing; ",
        "$n = New-Object System.Windows.Forms.NotifyIcon; ",
        "$n.Icon = [System.Drawing.SystemIcons]::Information; ",
        "$n.Text = $env:MERGELINE_NOTIFY_APP; ",
        "$n.BalloonTipTitle = $env:MERGELINE_NOTIFY_TITLE; ",
        "$t = @(($env:MERGELINE_NOTIFY_SUB, $env:MERGELINE_NOTIFY_BODY) | Where-Object { $_ }) -join \"`n\"; ",
        "$n.BalloonTipText = $t.Substring(0, [Math]::Min($t.Length, 200)); ",
        "$global:clicked = $false; ",
        "$n.add_BalloonTipClicked({ ",
        "if ($env:MERGELINE_NOTIFY_CLICK_FILE) { ",
        "[System.IO.File]::WriteAllText($env:MERGELINE_NOTIFY_CLICK_FILE, $env:MERGELINE_NOTIFY_REQUEST) }; ",
        "$global:clicked = $true }); ",
        "$n.Visible = $true; ",
        "$n.ShowBalloonTip(1); ",
        "$wait = if ($env:MERGELINE_NOTIFY_CLICK_FILE) { 60 } else { 8 }; ",
        "$until = (Get-Date).AddSeconds($wait); ",
        "while (-not $global:clicked -and (Get-Date) -lt $until) { ",
        "[System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100 }; ",
        "$n.Dispose()"
    );
    let mut command = Command::new("powershell");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            SCRIPT,
        ])
        .env("MERGELINE_NOTIFY_APP", crate::platform::APP_NAME)
        .env("MERGELINE_NOTIFY_TITLE", title)
        .env("MERGELINE_NOTIFY_SUB", subtitle)
        .env("MERGELINE_NOTIFY_BODY", body)
        .env_remove("MERGELINE_NOTIFY_CLICK_FILE")
        .env_remove("MERGELINE_NOTIFY_REQUEST");
    if let Some(click) = click {
        command
            .env("MERGELINE_NOTIFY_CLICK_FILE", click.file)
            .env("MERGELINE_NOTIFY_REQUEST", click.request);
    }
    command
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
        .map_err(|err| format!("The notification could not be shown: {err}."))
}

/// Installing an update: the download is a zip holding the new
/// `mergeline.exe` at its top. Windows locks a running program for
/// overwriting but still lets it be renamed, so the swap is the same
/// shape as the macOS one — unpack beside the old, rename the old aside,
/// rename the new in. The leftover old file is swept away by the next
/// start of the app (see `main.rs`).
pub mod update {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// Where the update goes: the folder the app is running from when it
    /// can be written. `MERGELINE_UPDATE_TARGET` overrides, for tests.
    pub fn target() -> Result<PathBuf, String> {
        if let Some(target) = std::env::var_os("MERGELINE_UPDATE_TARGET") {
            return Ok(PathBuf::from(target));
        }
        let dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .ok_or("The app is not running from a folder.")?;
        if writable(&dir) {
            return Ok(dir);
        }
        Err("The app's folder cannot be written. Use the manual download.".to_string())
    }

    /// Whether a file can be made in `dir`, tried honestly rather than guessed.
    fn writable(dir: &Path) -> bool {
        let probe = dir.join(format!(".mergeline-write-test-{}", std::process::id()));
        match std::fs::File::create(&probe) {
            Ok(_) => {
                let _ = std::fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    }

    /// Unpacks a zip into `into`: the `tar` Windows ships is bsdtar, which
    /// reads zip files as readily as tarballs.
    fn unpack(zip: &Path, into: &Path) -> Result<(), String> {
        let mut command = Command::new("tar");
        command.arg("-xf").arg(zip).arg("-C").arg(into);
        mergeline_core::programs::quiet(&mut command);
        let output = command
            .output()
            .map_err(|err| format!("The update could not be unpacked: {err}"))?;
        if output.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!(
            "The update could not be unpacked{}.",
            if said.is_empty() {
                String::new()
            } else {
                format!(": {said}")
            }
        ))
    }

    /// Installs the `mergeline.exe` inside `zip` over the one in `target`.
    /// The copy is complete before anything is moved: a failure early
    /// leaves the old app exactly as it was, and the swap itself is two
    /// renames in one folder.
    pub fn install(zip: &Path, target: &Path) -> Result<(), String> {
        let staged = target.join(format!(".mergeline-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staged);
        let unpacked = std::fs::create_dir_all(&staged)
            .map_err(|err| format!("The update had nowhere to unpack: {err}"))
            .and_then(|()| unpack(zip, &staged));
        if let Err(why) = unpacked {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(why);
        }
        let staged_exe = staged.join("mergeline.exe");
        if !staged_exe.is_file() {
            let _ = std::fs::remove_dir_all(&staged);
            return Err("What was downloaded holds no app to install.".to_string());
        }

        let exe = target.join("mergeline.exe");
        let retired = target.join(format!(".mergeline-old-{}.exe", std::process::id()));
        if exe.exists()
            && let Err(err) = std::fs::rename(&exe, &retired)
        {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(format!("The old app could not be moved aside: {err}"));
        }
        if let Err(err) = std::fs::rename(&staged_exe, &exe) {
            let _ = std::fs::rename(&retired, &exe);
            let _ = std::fs::remove_dir_all(&staged);
            return Err(format!("The new app could not be moved into place: {err}"));
        }
        let _ = std::fs::remove_dir_all(&staged);
        Ok(())
    }

    /// Starts the updated app once this one has gone, then exits. The new
    /// `mergeline.exe` is already in place, so this is a plain start.
    pub fn relaunch(dir: &Path) -> ! {
        let _ = Command::new(dir.join("mergeline.exe")).spawn();
        std::process::exit(0);
    }

    /// Deletes the swapped-out copies an earlier update left behind. Called
    /// on startup, when the process that ran them is long gone.
    pub fn sweep(dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
        {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.starts_with(".mergeline-old-") || name.starts_with(".mergeline-new-") {
                let _ = std::fs::remove_dir_all(&path).or_else(|_| std::fs::remove_file(&path));
            }
        }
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

    /// A real zip holding `mergeline.exe`, made with the `tar` (bsdtar)
    /// that Windows 10 and later ship — the same tool `install` uses.
    fn make_zip(dir: &Path, zip: &Path) {
        let status = Command::new("tar")
            .arg("-acf")
            .arg(zip)
            .arg("-C")
            .arg(dir)
            .arg("mergeline.exe")
            .output()
            .unwrap();
        assert!(status.status.success(), "tar could not make the zip");
    }

    fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mergeline-selfupdate-{test}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn installing_replaces_the_exe_and_leaves_only_the_old_aside() {
        let root = scratch("replace");
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("mergeline.exe"), "the new version").unwrap();
        let zip = root.join("update.zip");
        make_zip(&source, &zip);

        let target = root.join("app");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("mergeline.exe"), "the old version").unwrap();
        update::install(&zip, &target).expect("the install succeeds");

        let written = std::fs::read_to_string(target.join("mergeline.exe")).unwrap();
        assert_eq!(written, "the new version");
        let staged = target.join(format!(".mergeline-new-{}", std::process::id()));
        assert!(!staged.exists(), "the staging folder is removed");
        update::sweep(&target);
        let leftovers: Vec<_> = std::fs::read_dir(&target)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.starts_with(".mergeline-"))
            })
            .collect();
        assert!(leftovers.is_empty(), "sweep removes the retired copy");
        assert!(target.join("mergeline.exe").is_file(), "the app stays");
    }

    #[test]
    fn a_zip_without_the_app_changes_nothing() {
        let root = scratch("corrupt");
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("mergeline.exe"), "fine").unwrap();
        let wrong = root.join("wrong");
        std::fs::create_dir_all(&wrong).unwrap();
        std::fs::write(wrong.join("readme.txt"), "not an app").unwrap();
        let zip = root.join("update.zip");
        let status = Command::new("tar")
            .arg("-acf")
            .arg(&zip)
            .arg("-C")
            .arg(&wrong)
            .arg("readme.txt")
            .output()
            .unwrap();
        assert!(status.status.success());

        let target = root.join("app");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("mergeline.exe"), "the old version").unwrap();
        let outcome = update::install(&zip, &target);
        assert!(outcome.is_err(), "a zip with no mergeline.exe is refused");
        let untouched = std::fs::read_to_string(target.join("mergeline.exe")).unwrap();
        assert_eq!(untouched, "the old version");
    }
}
