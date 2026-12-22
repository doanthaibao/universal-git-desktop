//! What the app keeps and asks of the system: settings, the lists it
//! remembers, the folder picker. What differs between systems is in `os`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The app's name, as shown to the user.
pub const APP_NAME: &str = "Universal Git Desktop";

/// How many recent repositories are remembered.
const RECENT_LIMIT: usize = 12;

/// Asks the user for a folder. `None` if they cancel.
pub async fn pick_folder() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Open a repository")
        .pick_folder()
        .await
        .map(|folder| folder.path().to_path_buf())
}

/// A folder dialog with its own words, for choosing where a clone goes.
pub async fn pick_folder_for(title: &str) -> Option<PathBuf> {
    // The end-to-end check cannot click a native dialog, so it names the
    // folder itself.
    if let Some(path) = std::env::var_os("MERGELINE_PICK_FOLDER") {
        return Some(PathBuf::from(path));
    }
    rfd::AsyncFileDialog::new()
        .set_title(title)
        .pick_folder()
        .await
        .map(|folder| folder.path().to_path_buf())
}

/// Where the app keeps its own files. `MERGELINE_CONFIG_DIR` overrides the
/// system location, so tests never touch the user's real list.
pub(crate) fn config_dir() -> Option<PathBuf> {
    match std::env::var_os("MERGELINE_CONFIG_DIR") {
        Some(dir) => Some(PathBuf::from(dir)),
        None => {
            let base = dirs::config_dir()?;
            let folder = base.join(APP_NAME);
            // Carry over what was saved under the app's earlier names.
            for earlier in ["Universal Git Mergeline", "Mergeline"] {
                let earlier = base.join(earlier);
                if !folder.exists() && earlier.is_dir() {
                    let _ = std::fs::rename(&earlier, &folder);
                }
            }
            Some(folder)
        }
    }
}

/// Recently opened repositories, most recent first.
pub fn load_recent() -> Vec<PathBuf> {
    let Some(dir) = config_dir() else {
        return Vec::new();
    };
    let file = dir.join("recent.json");
    let Some(mut recent) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<PathBuf>>(&text).ok())
    else {
        return Vec::new();
    };
    // Recent paths are synced between machines, but an absolute path from
    // another OS (for example C:\\Work on macOS) cannot be opened here.
    // Drop unavailable entries before startup can try to open one.
    let previous_len = recent.len();
    recent.retain(|path| path.is_dir());
    if recent.len() != previous_len
        && let Ok(text) = serde_json::to_string_pretty(&recent)
    {
        let _ = std::fs::write(file, text);
    }
    recent
}

/// Returns `recent` with `path` moved to the front, and saves the list.
/// Failing to save only costs the convenience, so it is not reported.
pub fn remember(mut recent: Vec<PathBuf>, path: PathBuf) -> Vec<PathBuf> {
    recent.retain(|other| *other != path);
    recent.insert(0, path);
    recent.truncate(RECENT_LIMIT);
    if let Some(dir) = config_dir()
        && std::fs::create_dir_all(&dir).is_ok()
        && let Ok(text) = serde_json::to_string_pretty(&recent)
    {
        let _ = std::fs::write(dir.join("recent.json"), text);
    }
    recent
}

/// Opens `url` in the user's default browser. Only web addresses are opened:
/// the address comes from a forge's answer, and anything else could start
/// another program.
pub fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    crate::os::open_in_browser(url);
}

/// Runs a script in a new terminal window, for steps that ask the user
/// questions.
pub fn run_in_terminal(name: &str, script: &str) -> std::io::Result<()> {
    crate::os::run_in_terminal(name, script)
}

/// Which colours the app uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the operating system's light or dark appearance.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// The value of the page's `data-theme` attribute; empty for `System`,
    /// which leaves the choice to the stylesheet's media query.
    /// The appearance to ask the window for; `None` follows the system.
    pub fn window(self) -> Option<dioxus::desktop::tao::window::Theme> {
        match self {
            Theme::System => None,
            Theme::Light => Some(dioxus::desktop::tao::window::Theme::Light),
            Theme::Dark => Some(dioxus::desktop::tao::window::Theme::Dark),
        }
    }

    pub fn attribute(self) -> &'static str {
        match self {
            Theme::System => "",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    pub fn from_attribute(value: &str) -> Theme {
        match value {
            "light" => Theme::Light,
            "dark" => Theme::Dark,
            _ => Theme::System,
        }
    }
}

pub use crate::os::{EDITORS, TERMINALS};

