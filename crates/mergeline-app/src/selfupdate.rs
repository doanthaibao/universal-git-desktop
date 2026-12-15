//! Replacing the running app with a downloaded release: mount the disk
//! image, copy the new bundle in next to the old, swap them, and restart.
//! Every step is a small honest command — hdiutil, ditto, mv — so a failure
//! says what broke in the system's own words.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs `program` with `args`, giving back its stderr-or-stdout when it fails.
fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|err| format!("{program} could not run: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let said = if said.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    } else {
        said
    };
    Err(format!(
        "{program} failed{}.",
        if said.is_empty() {
            String::new()
        } else {
            format!(": {said}")
        }
    ))
}

/// The bundle the app is running from — the `.app` above the executable.
pub fn current_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .map(Path::to_path_buf)
}

/// Where the update goes: the running bundle when its folder can be written,
/// `/Applications` when the app was launched from somewhere that cannot
/// (a mounted disk image, say). `MERGELINE_UPDATE_TARGET` overrides, for tests.
pub fn target_bundle() -> Result<PathBuf, String> {
    if let Some(target) = std::env::var_os("MERGELINE_UPDATE_TARGET") {
        return Ok(PathBuf::from(target));
    }
    let bundle = current_bundle().ok_or("The app is not running from a bundle.")?;
    if writable(bundle.parent().unwrap_or(Path::new("/"))) {
        return Ok(bundle);
    }
    let name = bundle
        .file_name()
        .ok_or("The bundle has no name.")?
        .to_os_string();
    let applications = Path::new("/Applications").join(name);
    if writable(Path::new("/Applications")) {
        return Ok(applications);
    }
    Err(
        "Neither the app's folder nor /Applications can be written. Use the manual download."
            .to_string(),
    )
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

/// A mount point that detaches when dropped, so a failure mid-install never
/// leaves a disk image hanging around.
struct Mount(PathBuf);

impl Mount {
    fn attach(dmg: &Path) -> Result<Mount, String> {
        // Unique per attach: tests mount several images at once.
        static SERIAL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let point =
            std::env::temp_dir().join(format!("mergeline-update-{}-{serial}", std::process::id()));
        let attach = || {
            run(
                "hdiutil",
                &[
                    "attach",
                    "-nobrowse",
                    "-readonly",
                    "-mountpoint",
                    &point.to_string_lossy(),
                    &dmg.to_string_lossy(),
                ],
            )
        };
        // The disk-image service is busy at times — several images at once,
        // or one just detached — and says so with EAGAIN. Waiting a moment
        // and asking again is the cure; any other failure is final.
        let mut tries = 0;
        loop {
            match attach() {
                Ok(_) => return Ok(Mount(point)),
                Err(why) if why.contains("Resource temporarily unavailable") && tries < 5 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(500 * tries));
                }
                Err(why) => return Err(why),
            }
        }
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        let _ = Command::new("hdiutil")
            .args(["detach", "-quiet", &self.0.to_string_lossy()])
            .output();
    }
}

