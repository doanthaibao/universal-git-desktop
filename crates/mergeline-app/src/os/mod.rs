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

pub use system::{
    EDITORS, TERMINALS, app_installed, launch_app, open_in_browser, reveal, run_in_terminal,
    show_notification, update,
};

/// Where a program is on the `PATH`. macOS finds apps by their bundles
/// instead, so it has no use for this.
#[cfg(not(target_os = "macos"))]
fn on_path(program: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    mergeline_core::programs::candidates(std::env::split_paths(&path), program)
        .find(|path| path.is_file())
}