/// Whether an app of this name is installed. With `MERGELINE_OPEN_LOG` set
/// (tests), every app counts as installed.
pub fn app_installed(name: &str) -> bool {
    std::env::var_os("MERGELINE_OPEN_LOG").is_some() || crate::os::app_installed(name)
}

/// The app to use from `apps`: the one named `choice` if it is installed,
/// otherwise the first that is. An empty `choice` asks for the first.
pub fn chosen_app(apps: &'static [&'static str], choice: &str) -> Option<&'static str> {
    apps.iter()
        .copied()
        .find(|name| *name == choice)
        .filter(|name| app_installed(name))
        .or_else(|| apps.iter().copied().find(|name| app_installed(name)))
}

/// Opens `path` in the app called `app`. With `MERGELINE_OPEN_LOG` set, the
/// request is written to that file and nothing is opened.
pub fn open_in_app(app: &str, path: &std::path::Path) -> Result<(), String> {
    if let Some(log) = std::env::var_os("MERGELINE_OPEN_LOG") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .map_err(|err| err.to_string())?;
        return writeln!(file, "{app}\t{}", path.display()).map_err(|err| err.to_string());
    }
    crate::os::launch_app(app, path)
}

/// How text and code are shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Size of the interface's text, in pixels.
    pub text_size: u8,
    /// Size of code in diffs, in pixels.
    pub code_size: u8,
    /// Tighter rows in lists.
    pub compact: bool,
    /// Colour code by its syntax.
    pub highlight: bool,
    /// How many columns a tab takes in a diff.
    pub tab_width: u8,
    /// Leave lines that differ only in spacing out of local diffs.
    pub hide_whitespace: bool,
    /// The editor to open files in, by the name `EDITORS` knows it by;
    /// empty means the first one installed. Stored by name so the choice
    /// means the same thing on every system when settings sync.
    #[serde(default, deserialize_with = "de_editor")]
    pub editor: String,
    /// The terminal app, chosen the same way from [`TERMINALS`].
    #[serde(default, deserialize_with = "de_terminal")]
    pub terminal: String,
    /// Notify when a new request names the user as reviewer.
    pub notify_review: bool,
    /// How often to look for such requests, in minutes.
    pub notify_minutes: u8,
    /// The AI agent to ask, as a position in `mergeline-agent`'s list.
    pub agent: u8,
    /// The first-run offer of the tour has been answered, either way.
    pub tour_offered: bool,
}

/// A saved editor or terminal can be a name or, from before the choices
/// were stored by name, a position in the system's list counted from one.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedChoice {
    Name(String),
    Index(u8),
}

fn de_choice<'de, D>(deserializer: D, apps: &[&'static str]) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match Option::<SavedChoice>::deserialize(deserializer)? {
        Some(SavedChoice::Name(name)) => name,
        Some(SavedChoice::Index(index)) => usize::from(index)
            .checked_sub(1)
            .and_then(|index| apps.get(index))
            .copied()
            .unwrap_or_default()
            .to_string(),
        None => String::new(),
    })
}

fn de_editor<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    de_choice(d, EDITORS)
}

fn de_terminal<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    de_choice(d, TERMINALS)
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            text_size: 13,
            code_size: 12,
            compact: false,
            highlight: true,
            tab_width: 4,
            hide_whitespace: false,
            editor: String::new(),
            terminal: String::new(),
            notify_review: true,
            notify_minutes: 5,
            agent: 0,
            tour_offered: false,
        }
    }
}

impl Prefs {
    pub const TEXT_SIZES: [u8; 4] = [12, 13, 14, 15];
    /// A diff row is 20 pixels tall, which bounds the code that fits in it.
    pub const CODE_SIZES: [u8; 4] = [11, 12, 13, 14];
    pub const TAB_WIDTHS: [u8; 3] = [2, 4, 8];
    pub const NOTIFY_MINUTES: [u8; 4] = [2, 5, 15, 30];

    /// The same preferences with any value outside its choices put back to
    /// the default, so a hand-edited file cannot break the layout.
    pub fn checked(&self) -> Prefs {
        let default = Prefs::default();
        let pick = |value: u8, allowed: &[u8], fallback: u8| {
            if allowed.contains(&value) {
                value
            } else {
                fallback
            }
        };
        Prefs {
            text_size: pick(self.text_size, &Self::TEXT_SIZES, default.text_size),
            code_size: pick(self.code_size, &Self::CODE_SIZES, default.code_size),
            tab_width: pick(self.tab_width, &Self::TAB_WIDTHS, default.tab_width),
            notify_minutes: pick(
                self.notify_minutes,
                &Self::NOTIFY_MINUTES,
                default.notify_minutes,
            ),
            ..self.clone()
        }
    }