/// Installs the bundle inside `dmg` over `target`. The copy is complete
/// before anything is moved: a failure early leaves the old app exactly as
/// it was, and the swap itself is two renames on one volume.
pub fn install_dmg(dmg: &Path, target: &Path) -> Result<(), String> {
    let mount = Mount::attach(dmg)?;
    let new_app = std::fs::read_dir(&mount.0)
        .map_err(|err| format!("The mounted image could not be read: {err}"))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .ok_or("The disk image holds no app to install.")?;

    let parent = target
        .parent()
        .ok_or("The bundle has no folder around it.")?;
    let staged = parent.join(".mergeline-new.app");
    let retired = parent.join(".mergeline-old.app");
    let _ = std::fs::remove_dir_all(&staged);
    let _ = std::fs::remove_dir_all(&retired);

    run(
        "ditto",
        &[&new_app.to_string_lossy(), &staged.to_string_lossy()],
    )
    .map_err(|err| format!("The new app could not be copied out of the image. {err}"))?;
    if !staged.join("Contents/Info.plist").is_file() {
        let _ = std::fs::remove_dir_all(&staged);
        return Err("What was copied is not an app bundle.".to_string());
    }
    // The download never passed through a browser, so it carries no
    // quarantine — strip it anyway, in case one ever arrives.
    let _ = Command::new("xattr")
        .args(["-dr", "com.apple.quarantine", &staged.to_string_lossy()])
        .output();

    if target.exists()
        && let Err(err) = std::fs::rename(target, &retired)
    {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(format!("The old app could not be moved aside: {err}"));
    }
    if let Err(err) = std::fs::rename(&staged, target) {
        // The old bundle is sitting next to us; put it back before reporting.
        let _ = std::fs::rename(&retired, target);
        let _ = std::fs::remove_dir_all(&staged);
        return Err(format!("The new app could not be moved into place: {err}"));
    }
    let _ = std::fs::remove_dir_all(&retired);
    Ok(())
}

/// Starts the updated app once this one has gone, then exits. The waiter is
/// a detached shell watching for this process to end; `open` finds the new
/// bundle where the old one was.
pub fn relaunch(app: &Path) -> ! {
    let pid = std::process::id();
    let quoted = app.to_string_lossy().replace('\'', "'\\''");
    let script = format!("while kill -0 {pid} 2>/dev/null; do sleep 0.2; done; open '{quoted}'");
    let _ = Command::new("/bin/sh")
        .args(["-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// A minimal but genuine app bundle holding `marker` in its executable.
    fn make_app(dir: &Path, name: &str, marker: &str) -> PathBuf {
        let app = dir.join(name);
        let macos = app.join("Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), b"<plist/>").unwrap();
        std::fs::write(macos.join("test-app"), marker).unwrap();
        app
    }

    /// A real disk image holding what `dir` holds.
    fn make_dmg(dir: &Path, dmg: &Path) {
        let status = Command::new("hdiutil")
            .args([
                "create",
                "-volname",
                "fixture",
                "-srcfolder",
                &dir.to_string_lossy(),
                "-ov",
                "-format",
                "UDZO",
                &dmg.to_string_lossy(),
            ])
            .output()
            .unwrap();
        assert!(status.status.success(), "hdiutil create failed");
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
    fn installing_replaces_the_bundle_and_leaves_no_debris() {
        let root = scratch("replace");
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        make_app(&source, "Test App.app", "the new version");
        let dmg = root.join("update.dmg");
        make_dmg(&source, &dmg);

        let target = make_app(&root, "Test App.app", "the old version");
        install_dmg(&dmg, &target).expect("the install succeeds");

        let written = std::fs::read_to_string(target.join("Contents/MacOS/test-app")).unwrap();
        assert_eq!(written, "the new version");
        assert!(
            !root.join(".mergeline-new.app").exists() && !root.join(".mergeline-old.app").exists(),
            "no staging or retired bundle is left behind"
        );
    }

    #[test]
    fn an_image_without_an_app_changes_nothing() {
        let root = scratch("corrupt");
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("readme.txt"), "not an app").unwrap();
        let dmg = root.join("update.dmg");
        make_dmg(&source, &dmg);

        let target = make_app(&root, "Test App.app", "the old version");
        let outcome = install_dmg(&dmg, &target);
        assert!(outcome.is_err(), "an image with no app is refused");
        let untouched = std::fs::read_to_string(target.join("Contents/MacOS/test-app")).unwrap();
        assert_eq!(untouched, "the old version");
    }

    #[test]
    fn installing_into_an_empty_folder_is_a_fresh_install() {
        let root = scratch("fresh");
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        make_app(&source, "Test App.app", "the only version");
        let dmg = root.join("update.dmg");
        make_dmg(&source, &dmg);

        let target = root.join("Test App.app");
        install_dmg(&dmg, &target).expect("a fresh install succeeds");
        assert!(target.join("Contents/Info.plist").is_file());
    }
}
