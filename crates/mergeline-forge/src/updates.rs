//! Looks for a newer release of the app on GitHub.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

/// How this system's download ends, among the files of a release: the disk
/// image on macOS, the installer on Windows, the AppImage on Linux. A release
/// without one offers its page instead.
#[cfg(target_os = "macos")]
const INSTALLER_SUFFIX: &str = ".dmg";
#[cfg(windows)]
const INSTALLER_SUFFIX: &str = "-setup.exe";
#[cfg(all(unix, not(target_os = "macos")))]
const INSTALLER_SUFFIX: &str = ".AppImage";

/// How the download the app installs itself ends: the same file on macOS
/// and Linux, where the app is a single thing, but a zip on Windows —
/// the setup program there cannot replace the running app in place the
/// way the new `mergeline.exe` inside a zip can.
#[cfg(target_os = "macos")]
const UPDATE_SUFFIX: &str = INSTALLER_SUFFIX;
#[cfg(windows)]
const UPDATE_SUFFIX: &str = "-windows.zip";
#[cfg(all(unix, not(target_os = "macos")))]
const UPDATE_SUFFIX: &str = INSTALLER_SUFFIX;

/// The repository whose releases are the app's updates.
pub const RELEASE_REPO: &str = "doanthaibao/universal-git-desktop";

/// A published release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The version without its `v`, e.g. `0.2.0`.
    pub version: String,
    /// What changed, as written for the release.
    pub notes: String,
    /// The release's page on GitHub.
    pub page: String,
    /// The installer a person downloads, if the release has one.
    pub download: Option<String>,
    /// What the app itself downloads and installs in place, if the
    /// release has one (on Windows the zip, not the setup program).
    pub update: Option<String>,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

/// The numbers of a version such as `v0.12.3`; anything after them (a
/// pre-release tag, say) is ignored.
fn numbers(version: &str) -> Vec<u64> {
    version
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map_while(|part| part.parse().ok())
        .collect()
}

/// Whether `candidate` is a later version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (mut candidate, mut current) = (numbers(candidate), numbers(current));
    let length = candidate.len().max(current.len());
    candidate.resize(length, 0);
    current.resize(length, 0);
    candidate > current
}

/// The latest published release. `MERGELINE_UPDATE_API` replaces GitHub's API
/// address, for tests.
pub fn latest_release() -> Result<Release, String> {
    let base = std::env::var("MERGELINE_UPDATE_API")
        .unwrap_or_else(|_| "https://api.github.com".to_string());
    let url = format!(
        "{}/repos/{RELEASE_REPO}/releases/latest",
        base.trim_end_matches('/')
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent("mergeline")
        .build()
        .into();
    let mut response = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| format!("GitHub could not be reached: {err}."))?;
    match response.status().as_u16() {
        200 => {}
        404 => return Err("No release has been published yet.".to_string()),
        403 | 429 => {
            return Err(
                "GitHub is limiting requests from this network. Try again in a while.".to_string(),
            );
        }
        status => return Err(format!("GitHub answered with status {status}.")),
    }
    let release: ApiRelease = response
        .body_mut()
        .read_json()
        .map_err(|err| format!("GitHub's answer could not be read: {err}."))?;
    let asset = |suffix: &str| {
        release
            .assets
            .iter()
            .find(|asset| asset.name.ends_with(suffix))
            .map(|asset| asset.browser_download_url.clone())
    };
    Ok(Release {
        version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        notes: release.body.unwrap_or_default().trim().to_string(),
        page: release.html_url,
        download: asset(INSTALLER_SUFFIX),
        update: asset(UPDATE_SUFFIX),
    })
}

/// Downloads `url` to `dest`, reporting progress as (bytes so far, total
/// when the server says) after each chunk. The file is whole or the error
/// says what broke; a partial download is removed.
pub fn download(
    url: &str,
    dest: &Path,
    progress: impl Fn(u64, Option<u64>) + Send,
) -> Result<(), String> {
    let outcome = download_inner(url, dest, progress);
    if outcome.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    outcome
}

fn download_inner(
    url: &str,
    dest: &Path,
    progress: impl Fn(u64, Option<u64>) + Send,
) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .user_agent("mergeline")
        .build()
        .into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|err| format!("The download could not start: {err}."))?;
    if response.status().as_u16() != 200 {
        return Err(format!(
            "The download was answered with status {}.",
            response.status().as_u16()
        ));
    }
    let total = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    let mut file = std::fs::File::create(dest)
        .map_err(|err| format!("The download had nowhere to go: {err}."))?;
    let mut reader = response.body_mut().as_reader();
    let mut buffer = [0_u8; 65_536];
    let mut got = 0_u64;
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|err| format!("The download stopped midway: {err}."))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|err| format!("The download could not be written: {err}."))?;
        got += read as u64;
        progress(got, total);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"), "ten is more than nine");
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("0.2.1", "0.2"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(
            !is_newer("0.2.0-beta.1", "0.2.0"),
            "a pre-release of the same version is not newer"
        );
        assert!(!is_newer("nonsense", "0.1.0"));
    }
}
