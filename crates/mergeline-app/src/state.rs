//! The application's state and every action that changes it. Components read
//! the signals here and call these methods; none of them runs Git itself.

use std::fmt::Display;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use dioxus::prelude::*;
use mergeline_core::diff::{DiffFile, Hunk};
use mergeline_core::repo::{Branch, Commit, Stash, Status, StatusEntry};
use mergeline_forge::updates::{Release, is_newer};
use mergeline_git::{DiffSide, GitResult, IgnoreRule, Repo, Restored, ignore_rules};
use mergeline_view::rows::{self, DiffModel, Highlight};

use crate::platform;

/// Commits loaded per page of history.
const HISTORY_PAGE: usize = 200;
/// Diffs longer than this are shown plain first, then highlighted.
const PLAIN_FIRST_LINES: usize = 1500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Changes,
    History,
    Stashes,
}

/// The file whose diff is shown on the Changes tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    pub path: String,
    pub side: DiffSide,
}

/// A diff ready to draw, with the parsed files its hunk actions work from.
#[derive(Clone)]
pub struct LoadedDiff {
    pub files: Arc<Vec<DiffFile>>,
    pub model: Rc<DiffModel>,
}

impl PartialEq for LoadedDiff {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.model, &other.model)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub error: bool,
    pub text: String,
    /// What the user can do about it, offered as a button beside it.
    pub action: Option<NoticeAction>,
}

/// A way out of a problem, offered with the message that reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeAction {
    /// The push was refused because the branch and its upstream have
    /// parted; replacing the upstream is the other way to push.
    ForcePush,
}

/// Something that cannot be undone, or that needs a word first, waiting for the user's yes or no.
#[derive(Clone, PartialEq)]
pub enum Pending {
    DiscardFile(StatusEntry),
    DiscardHunk(Box<(DiffFile, Hunk)>),
    /// Resolve a conflicted file with one side of the merge.
    ResolveConflict {
        entry: StatusEntry,
        ours: bool,
    },
    ForceDeleteBranch(String),
    /// Replace the upstream branch with the local one.
    ForcePush,
    /// Delete the stash with this id.
    DropStash(String),
    /// Set the uncommitted changes aside, then switch to the branch. This
    /// loses nothing; it asks because it does more than was clicked.
    StashAndSwitch(Branch),
}

impl Pending {
    /// Whether saying yes takes something away for good.
    pub fn destroys(&self) -> bool {
        !matches!(self, Pending::StashAndSwitch(_))
    }
}

#[derive(Clone, PartialEq)]
pub struct Confirm {
    pub title: String,
    pub body: String,
    pub action_label: &'static str,
    pub pending: Pending,
}

/// What is known about a newer version of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    NotChecked,
    Checking,
    UpToDate,
    Available(Release),
    Failed(String),
}

/// Where an update in progress stands, for the Updates settings.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateStep {
    /// The disk image is coming down: bytes so far, and the total when the
    /// server says how big it is.
    Downloading { got: u64, total: Option<u64> },
    /// The download is whole; the new bundle is being copied into place.
    Installing,
    /// In place and waiting for a restart; holds the bundle to open.
    Ready(std::path::PathBuf),
    /// Some step broke, in plain words.
    Failed(String),
}

/// Where settings sync stands.
#[derive(Debug, Clone, PartialEq)]
pub enum SyncStatus {
    /// Not turned on for this machine.
    Off,
    /// On, with nothing happening yet.
    Idle,
    /// A round trip is in progress.
    Busy,
    /// The last sync finished at this time, with what it did.
    Done(String),
    /// The last attempt failed, in plain words.
    Failed(String),
}

/// What a hunk button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HunkOp {
    Stage,
    Unstage,
    Discard,
}

impl HunkOp {
    pub fn label(self) -> &'static str {
        match self {
            HunkOp::Stage => "Stage hunk",
            HunkOp::Unstage => "Unstage hunk",
            HunkOp::Discard => "Discard hunk",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteOp {
    Fetch,
    Pull,
    Push,
    /// Push over the upstream, replacing what is there.
    ForcePush,
}

impl RemoteOp {
    fn doing(self) -> &'static str {
        match self {
            RemoteOp::Fetch => "Fetching",
            RemoteOp::Pull => "Pulling",
            RemoteOp::Push => "Pushing",
            RemoteOp::ForcePush => "Force-pushing",
        }
    }

    fn done(self) -> &'static str {
        match self {
            RemoteOp::Fetch => "Fetched.",
            RemoteOp::Pull => "Pulled.",
            RemoteOp::Push => "Pushed.",
            RemoteOp::ForcePush => "Force-pushed.",
        }
    }
}

/// What the file watcher compares between polls: the status Git reports,
/// plus each changed file's size and modification time. `git status` sees
/// only that a file changed, not that its content did; the stamps can.
#[derive(PartialEq)]
struct WatchFingerprint {
    status: Status,
    stamps: Vec<(u64, u64)>,
}

fn fingerprint(repo: &Repo) -> GitResult<WatchFingerprint> {
    let status = repo.status()?;
    let mut stamps = Vec::with_capacity(status.entries.len());
    for entry in &status.entries {
        let stamp = std::fs::metadata(repo.root().join(&entry.path))
            .ok()
            .and_then(|meta| meta.modified().ok().map(|time| (time, meta.len())))
            .map(|(time, len)| {
                let nanos = time
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|since| since.as_nanos() as u64)
                    .unwrap_or(0);
                (nanos, len)
            })
            .unwrap_or((0, 0));
        stamps.push(stamp);
    }
    Ok(WatchFingerprint { status, stamps })
}

