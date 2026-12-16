//! Where a program of a given name could be, the way each system's shell
//! would look. On Windows a program is named without its extension — `git`
//! is `git.exe`, `npx` is `npx.cmd` — so each folder is tried with the
//! extensions Windows runs. Nothing here touches the disk: callers take the
//! first candidate that is a file.

use std::path::{Path, PathBuf};

/// The extensions Windows tries, in its own order of preference.
const WINDOWS_EXTENSIONS: &[&str] = &["exe", "cmd", "bat", "com"];

/// The file names `program` may have in a folder. `windows` is a parameter
/// rather than read from the build, so both answers can be tested anywhere.
pub fn file_names(program: &str, windows: bool) -> Vec<String> {
    if !windows || Path::new(program).extension().is_some() {
        return vec![program.to_string()];
    }
    WINDOWS_EXTENSIONS
        .iter()
        .map(|extension| format!("{program}.{extension}"))
        .collect()
}

/// Every path `program` could have in `folders`, in the order to try them:
/// folder by folder, and within a folder by extension.
pub fn candidates<I, P>(folders: I, program: &str) -> impl Iterator<Item = PathBuf>
where
    I: IntoIterator<Item = P>,
    P: AsRef<Path>,
{
    let names = file_names(program, cfg!(windows));
    folders.into_iter().flat_map(move |folder| {
        names
            .iter()
            .map(|name| folder.as_ref().join(name))
            .collect::<Vec<_>>()
    })
}

/// Start a program with no console window of its own (Windows).
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Keeps `command`'s child from opening a console window. On Windows a
/// windowed program starting a console one — every `git`, `gh` and `npx`
/// the app runs — would flash a console up for each; on other systems
/// there is no window to stop.
pub fn quiet(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_tries_its_extensions_and_others_take_the_name_as_given() {
        assert_eq!(file_names("git", false), ["git"]);
        assert_eq!(
            file_names("npx", true),
            ["npx.exe", "npx.cmd", "npx.bat", "npx.com"]
        );
        // A name that already says what it is stays as it is.
        assert_eq!(file_names("code.cmd", true), ["code.cmd"]);
    }

    #[test]
    fn folders_are_tried_in_order() {
        let found: Vec<PathBuf> = candidates(["first", "second"], "tool.sh").collect();
        assert_eq!(
            found,
            [
                Path::new("first").join("tool.sh"),
                Path::new("second").join("tool.sh")
            ]
        );
    }
}