    /// JavaScript that applies the sizes and density to the page.
    pub fn script(&self) -> String {
        let prefs = self.checked();
        format!(
            "{{ const root = document.documentElement; \
             root.style.setProperty('--ui-size', '{}px'); \
             root.style.setProperty('--code-size', '{}px'); \
             root.style.setProperty('--tab', '{}'); \
             root.dataset.density = '{}'; }}",
            prefs.text_size,
            prefs.code_size,
            prefs.tab_width,
            if prefs.compact {
                "compact"
            } else {
                "comfortable"
            }
        )
    }
}

/// The preferences in force, for code that is not a component.
static PREFS: std::sync::RwLock<Option<Prefs>> = std::sync::RwLock::new(None);

pub fn prefs() -> Prefs {
    PREFS
        .read()
        .ok()
        .and_then(|held| held.clone())
        .unwrap_or_default()
}

pub fn set_prefs(prefs: Prefs) {
    if let Ok(mut held) = PREFS.write() {
        *held = Some(prefs.checked());
    }
}

/// What the app shows when it starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launch {
    /// Reopen the repository that was open last.
    #[default]
    #[serde(rename = "last")]
    LastRepository,
    Welcome,
    Reviews,
}

impl Launch {
    pub fn from_id(value: &str) -> Launch {
        match value {
            "welcome" => Launch::Welcome,
            "reviews" => Launch::Reviews,
            _ => Launch::LastRepository,
        }
    }
}

/// Forgets every recent repository.
pub fn clear_recent() {
    if let Some(dir) = config_dir() {
        let _ = std::fs::remove_file(dir.join("recent.json"));
    }
}

/// Shows a folder in the system's file manager.
pub fn reveal(path: &str) {
    if !path.is_empty() {
        crate::os::reveal(std::path::Path::new(path));
    }
}

/// What the user has chosen in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: Theme,
    /// Look for a newer version each time the app starts.
    #[serde(default = "yes")]
    pub check_updates: bool,
    #[serde(default)]
    pub launch: Launch,
    #[serde(default)]
    pub prefs: Prefs,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::default(),
            check_updates: true,
            launch: Launch::default(),
            prefs: Prefs::default(),
        }
    }
}

/// The saved settings, or the defaults if none were saved or they are unreadable.
pub fn load_settings() -> Settings {
    let mut settings: Settings = config_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join("settings.json")).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    settings.prefs = settings.prefs.checked();
    set_prefs(settings.prefs.clone());
    settings
}

/// Saves the settings. Failing to save only costs the choice at next launch.
pub fn save_settings(settings: Settings) {
    if let Some(dir) = config_dir()
        && std::fs::create_dir_all(&dir).is_ok()
        && let Ok(text) = serde_json::to_string_pretty(&settings)
    {
        let _ = std::fs::write(dir.join("settings.json"), text);
    }
}

/// A forge host the user added: its kind (`github` or `gitlab`) and name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedHost {
    pub kind: String,
    pub host: String,
}

pub fn load_hosts() -> Vec<SavedHost> {
    config_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join("hosts.json")).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_hosts(hosts: &[SavedHost]) {
    if let Some(dir) = config_dir()
        && std::fs::create_dir_all(&dir).is_ok()
        && let Ok(text) = serde_json::to_string_pretty(hosts)
    {
        let _ = std::fs::write(dir.join("hosts.json"), text);
    }
}

/// Shows a notification, or says why it could not. A click on it leads to
/// `request` (see [`take_notification_click`]) when one is named. It may
/// wait on the system, so call it off the interface's thread. With
/// `MERGELINE_NOTIFY_LOG` set (tests), it is written to that file and
/// nothing is shown.
pub fn notify(
    title: &str,
    subtitle: &str,
    body: &str,
    request: Option<&str>,
) -> Result<(), String> {
    if let Some(log) = std::env::var_os("MERGELINE_NOTIFY_LOG") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .map_err(|err| err.to_string())?;
        return writeln!(
            file,
            "{title}\t{subtitle}\t{body}\t{}",
            request.unwrap_or_default()
        )
        .map_err(|err| err.to_string());
    }
    let file = click_file();
    let click = match (request, file.as_deref()) {
        (Some(request), Some(file)) => Some(crate::os::Click { request, file }),
        _ => None,
    };
    crate::os::show_notification(title, subtitle, body, click.as_ref())
}

/// Where a clicked notification leaves word of the request it was about.
fn click_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("notification-click"))
}