/// How often the repository is checked for changes made outside the app.
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// Runs `work` on a background thread so the interface stays responsive.
pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work)
        .await
        .expect("background task panicked")
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub repo: Signal<Option<Repo>>,
    pub recent: Signal<Vec<PathBuf>>,
    pub status: Signal<Status>,
    pub tab: Signal<Tab>,
    pub selected: Signal<Option<Selected>>,
    pub diff: Signal<Option<LoadedDiff>>,
    diff_generation: Signal<u64>,
    pub message: Signal<String>,
    pub amend: Signal<bool>,
    pub notice: Signal<Option<Notice>>,
    /// The remote operation in progress and its latest progress line.
    pub busy: Signal<Option<String>>,
    pub confirm: Signal<Option<Confirm>>,
    /// The file whose ignore options are on screen.
    pub ignoring: Signal<Option<StatusEntry>>,
    pub branch_menu: Signal<bool>,
    pub settings_open: Signal<bool>,
    /// The Settings page that is showing.
    pub section: Signal<crate::settings::Section>,
    pub launch: Signal<platform::Launch>,
    pub prefs: Signal<platform::Prefs>,
    pub guide_open: Signal<bool>,
    /// Home is showing although a repository is open.
    pub home_open: Signal<bool>,
    pub clone_open: Signal<bool>,
    /// The agent chat is showing.
    pub agent_open: Signal<bool>,
    /// The account menu, opened from the avatar, is showing.
    pub account_menu: Signal<bool>,
    /// The guide section that is showing, by position.
    pub guide_section: Signal<usize>,
    pub theme: Signal<platform::Theme>,
    pub check_updates: Signal<bool>,
    pub update: Signal<UpdateStatus>,
    /// Progress of an update being installed; `None` when nothing is happening.
    pub update_step: Signal<Option<UpdateStep>>,
    /// Where settings sync stands, for the Sync section.
    pub sync: Signal<SyncStatus>,
    pub branches: Signal<Vec<Branch>>,
    pub commits: Signal<Vec<Commit>>,
    /// Every commit has been loaded; there is no further page.
    pub commits_complete: Signal<bool>,
    pub selected_commit: Signal<Option<String>>,
    pub commit_message: Signal<String>,
    pub commit_diff: Signal<Option<LoadedDiff>>,
    commit_generation: Signal<u64>,
    pub stashes: Signal<Vec<Stash>>,
    pub selected_stash: Signal<Option<String>>,
    pub stash_diff: Signal<Option<LoadedDiff>>,
    stash_generation: Signal<u64>,
    /// The name typed for the next stash.
    pub stash_message: Signal<String>,
    /// A stash is being made or restored; a second click must wait.
    pub stashing: Signal<bool>,
}

impl AppState {
    /// Creates the signals. Call once, from the root component.
    pub fn new() -> Self {
        Self {
            repo: Signal::new(None),
            recent: Signal::new(platform::load_recent()),
            status: Signal::new(Status::default()),
            tab: Signal::new(Tab::Changes),
            selected: Signal::new(None),
            diff: Signal::new(None),
            diff_generation: Signal::new(0),
            message: Signal::new(String::new()),
            amend: Signal::new(false),
            notice: Signal::new(None),
            busy: Signal::new(None),
            confirm: Signal::new(None),
            ignoring: Signal::new(None),
            branch_menu: Signal::new(false),
            settings_open: Signal::new(false),
            section: Signal::new(crate::settings::Section::General),
            launch: Signal::new(platform::load_settings().launch),
            prefs: Signal::new(platform::load_settings().prefs),
            guide_open: Signal::new(false),
            home_open: Signal::new(false),
            clone_open: Signal::new(false),
            agent_open: Signal::new(false),
            account_menu: Signal::new(false),
            guide_section: Signal::new(0),
            theme: Signal::new(platform::load_settings().theme),
            check_updates: Signal::new(platform::load_settings().check_updates),
            update: Signal::new(UpdateStatus::NotChecked),
            update_step: Signal::new(None),
            sync: Signal::new(if crate::sync_state::load_bookkeeping().enabled {
                SyncStatus::Idle
            } else {
                SyncStatus::Off
            }),
            branches: Signal::new(Vec::new()),
            commits: Signal::new(Vec::new()),
            commits_complete: Signal::new(false),
            selected_commit: Signal::new(None),
            commit_message: Signal::new(String::new()),
            commit_diff: Signal::new(None),
            commit_generation: Signal::new(0),
            stashes: Signal::new(Vec::new()),
            selected_stash: Signal::new(None),
            stash_diff: Signal::new(None),
            stash_generation: Signal::new(0),
            stash_message: Signal::new(String::new()),
            stashing: Signal::new(false),
        }
    }

    fn current_repo(&self) -> Option<Repo> {
        self.repo.peek().clone()
    }

    pub(crate) fn fail(&mut self, err: impl Display) {
        self.notice.set(Some(Notice {
            error: true,
            text: err.to_string(),
            action: None,
        }));
    }

    fn say(&mut self, text: impl Into<String>) {
        self.notice.set(Some(Notice {
            error: false,
            text: text.into(),
            action: None,
        }));
    }

    fn save_settings(&self) {
        platform::save_settings(platform::Settings {
            theme: *self.theme.peek(),
            check_updates: *self.check_updates.peek(),
            launch: *self.launch.peek(),
            prefs: self.prefs.peek().clone(),
        });
        self.schedule_sync();
    }

