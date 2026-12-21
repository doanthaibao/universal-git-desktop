//! What each operating system does its own way: opening other apps, showing
//! a folder, running a script in a terminal, notifications, and installing
//! an update. One module per system, all with the same functions; the rest
//! of the app calls these and never asks which system it is on.

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;
#[cfg(all(unix, not(target_os = "macos")))]
#[path = "linux.rs"]
mod system;

/// Where a click on a notification leads. Each system's notification
/// writes `request` into `file` when it is clicked; the app watches for
/// that file, opens the request it names, and comes forward.
pub struct Click<'a> {
    /// Which request the notification is about, as the app stores it.
    pub request: &'a str,
    /// The file the app watches for.
    pub file: &'a std::path::Path,
}

pub use system::{
    EDITORS, FILE_MANAGER, TERMINALS, app_installed, launch_app, open_in_browser, reveal,
    run_in_terminal, shortcut, show_notification, update,
};

/// Where a program is on the `PATH`. macOS finds apps by their bundles
/// instead, so it has no use for this.
#[cfg(not(target_os = "macos"))]
fn on_path(program: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    mergeline_core::programs::candidates(std::env::split_paths(&path), program)
        .find(|path| path.is_file())
}

/// What a chord means on a non-macOS keyboard, and the order it is written
/// in: ⌘ and ⌃ are Ctrl, ⌥ is Alt, ⇧ is Shift; ↩ reads as Enter. The
/// interface's text is written once with macOS's symbols; Windows and
/// Linux readers know "Ctrl+Shift+E" and "Ctrl+Enter" instead.
#[cfg(not(target_os = "macos"))]
fn shortcut_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    let chord = |out: &mut String, ctrl: bool, alt: bool, shift: bool| {
        for (held, name) in [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift")] {
            if held {
                out.push_str(name);
                out.push('+');
            }
        }
    };
    for ch in text.chars() {
        match ch {
            '⌘' | '⌃' => ctrl = true,
            '⌥' => alt = true,
            '⇧' => shift = true,
            _ => {
                chord(&mut out, ctrl, alt, shift);
                (ctrl, alt, shift) = (false, false, false);
                match ch {
                    '↩' => out.push_str("Enter"),
                    other => out.push(other),
                }
            }
        }
    }
    chord(&mut out, ctrl, alt, shift);
    while out.ends_with('+') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn macos_symbols_read_as_keyboard_names() {
        assert_eq!(super::shortcut_text("Branches  ⌘B"), "Branches  Ctrl+B");
        assert_eq!(super::shortcut_text("⇧⌘E"), "Ctrl+Shift+E");
        assert_eq!(super::shortcut_text("⌘↩"), "Ctrl+Enter");
        assert_eq!(super::shortcut_text("⌘1  ⌘2"), "Ctrl+1  Ctrl+2");
        // Text without symbols is untouched, whatever else it says.
        assert_eq!(super::shortcut_text("Open"), "Open");
    }
}