/// The request a notification was clicked for, if one was since the last
/// look. The word is taken away, so each click is acted on once.
pub fn take_notification_click() -> Option<String> {
    let file = click_file()?;
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    let request = text.trim().trim_start_matches('\u{feff}').to_string();
    (!request.is_empty()).then_some(request)
}

/// Which review requests the user has already been told about.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notified {
    /// Hosts whose requests have been looked at before. A host's first look
    /// only takes note of what is waiting, without announcing it.
    #[serde(default)]
    pub hosts: std::collections::BTreeSet<String>,
    /// The requests that were waiting at the last look.
    #[serde(default)]
    pub seen: std::collections::BTreeSet<String>,
}

pub fn load_notified() -> Notified {
    config_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join("notified.json")).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_notified(store: &Notified) {
    if let Some(dir) = config_dir()
        && std::fs::create_dir_all(&dir).is_ok()
        && let Ok(text) = serde_json::to_string(store)
    {
        let _ = std::fs::write(dir.join("notified.json"), text);
    }
}

/// Viewed marks: request label → file path → fingerprint of the diff that
/// was marked.
pub type ViewedStore = std::collections::HashMap<String, std::collections::HashMap<String, String>>;

pub fn load_viewed() -> ViewedStore {
    config_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join("viewed.json")).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Saves the viewed marks. Failing to save only costs the marks at next launch.
pub fn save_viewed(store: &ViewedStore) {
    if let Some(dir) = config_dir()
        && std::fs::create_dir_all(&dir).is_ok()
        && let Ok(text) = serde_json::to_string(store)
    {
        let _ = std::fs::write(dir.join("viewed.json"), text);
    }
}

/// The folder Mergeline keeps its files in, for display.
pub fn config_path() -> String {
    config_dir().map_or_else(String::new, |dir| dir.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_tolerate_missing_or_unknown_fields() {
        let dark = Settings {
            theme: Theme::Dark,
            check_updates: false,
            launch: Launch::Reviews,
            prefs: Prefs::default(),
        };
        let text = serde_json::to_string(&dark).unwrap();
        assert!(
            text.starts_with(
                r#"{"theme":"dark","check_updates":false,"launch":"reviews","prefs":{"#
            )
        );
        let odd: Settings =
            serde_json::from_str(r#"{"prefs":{"text_size":90,"tab_width":3,"compact":true}}"#)
                .unwrap();
        let checked = odd.prefs.checked();
        assert_eq!(
            (checked.text_size, checked.tab_width, checked.compact),
            (13, 4, true)
        );
        assert_eq!(checked.code_size, 12, "a missing field takes its default");
        assert!(
            Prefs {
                compact: true,
                ..Prefs::default()
            }
            .script()
            .contains("density = 'compact'")
        );
        assert_eq!(Launch::from_id("welcome"), Launch::Welcome);
        assert_eq!(Launch::from_id("anything else"), Launch::LastRepository);
        assert!(
            serde_json::from_str::<Settings>(r#"{"theme":"dark"}"#)
                .unwrap()
                .check_updates
        );
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), dark);
        assert_eq!(
            serde_json::from_str::<Settings>("{}").unwrap(),
            Settings::default()
        );
        assert_eq!(
            serde_json::from_str::<Settings>(r#"{"theme":"light","later":1}"#)
                .unwrap()
                .theme,
            Theme::Light
        );
        assert_eq!(Theme::from_attribute(Theme::Dark.attribute()), Theme::Dark);
        assert_eq!(Theme::from_attribute(""), Theme::System);
    }

    #[test]
    fn a_choice_saved_by_position_reads_as_a_name() {
        // Settings written before the choices were stored by name keep their
        // meaning: the position was counted from one in the system's list.
        let kept: Prefs = serde_json::from_str(r#"{"editor":2,"terminal":1,"agent":1}"#).unwrap();
        assert_eq!(kept.editor, EDITORS[1]);
        assert_eq!(kept.terminal, TERMINALS[0]);
        assert_eq!(kept.agent, 1, "the agent list is the same everywhere");
        let automatic: Prefs = serde_json::from_str(r#"{"editor":0,"terminal":0}"#).unwrap();
        assert_eq!(
            (automatic.editor.as_str(), automatic.terminal.as_str()),
            ("", "")
        );
        // A name from another system is kept, not lost: syncing back to a
        // system that has the app finds it again.
        let synced: Prefs = serde_json::from_str(r#"{"editor":"From Elsewhere"}"#).unwrap();
        assert_eq!(synced.editor, "From Elsewhere");
    }
}