    /// Pushes the change a moment from now when sync is on, so a run of
    /// clicks becomes one push. Does nothing while a sync is applying —
    /// otherwise the applied settings would echo straight back.
    fn schedule_sync(self) {
        use std::sync::atomic::Ordering;
        if *self.sync.peek() == SyncStatus::Off || crate::sync_state::IN_SYNC.load(Ordering::SeqCst)
        {
            return;
        }
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(
                crate::sync_state::PUSH_DELAY_MS,
            ))
            .await;
            if crate::sync_state::IN_SYNC.load(Ordering::SeqCst) {
                return;
            }
            self.sync_now().await;
        });
    }

    /// One round trip: pull when the remote is newer, push when local is.
    /// Applies a pull to the live signals as well as the disk.
    pub async fn sync_now(mut self) {
        if *self.sync.peek() == SyncStatus::Off || *self.sync.peek() == SyncStatus::Busy {
            return;
        }
        self.sync.set(SyncStatus::Busy);
        let book = crate::sync_state::load_bookkeeping();
        if !book.enabled {
            self.sync.set(SyncStatus::Off);
            return;
        }
        let outcome = blocking(move || crate::sync_state::sync_once(&book)).await;
        match outcome {
            Ok((crate::sync_state::Direction::Pulled(payload), owner)) => {
                crate::sync_state::apply_payload(&payload);
                self.apply_synced_files();
                crate::sync_state::finish_apply();
                crate::sync_state::save_bookkeeping(&crate::sync_state::Bookkeeping {
                    enabled: true,
                    synced: payload.updated,
                });
                self.sync.set(SyncStatus::Done(format!(
                    "Pulled from {owner}, written by {}.",
                    payload.machine
                )));
            }
            Ok((crate::sync_state::Direction::Pushed(stamp), owner)) => {
                crate::sync_state::save_bookkeeping(&crate::sync_state::Bookkeeping {
                    enabled: true,
                    synced: stamp,
                });
                self.sync.set(SyncStatus::Done(format!(
                    "Pushed to {owner}'s sync repository."
                )));
            }
            Ok((crate::sync_state::Direction::Even, owner)) => {
                self.sync.set(SyncStatus::Done(format!(
                    "Already in step with {owner}'s sync repository."
                )));
            }
            Err(why) => self.sync.set(SyncStatus::Failed(why)),
        }
    }

    /// Reads the just-synced files back into the signals, so a pull takes
    /// effect without a restart. Hosts alone wait for the next start.
    fn apply_synced_files(mut self) {
        let loaded = platform::load_settings();
        if loaded.theme != *self.theme.peek() {
            self.set_theme(loaded.theme);
        }
        if loaded.check_updates != *self.check_updates.peek() {
            self.check_updates.set(loaded.check_updates);
        }
        if loaded.launch != *self.launch.peek() {
            self.launch.set(loaded.launch);
        }
        if loaded.prefs != *self.prefs.peek() {
            self.set_prefs(loaded.prefs);
        }
        let recent = platform::load_recent();
        if recent != *self.recent.peek() {
            self.recent.set(recent);
        }
    }

    /// Turns sync on for this machine and runs the first round trip.
    pub async fn enable_sync(mut self) {
        crate::sync_state::save_bookkeeping(&crate::sync_state::Bookkeeping {
            enabled: true,
            synced: 0,
        });
        self.sync.set(SyncStatus::Idle);
        self.sync_now().await;
    }

    /// Turns sync off here. Nothing is removed anywhere.
    pub fn disable_sync(mut self) {
        crate::sync_state::save_bookkeeping(&crate::sync_state::Bookkeeping {
            enabled: false,
            synced: 0,
        });
        self.sync.set(SyncStatus::Off);
    }

    /// Changes one preference: the rest of `Prefs` is left alone.
    pub fn update_prefs(self, change: impl FnOnce(&mut platform::Prefs)) {
        let mut prefs = self.prefs.peek().clone();
        change(&mut prefs);
        self.set_prefs(prefs);
    }

    /// Changes how text and code are shown, now and at the next launch.
    pub fn set_prefs(mut self, prefs: platform::Prefs) {
        let before = self.prefs.peek().clone();
        let prefs = prefs.checked();
        self.prefs.set(prefs.clone());
        platform::set_prefs(prefs.clone());
        self.save_settings();
        document::eval(&prefs.script());
        // These two change what a diff contains, not only how it looks.
        if (before.highlight, before.hide_whitespace) != (prefs.highlight, prefs.hide_whitespace) {
            dioxus::core::spawn_forever(async move {
                self.refresh().await;
                if let Some(oid) = self.selected_commit.peek().clone() {
                    self.select_commit(oid).await;
                }
                self.stash_diff.set(None);
                self.load_stashes().await;
            });
        }
    }

    /// Opens the repository, or one file of it, in the chosen editor.
    pub fn open_in_editor(mut self, file: Option<String>) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let Some(app) = platform::chosen_app(platform::EDITORS, &self.prefs.peek().editor) else {
            return self.fail(
                "No editor was found. Install one, or choose it in Settings > External editor.",
            );
        };
        let path = match file {
            Some(file) => repo.root().join(file),
            None => repo.root().to_path_buf(),
        };
        if let Err(why) = platform::open_in_app(app, &path) {
            self.fail(why);
        }
    }

    /// Opens the repository's folder in the chosen terminal app.
    pub fn open_in_terminal(mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let Some(app) = platform::chosen_app(platform::TERMINALS, &self.prefs.peek().terminal)
        else {
            return self.fail("No terminal app was found.");
        };
        if let Err(why) = platform::open_in_app(app, repo.root()) {
            self.fail(why);
        }
    }

    /// Opens Settings at one of its pages.
    pub fn open_settings(mut self, section: crate::settings::Section) {
        self.section.set(section);
        // The guide and Clone screens draw in front of Settings; close them
        // as Settings… does, or the section opens out of sight.
        self.guide_open.set(false);
        self.clone_open.set(false);
        self.agent_open.set(false);
        self.settings_open.set(true);
    }

    /// Chooses what the app shows when it starts.
    pub fn set_launch(mut self, launch: platform::Launch) {
        self.launch.set(launch);
        self.save_settings();
    }

    /// Forgets the recent repositories.
    pub fn clear_recent(mut self) {
        platform::clear_recent();
        self.recent.set(Vec::new());
    }

    /// Turns the check for updates at launch on or off.
    pub fn set_check_updates(mut self, on: bool) {
        self.check_updates.set(on);
        self.save_settings();
    }

    /// Asks GitHub whether a newer version has been released.
    pub async fn check_for_update(mut self) {
        if *self.update.peek() == UpdateStatus::Checking {
            return;
        }
        self.update.set(UpdateStatus::Checking);
        let found = blocking(mergeline_forge::updates::latest_release).await;
        self.update.set(match found {
            Ok(release) if is_newer(&release.version, env!("CARGO_PKG_VERSION")) => {
                UpdateStatus::Available(release)
            }
            Ok(_) => UpdateStatus::UpToDate,
            Err(why) => UpdateStatus::Failed(why),
        });
    }

    /// Downloads the release and puts it in place, then waits in `Ready`
    /// for the user's own restart. Nothing here ever force-quits the app.
    pub async fn install_update(mut self, release: mergeline_forge::updates::Release) {
        if self.update_step.peek().is_some() {
            return;
        }
        let Some(url) = release.update.clone() else {
            return;
        };
        self.update_step.set(Some(UpdateStep::Downloading {
            got: 0,
            total: None,
        }));
        let (send, mut progress) = tokio::sync::mpsc::unbounded_channel::<(u64, Option<u64>)>();
        let name = url.rsplit('/').next().unwrap_or("update");
        let file =
            std::env::temp_dir().join(format!("mergeline-update-{}-{name}", std::process::id()));
        let for_download = file.clone();
        let step = self.update_step;
        spawn(async move {
            let mut step = step;
            while let Some((got, total)) = progress.recv().await {
                step.set(Some(UpdateStep::Downloading { got, total }));
            }
        });
        let downloaded = blocking(move || {
            mergeline_forge::updates::download(&url, &for_download, move |got, total| {
                let _ = send.send((got, total));
            })
        })
        .await;
        if let Err(why) = downloaded {
            self.update_step.set(Some(UpdateStep::Failed(why)));
            return;
        }
        self.update_step.set(Some(UpdateStep::Installing));
        let target = match crate::os::update::target() {
            Ok(target) => target,
            Err(why) => {
                self.update_step.set(Some(UpdateStep::Failed(why)));
                return;
            }
        };
        let for_install = target.clone();
        let for_install_file = file.clone();
        let installed =
            blocking(move || crate::os::update::install(&for_install_file, &for_install)).await;
        let _ = std::fs::remove_file(&file);
        match installed {
            Ok(()) => self.update_step.set(Some(UpdateStep::Ready(target))),
            Err(why) => self.update_step.set(Some(UpdateStep::Failed(why))),
        }
    }

    /// Starts the updated copy and ends this one; the update has already
    /// been fully installed, so nothing can be half-done here.
    pub fn restart_for_update(self) {
        if let Some(UpdateStep::Ready(app)) = self.update_step.peek().clone() {
            crate::os::update::relaunch(&app);
        }
    }

    /// Changes the theme now and remembers it for the next launch.
    pub fn set_theme(mut self, theme: platform::Theme) {
        self.theme.set(theme);
        self.save_settings();
        let script = match theme.attribute() {
            "" => "delete document.documentElement.dataset.theme;".to_string(),
            name => format!("document.documentElement.dataset.theme = '{name}';"),
        };
        document::eval(&script);
        dioxus::desktop::window().set_theme(theme.window());
    }

    // ---- Opening and refreshing -------------------------------------------

    /// Shows the folder picker and opens what the user chooses.
    pub async fn choose_and_open(self) {
        if let Some(path) = platform::pick_folder().await {
            self.open(path).await;
        }
    }

    /// Opens the repository that contains `path`.
    pub async fn open(self, path: PathBuf) {
        self.open_at(path, true).await;
    }

    /// Opens a repository without adding it to the recent list — the tour's
    /// demo, or the user's own repository coming back after the tour.
    pub async fn open_quietly(self, path: PathBuf) {
        self.open_at(path, false).await;
    }

    async fn open_at(mut self, path: PathBuf, remember: bool) {
        match blocking(move || Repo::open(&path)).await {
            Ok(repo) => {
                if remember {
                    let recent = self.recent.peek().clone();
                    self.recent
                        .set(platform::remember(recent, repo.root().to_path_buf()));
                }
                self.reset_repo_state();
                self.home_open.set(false);
                self.repo.set(Some(repo));
                self.refresh().await;
            }
            Err(err) => self.fail(err),
        }
    }

    /// Returns to the welcome screen.
    pub fn close(mut self) {
        self.reset_repo_state();
        self.repo.set(None);
    }

    fn reset_repo_state(&mut self) {
        self.clone_open.set(false);
        self.status.set(Status::default());
        self.tab.set(Tab::Changes);
        self.selected.set(None);
        self.diff.set(None);
        self.message.set(String::new());
        self.amend.set(false);
        self.notice.set(None);
        self.confirm.set(None);
        self.ignoring.set(None);
        self.branch_menu.set(false);
        self.branches.set(Vec::new());
        self.commits.set(Vec::new());
        self.commits_complete.set(false);
        self.selected_commit.set(None);
        self.commit_message.set(String::new());
        self.commit_diff.set(None);
        self.stashes.set(Vec::new());
        self.selected_stash.set(None);
        self.stash_diff.set(None);
        self.stash_message.set(String::new());
    }

    /// Watches the repository for changes made outside the app — a file
    /// saved in an editor, a checkout in a terminal — and refreshes when it
    /// sees one. The poll is `git status` plus a stat per changed file.
    /// Runs for the life of the app; with no repository open it idles.
    pub fn watch_repo(self) {
        dioxus::core::spawn_forever(async move {
            let mut last: Option<WatchFingerprint> = None;
            loop {
                tokio::time::sleep(WATCH_EVERY).await;
                let Some(repo) = self.current_repo() else {
                    last = None;
                    continue;
                };
                let seen = blocking({
                    let repo = repo.clone();
                    move || fingerprint(&repo)
                })
                .await;
                let Ok(seen) = seen else { continue };
                if last.as_ref() == Some(&seen) {
                    continue;
                }
                last = Some(seen);
                self.refresh().await;
            }
        });
    }

    /// Re-reads the status and whatever the visible tab shows.
    pub async fn refresh(mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        match blocking(move || repo.status()).await {
            Ok(status) => {
                let selected = next_selection(&self.status.peek(), &status, &self.selected.peek());
                if *self.selected.peek() != selected {
                    self.selected.set(selected);
                }
                self.status.set(status);
                self.load_diff().await;
            }
            Err(err) => self.fail(err),
        }
        if *self.tab.peek() == Tab::History {
            self.load_commits(true).await;
        }
        self.load_stashes().await;
    }

    // ---- The Changes tab ---------------------------------------------------

    pub async fn select(mut self, selected: Selected) {
        if self.selected.peek().as_ref() != Some(&selected) {
            self.selected.set(Some(selected));
            self.diff.set(None);
        }
        self.load_diff().await;
    }

    async fn load_diff(mut self) {
        let generation = bump(&mut self.diff_generation);
        let selected = self.selected.peek().clone();
        let entry = selected.as_ref().and_then(|sel| {
            let status = self.status.peek();
            status.entries.iter().find(|e| e.path == sel.path).cloned()
        });
        let (Some(repo), Some(selected), Some(entry)) = (self.current_repo(), selected, entry)
        else {
            self.diff.set(None);
            return;
        };
        let quiet = platform::prefs().hide_whitespace;
        match blocking(move || repo.diff_entry_with(&entry, selected.side, quiet)).await {
            Ok(files) => present(self.diff, self.diff_generation, generation, files).await,
            Err(err) if generation == *self.diff_generation.peek() => {
                self.diff.set(None);
                self.fail(err);
            }
            Err(_) => {}
        }
    }

    /// Runs a Git operation that changes the repository, then refreshes.
    async fn change(
        mut self,
        operation: impl FnOnce(&Repo) -> GitResult<()> + Send + 'static,
    ) -> bool {
        let Some(repo) = self.current_repo() else {
            return false;
        };
        let result = blocking(move || operation(&repo)).await;
        let ok = result.is_ok();
        match result {
            Ok(()) => self.notice.set(None),
            Err(err) => self.fail(err),
        }
        self.refresh().await;
        ok
    }

    pub async fn stage(self, entry: StatusEntry) {
        self.change(move |repo| repo.stage(&entry)).await;
    }

    pub async fn unstage(self, entry: StatusEntry) {
        self.change(move |repo| repo.unstage(&entry)).await;
    }

    pub async fn stage_all(self) {
        self.change(|repo| repo.stage_all()).await;
    }

    pub async fn unstage_all(self) {
        self.change(|repo| repo.unstage_all()).await;
    }

    /// Asks before resolving a conflicted file with one side of the merge.
    /// The other side's lines leave the file; until a merge is committed
    /// the conflict can still be brought back in Terminal. Restoring a stash
    /// makes conflicts too, with no merge to abort.
    pub async fn ask_resolve(mut self, entry: StatusEntry, ours: bool) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let merging = match blocking(move || repo.merging()).await {
            Ok(merging) => merging,
            Err(err) => return self.fail(err),
        };
        let (side, other) = if ours {
            ("ours", "theirs")
        } else {
            ("theirs", "ours")
        };
        self.confirm.set(Some(Confirm {
            title: format!("Resolve {} with {side}?", entry.path),
            body: format!(
                "The file keeps the {side} side; the {other} side's lines are discarded. {}",
                if merging {
                    "Until the merge is committed, the conflict can still be brought back with \"git merge --abort\" in Terminal."
                } else {
                    "If the conflict came from restoring a stash, \"ours\" is what was here, \"theirs\" is the stash, and the stash itself is kept."
                }
            ),
            action_label: "Resolve",
            pending: Pending::ResolveConflict { entry, ours },
        }));
    }

    /// Asks before discarding a file's unstaged changes.
    pub fn ask_discard(mut self, entry: StatusEntry) {
        let (title, body) = if entry.untracked {
            (
                format!("Delete {}?", entry.path),
                "Git does not track this file, so deleting it cannot be undone.".to_string(),
            )
        } else {
            (
                format!("Discard changes to {}?", entry.path),
                "The file goes back to its staged or last committed content. This cannot be undone."
                    .to_string(),
            )
        };
        let action_label = if entry.untracked {
            "Delete file"
        } else {
            "Discard changes"
        };
        self.confirm.set(Some(Confirm {
            title,
            body,
            action_label,
            pending: Pending::DiscardFile(entry),
        }));
    }

    /// Shows the ways to ignore a changed file, when there are any.
    pub fn ask_ignore(mut self, entry: StatusEntry) {
        if !ignore_rules(&entry).is_empty() {
            self.ignoring.set(Some(entry));
        }
    }

    pub fn cancel_ignore(mut self) {
        self.ignoring.set(None);
    }

    /// Ignores the file the options are on screen for, with the rule picked.
    pub async fn ignore(mut self, rule: IgnoreRule) {
        let Some(entry) = self.ignoring.take() else {
            return;
        };
        let done = if entry.untracked {
            format!("{} is now in .gitignore.", rule.pattern)
        } else {
            format!(
                "{} is now ignored. Its removal from the repository is staged; the file stays on disk.",
                entry.path
            )
        };
        if self.change(move |repo| repo.ignore(&entry, &rule)).await {
            self.say(done);
        }
    }

    /// Applies a hunk button. Discarding asks first.
    pub async fn hunk(mut self, op: HunkOp, file: usize, hunk: usize) {
        let target = self.diff.peek().as_ref().and_then(|diff| {
            let file = diff.files.get(file)?;
            Some((file.clone(), file.hunks.get(hunk)?.clone()))
        });
        let Some((file, hunk)) = target else { return };
        match op {
            HunkOp::Stage => self.change(move |repo| repo.stage_hunk(&file, &hunk)).await,
            HunkOp::Unstage => {
                self.change(move |repo| repo.unstage_hunk(&file, &hunk))
                    .await
            }
            HunkOp::Discard => {
                self.confirm.set(Some(Confirm {
                    title: format!("Discard this hunk of {}?", file.display_path()),
                    body: "These lines go back to their staged or last committed content. \
                           This cannot be undone."
                        .to_string(),
                    action_label: "Discard hunk",
                    pending: Pending::DiscardHunk(Box::new((file, hunk))),
                }));
                false
            }
        };
    }

    /// Turns amending on or off. Turning it on with an empty message box
    /// fills in the last commit's message to edit.
    pub async fn set_amend(mut self, amend: bool) {
        self.amend.set(amend);
        if amend
            && self.message.peek().trim().is_empty()
            && let Some(repo) = self.current_repo()
            && let Ok(message) = blocking(move || repo.last_commit_message()).await
        {
            self.message.set(message);
        }
    }

    pub async fn commit(mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let message = self.message.peek().clone();
        let amend = *self.amend.peek();
        match blocking(move || repo.commit(&message, amend)).await {
            Ok(oid) => {
                self.message.set(String::new());
                self.amend.set(false);
                let verb = if amend { "Amended" } else { "Committed" };
                self.say(format!("{verb} {}.", &oid[..oid.len().min(7)]));
            }
            Err(err) => self.fail(err),
        }
        self.refresh().await;
    }

    // ---- Confirmations -----------------------------------------------------

    pub fn cancel_confirm(mut self) {
        self.confirm.set(None);
    }

    /// Carries out the action the user just confirmed.
    pub async fn confirm_yes(mut self) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        match confirm.pending {
            Pending::DiscardFile(entry) => {
                self.change(move |repo| repo.discard(&entry)).await;
            }
            Pending::ResolveConflict { entry, ours } => {
                self.change(move |repo| repo.resolve_conflict(&entry, ours))
                    .await;
            }
            Pending::DiscardHunk(target) => {
                let (file, hunk) = *target;
                self.change(move |repo| repo.discard_hunk(&file, &hunk))
                    .await;
            }
            Pending::ForcePush => self.remote(RemoteOp::ForcePush).await,
            Pending::DropStash(oid) => {
                if self.change(move |repo| repo.drop_stash(&oid)).await {
                    self.say("Deleted the stash.");
                }
            }
            Pending::StashAndSwitch(branch) => self.stash_and_switch(branch).await,
            Pending::ForceDeleteBranch(name) => {
                if self
                    .change(move |repo| repo.delete_branch(&name, true))
                    .await
                {
                    self.load_branches().await;
                }
            }
        }
    }

    /// Whether the branch and its upstream each have commits the other
    /// lacks, so that an ordinary push is refused.
    fn diverged(&self) -> bool {
        let head = &self.status.peek().head;
        head.upstream.is_some() && head.ahead > 0 && head.behind > 0
    }

    /// Asks before pushing over the upstream, naming the commits that
    /// would go from it. Nothing is pushed until the user confirms.
    pub async fn ask_force_push(mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let head = self.status.peek().head.clone();
        let Some(upstream) = head.upstream.clone() else {
            return self.fail("This branch is not on a remote yet. Push publishes it.");
        };
        if head.behind == 0 {
            return self.say(format!(
                "Nothing to force: {upstream} has no commits your branch lacks. Push will do."
            ));
        }
        const SHOWN: usize = 5;
        let listed = match blocking(move || repo.upstream_only(SHOWN)).await {
            Ok(listed) => listed,
            Err(err) => return self.fail(err),
        };
        let behind = head.behind as usize;
        let (count, them) = if behind == 1 {
            ("1 commit".to_string(), "it")
        } else {
            (format!("{behind} commits"), "them")
        };
        let mut body = format!(
            "{upstream} has {count} that your branch does not have. A force push takes {them} off {upstream}:\n"
        );
        for line in &listed {
            body.push_str(&format!("\n• {line}"));
        }
        if behind > listed.len() {
            body.push_str(&format!("\n• and {} more", behind - listed.len()));
        }
        body.push_str(&format!(
            "\n\nGit is asked to refuse if {upstream} holds commits that were never part of your branch, so someone else's work is not overwritten."
        ));
        let branch = head.branch.unwrap_or_else(|| "this branch".to_string());
        self.confirm.set(Some(Confirm {
            title: format!("Force push {branch}?"),
            body,
            action_label: "Force push",
            pending: Pending::ForcePush,
        }));
    }

    // ---- Branches ----------------------------------------------------------

    pub async fn open_branch_menu(mut self) {
        self.branch_menu.set(true);
        self.load_branches().await;
    }

    pub async fn load_branches(mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        match blocking(move || repo.branches()).await {
            Ok(branches) => self.branches.set(branches),
            Err(err) => self.fail(err),
        }
    }

    pub async fn create_branch(mut self, name: String) {
        let label = name.clone();
        if self.change(move |repo| repo.create_branch(&name)).await {
            self.branch_menu.set(false);
            self.say(format!("Created and switched to {label}."));
        }
    }

    pub async fn switch_branch(mut self, branch: Branch) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let label = branch.name.clone();
        let target = branch.clone();
        match blocking(move || repo.switch_branch(&target)).await {
            Ok(()) => {
                self.branch_menu.set(false);
                self.say(format!("Switched to {label}."));
            }
            Err(err) if err.blocked_by_changes() => self.offer_stash(branch, &err.named_files()),
            Err(err) => self.fail(err),
        }
        self.refresh().await;
    }

    /// Git refused to switch because the files named have uncommitted
    /// changes: offers to set the changes aside and switch.
    fn offer_stash(&mut self, branch: Branch, files: &[String]) {
        const SHOWN: usize = 5;
        let label = &branch.name;
        let mut body = format!("Switching to {label} would overwrite uncommitted changes in:\n");
        for file in files.iter().take(SHOWN) {
            body.push_str(&format!("\n• {file}"));
        }
        if files.len() > SHOWN {
            body.push_str(&format!("\n• and {} more", files.len() - SHOWN));
        }
        body.push_str(
            "\n\nAll your uncommitted changes, new files too, can be set aside in a stash first. Bring them back from the Stashes tab whenever you like.",
        );
        self.confirm.set(Some(Confirm {
            title: format!("Stash your changes and switch to {label}?"),
            body,
            action_label: "Stash and switch",
            pending: Pending::StashAndSwitch(branch),
        }));
    }

    async fn stash_and_switch(mut self, branch: Branch) {
        if *self.stashing.peek() {
            return;
        }
        self.stashing.set(true);
        let label = branch.name.clone();
        if self
            .change(move |repo| repo.stash_and_switch(&branch))
            .await
        {
            self.branch_menu.set(false);
            self.say(format!(
                "Switched to {label}. Your changes are in the Stashes tab."
            ));
        }
        self.stashing.set(false);
    }

    /// Deletes a local branch. If Git refuses because the branch holds
    /// unmerged commits, asks whether to delete it anyway.
    pub async fn delete_branch(mut self, name: String) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let target = name.clone();
        match blocking(move || repo.delete_branch(&target, false)).await {
            Ok(()) => self.say(format!("Deleted {name}.")),
            Err(err) if err.to_string().contains("not fully merged") => {
                self.confirm.set(Some(Confirm {
                    title: format!("Delete {name} and its unmerged commits?"),
                    body: "This branch has commits that are on no other branch. \
                           Deleting it makes them hard to recover."
                        .to_string(),
                    action_label: "Delete branch",
                    pending: Pending::ForceDeleteBranch(name),
                }));
            }
            Err(err) => self.fail(err),
        }
        self.load_branches().await;
    }

    // ---- History -----------------------------------------------------------

    pub async fn show_tab(mut self, tab: Tab) {
        self.tab.set(tab);
        match tab {
            Tab::Changes => {}
            Tab::History => self.load_commits(true).await,
            Tab::Stashes => self.load_stashes().await,
        }
    }

    /// Loads history from the top (`from_start`) or appends the next page.
    pub async fn load_commits(mut self, from_start: bool) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let skip = if from_start {
            0
        } else {
            self.commits.peek().len()
        };
        match blocking(move || repo.log(HISTORY_PAGE, skip)).await {
            Ok(page) => {
                self.commits_complete.set(page.len() < HISTORY_PAGE);
                if from_start {
                    self.commits.set(page);
                } else {
                    self.commits.write().extend(page);
                }
            }
            Err(err) => return self.fail(err),
        }
        let selected = self.selected_commit.peek().clone();
        let still_there = selected
            .as_ref()
            .is_some_and(|oid| self.commits.peek().iter().any(|c| c.oid == *oid));
        if !still_there {
            let first = self.commits.peek().first().map(|c| c.oid.clone());
            match first {
                Some(oid) => self.select_commit(oid).await,
                None => {
                    self.selected_commit.set(None);
                    self.commit_diff.set(None);
                }
            }
        }
    }

    pub async fn select_commit(mut self, oid: String) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let generation = bump(&mut self.commit_generation);
        self.selected_commit.set(Some(oid.clone()));
        self.commit_diff.set(None);
        let loaded = blocking(move || {
            let message = repo.commit_message(&oid)?;
            Ok::<_, mergeline_git::GitError>((
                message,
                repo.commit_diff_with(&oid, platform::prefs().hide_whitespace)?,
            ))
        })
        .await;
        if generation != *self.commit_generation.peek() {
            return;
        }
        match loaded {
            Ok((message, files)) => {
                self.commit_message.set(message);
                present(self.commit_diff, self.commit_generation, generation, files).await;
            }
            Err(err) => self.fail(err),
        }
    }

    // ---- Stashes -----------------------------------------------------------

    /// Re-reads the stashes. The selected one stays selected while it is
    /// there; then the newest is. Its diff is read only when it can be seen.
    pub async fn load_stashes(mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        match blocking(move || repo.stashes()).await {
            Ok(stashes) => {
                if *self.stashes.peek() != stashes {
                    self.stashes.set(stashes);
                }
            }
            Err(err) => return self.fail(err),
        }
        let selected = self.selected_stash.peek().clone();
        let still_there = selected
            .as_ref()
            .is_some_and(|oid| self.stashes.peek().iter().any(|s| s.oid == *oid));
        if !still_there {
            let first = self.stashes.peek().first().map(|s| s.oid.clone());
            bump(&mut self.stash_generation);
            self.selected_stash.set(first);
            self.stash_diff.set(None);
        }
        let wanted = self.selected_stash.peek().clone();
        if *self.tab.peek() == Tab::Stashes
            && self.stash_diff.peek().is_none()
            && let Some(oid) = wanted
        {
            self.select_stash(oid).await;
        }
    }

    pub async fn select_stash(mut self, oid: String) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        let generation = bump(&mut self.stash_generation);
        self.selected_stash.set(Some(oid.clone()));
        self.stash_diff.set(None);
        let quiet = platform::prefs().hide_whitespace;
        let loaded = blocking(move || repo.stash_diff(&oid, quiet)).await;
        if generation != *self.stash_generation.peek() {
            return;
        }
        match loaded {
            Ok(files) => present(self.stash_diff, self.stash_generation, generation, files).await,
            Err(err) => self.fail(err),
        }
    }

    /// Sets every uncommitted change aside, under the name typed for it.
    pub async fn stash(mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        if *self.stashing.peek() {
            return;
        }
        self.stashing.set(true);
        let message = self.stash_message.peek().clone();
        match blocking(move || repo.stash(&message)).await {
            Ok(Some(oid)) => {
                self.stash_message.set(String::new());
                // The new one is what the tab shows next.
                self.selected_stash.set(Some(oid));
                self.stash_diff.set(None);
                self.say("Stashed your changes. They are in the Stashes tab.");
            }
            Ok(None) => self.say("There are no changes to stash."),
            Err(err) => self.fail(err),
        }
        self.refresh().await;
        self.stashing.set(false);
    }

    /// Brings a stash back, and shows the files it brought.
    pub async fn restore_stash(mut self, oid: String, keep: bool) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        if *self.stashing.peek() {
            return;
        }
        self.stashing.set(true);
        let outcome = blocking(move || repo.restore_stash(&oid, keep)).await;
        match &outcome {
            Ok(Restored::Cleanly) if keep => self.say("Restored the stash, and kept it."),
            Ok(Restored::Cleanly) => self.say("Restored the stash."),
            Ok(Restored::WithConflicts) => self.fail(
                "Some of the stash's changes conflict with what is here now. Resolve the files marked \"!\"; the stash is kept until you delete it.",
            ),
            Err(err) => self.fail(err),
        }
        if outcome.is_ok() {
            self.tab.set(Tab::Changes);
        }
        self.refresh().await;
        self.stashing.set(false);
    }

    /// Asks before deleting a stash.
    pub fn ask_drop_stash(mut self, stash: &Stash) {
        self.confirm.set(Some(Confirm {
            title: format!("Delete the stash \"{}\"?", stash.title()),
            body: "The changes in it are in no commit. This cannot be undone.".to_string(),
            action_label: "Delete stash",
            pending: Pending::DropStash(stash.oid.clone()),
        }));
    }

    // ---- Remotes -----------------------------------------------------------

    /// Fetches, pulls or pushes, showing Git's progress while it runs.
    pub async fn remote(mut self, op: RemoteOp) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        if self.busy.peek().is_some() {
            return;
        }
        self.notice.set(None);
        self.busy.set(Some(format!("{}…", op.doing())));
        let (sender, mut progress) = tokio::sync::mpsc::unbounded_channel::<String>();
        let task = tokio::task::spawn_blocking(move || {
            let report = |line: &str| {
                let _ = sender.send(line.to_string());
            };
            match op {
                RemoteOp::Fetch => repo.fetch(report),
                RemoteOp::Pull => repo.pull(report),
                RemoteOp::Push => repo.push(report),
                RemoteOp::ForcePush => repo.force_push(report),
            }
        });
        // The channel closes when the operation ends and drops its sender.
        while let Some(line) = progress.recv().await {
            self.busy.set(Some(format!("{}: {line}", op.doing())));
        }
        let result = task.await;
        self.busy.set(None);
        let refused = matches!(result, Ok(Err(_)));
        match result {
            Ok(Ok(_)) => self.say(op.done()),
            Ok(Err(err)) => self.fail(err),
            Err(_) => self.fail("The operation stopped unexpectedly."),
        }
        self.refresh().await;
        // A push refused because the branch and its upstream have parted —
        // a commit amended after it was pushed, say — has another way.
        if refused
            && op == RemoteOp::Push
            && self.diverged()
            && let Some(notice) = self.notice.write().as_mut()
        {
            notice.action = Some(NoticeAction::ForcePush);
        }
        if *self.branch_menu.peek() {
            self.load_branches().await;
        }
    }
}

pub(crate) fn bump(generation: &mut Signal<u64>) -> u64 {
    let next = *generation.peek() + 1;
    generation.set(next);
    next
}

/// Builds the rows for `files` and stores them in `target`, unless a newer
/// load has started since. A long diff appears plain first.
pub(crate) async fn present(
    mut target: Signal<Option<LoadedDiff>>,
    current: Signal<u64>,
    generation: u64,
    files: Vec<DiffFile>,
) {
    let files = Arc::new(files);
    let lines: usize = files
        .iter()
        .flat_map(|file| &file.hunks)
        .map(|hunk| hunk.lines.len())
        .sum();
    let passes: &[Highlight] = if !platform::prefs().highlight {
        &[Highlight::Skip]
    } else if lines > PLAIN_FIRST_LINES {
        &[Highlight::Skip, Highlight::Apply]
    } else {
        &[Highlight::Apply]
    };
    for &highlight in passes {
        let input = files.clone();
        let model = blocking(move || rows::build(&input, highlight)).await;
        if generation != *current.peek() {
            return;
        }
        target.set(Some(LoadedDiff {
            files: files.clone(),
            model: Rc::new(model),
        }));
    }
}

/// The file to show after the status changed from `old` to `new`.
///
/// The current file stays selected while it still has a change on its side.
/// When it has none (it was just staged, say), the file that took its place
/// in the same list is selected, so staging down a list needs no reselecting.
fn next_selection(old: &Status, new: &Status, current: &Option<Selected>) -> Option<Selected> {
    let side_list = |status: &Status, side: DiffSide| -> Vec<String> {
        match side {
            DiffSide::Staged => status.staged().map(|e| e.path.clone()).collect(),
            DiffSide::Unstaged => status.unstaged().map(|e| e.path.clone()).collect(),
        }
    };
    let first_of = |side: DiffSide| {
        side_list(new, side)
            .into_iter()
            .next()
            .map(|path| Selected { path, side })
    };
    let Some(current) = current else {
        return first_of(DiffSide::Unstaged).or_else(|| first_of(DiffSide::Staged));
    };
    let now = side_list(new, current.side);
    if now.contains(&current.path) {
        return Some(current.clone());
    }
    let position = side_list(old, current.side)
        .iter()
        .position(|path| *path == current.path)
        .unwrap_or(0);
    if let Some(path) = now.get(position.min(now.len().saturating_sub(1))) {
        return Some(Selected {
            path: path.clone(),
            side: current.side,
        });
    }
    let other = match current.side {
        DiffSide::Staged => DiffSide::Unstaged,
        DiffSide::Unstaged => DiffSide::Staged,
    };
    first_of(other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mergeline_core::repo::Change;

    fn entry(path: &str, staged: bool, unstaged: bool) -> StatusEntry {
        StatusEntry {
            path: path.to_string(),
            orig_path: None,
            index: staged.then_some(Change::Modified),
            worktree: unstaged.then_some(Change::Modified),
            untracked: false,
            conflicted: false,
        }
    }

    fn status(entries: Vec<StatusEntry>) -> Status {
        Status {
            entries,
            ..Status::default()
        }
    }

    fn sel(path: &str, side: DiffSide) -> Option<Selected> {
        Some(Selected {
            path: path.to_string(),
            side,
        })
    }

    #[test]
    fn nothing_selected_picks_the_first_unstaged_then_staged_file() {
        let empty = Status::default();
        let both = status(vec![entry("a", true, false), entry("b", false, true)]);
        assert_eq!(
            next_selection(&empty, &both, &None),
            sel("b", DiffSide::Unstaged)
        );
        let staged_only = status(vec![entry("a", true, false)]);
        assert_eq!(
            next_selection(&empty, &staged_only, &None),
            sel("a", DiffSide::Staged)
        );
        assert_eq!(next_selection(&empty, &empty, &None), None);
    }

    #[test]
    fn a_file_that_still_has_its_change_stays_selected() {
        let before = status(vec![entry("a", false, true), entry("b", false, true)]);
        let current = sel("b", DiffSide::Unstaged);
        assert_eq!(next_selection(&before, &before, &current), current);
    }

    #[test]
    fn staging_a_file_selects_the_one_that_took_its_place() {
        let before = status(vec![
            entry("a", false, true),
            entry("b", false, true),
            entry("c", false, true),
        ]);
        let after = status(vec![
            entry("a", false, true),
            entry("b", true, false),
            entry("c", false, true),
        ]);
        let got = next_selection(&before, &after, &sel("b", DiffSide::Unstaged));
        assert_eq!(got, sel("c", DiffSide::Unstaged));

        // Staging the last file selects the new last one.
        let after = status(vec![
            entry("a", false, true),
            entry("b", false, true),
            entry("c", true, false),
        ]);
        let got = next_selection(&before, &after, &sel("c", DiffSide::Unstaged));
        assert_eq!(got, sel("b", DiffSide::Unstaged));
    }

    #[test]
    fn an_emptied_list_falls_back_to_the_other_side() {
        let before = status(vec![entry("a", false, true)]);
        let after = status(vec![entry("a", true, false)]);
        let got = next_selection(&before, &after, &sel("a", DiffSide::Unstaged));
        assert_eq!(got, sel("a", DiffSide::Staged));
        let clean = Status::default();
        assert_eq!(
            next_selection(&after, &clean, &sel("a", DiffSide::Staged)),
            None
        );
    }
}
