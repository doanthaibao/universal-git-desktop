//! The guided tour: the app walks itself through its own screens, a
//! spotlight on each button with a card that says what it is for. It runs
//! in a demo repository made for the purpose, so nothing of the user's is
//! touched, and it only ever moves between screens — it never stages,
//! commits, pushes or posts. When it ends, the app goes back exactly where
//! the user was.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use dioxus::prelude::*;

use crate::review_state::ReviewState;
use crate::settings::Section;
use crate::state::{AppState, Tab, blocking};

/// The screen a stop needs showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Changes,
    History,
    Agent,
    Reviews,
    Settings(Section),
    Help,
}

/// One stop of the tour.
pub struct Stop {
    /// The guide chapter this stop belongs to, by its exact title, so a
    /// chapter's "Show me" plays just its stops.
    pub chapter: &'static str,
    pub view: View,
    /// The `data-testid` of the element the spotlight falls on.
    pub target: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    /// Said instead when the element is not on the screen — no forge signed
    /// in, no request open — so the tour never stalls.
    pub missing: &'static str,
}

pub const STOPS: &[Stop] = &[
    Stop {
        chapter: "Getting started",
        view: View::Home,
        target: "rail",
        title: "Everything starts on the left",
        body: "The rail takes you everywhere: Home, the open repository and your reviews, with Help, Settings and your accounts at the bottom.",
        missing: "",
    },
    Stop {
        chapter: "Getting started",
        view: View::Home,
        target: "open-folder",
        title: "Open a repository",
        body: "Pick any folder inside a Git repository. The ones you open are remembered in the list below.",
        missing: "",
    },
    Stop {
        chapter: "Getting started",
        view: View::Home,
        target: "open-clone",
        title: "Or clone one",
        body: "Lists the repositories you own or belong to on GitHub, GitLab and Bitbucket. Pick one and it is copied to your Mac and opened.",
        missing: "",
    },
    Stop {
        chapter: "Changes: staging and committing",
        view: View::Changes,
        target: "file-lists",
        title: "What you changed",
        body: "Staged files go into the next commit; Changes are edits not staged yet. This is a demo repository made for the tour — nothing in it is yours.",
        missing: "",
    },
    Stop {
        chapter: "Changes: staging and committing",
        view: View::Changes,
        target: "hunk-action",
        title: "Stage just part of a file",
        body: "Each block of changes has its own button. With the cursor in a block, the s key does the same.",
        missing: "Select a changed file and each block of its diff gets a Stage hunk button.",
    },
    Stop {
        chapter: "Changes: staging and committing",
        view: View::Changes,
        target: "commit-message",
        title: "Commit",
        body: "Write a message and press Commit, or ⌘↩. Tick \"Amend the last commit\" to rewrite the previous one instead.",
        missing: "",
    },
    Stop {
        chapter: "AI agents",
        view: View::Changes,
        target: "write-with-ai",
        title: "Let the agent write it",
        body: "Write with AI drafts the message from what is staged. You read it, change it and commit yourself.",
        missing: "Choose an agent in Settings, under AI agents, and Write with AI appears beside Commit.",
    },
    Stop {
        chapter: "History",
        view: View::History,
        target: "commit-list",
        title: "History",
        body: "Every commit, newest first. Select one to see what it changed; Explain asks the agent what it does.",
        missing: "",
    },
    Stop {
        chapter: "Branches",
        view: View::Changes,
        target: "branch-button",
        title: "Branches",
        body: "Switch, create and delete branches from here, or press ⌘B anywhere.",
        missing: "",
    },
    Stop {
        chapter: "Fetch, pull and push",
        view: View::Changes,
        target: "fetch",
        title: "Share your work",
        body: "Fetch, Pull and Push talk to the remote, with Git's progress as they go and Git's own words when something fails.",
        missing: "",
    },
    Stop {
        chapter: "AI agents",
        view: View::Agent,
        target: "agent-screen",
        title: "Ask the agent",
        body: "The chat docks beside your changes, like an editor's panel. Before the agent runs a command or changes a file, it asks you right here.",
        missing: "",
    },
    Stop {
        chapter: "Reviews: the inbox",
        view: View::Reviews,
        target: "inbox",
        title: "Your reviews",
        body: "Every open pull and merge request that involves you — GitHub, GitLab and Bitbucket — in one list, without cloning anything.",
        missing: "Sign in to a forge in Settings, under Accounts, and your requests are listed here.",
    },
    Stop {
        chapter: "Reviewing a request",
        view: View::Reviews,
        target: "summarize-ai",
        title: "Summarize and Draft",
        body: "Summarize has the agent say what a request does and what deserves a close look; Draft writes a comment into the box. Neither ever posts by itself.",
        missing: "Open a request and its action row offers Summarize, with Draft beside the comment box. Neither ever posts by itself.",
    },
    Stop {
        chapter: "Settings",
        view: View::Settings(Section::General),
        target: "settings-search",
        title: "Settings",
        body: "Everything takes effect the moment you change it. Type here to find a setting by name.",
        missing: "",
    },
    Stop {
        chapter: "Syncing settings",
        view: View::Settings(Section::Sync),
        target: "sync",
        title: "The same settings on every Mac",
        body: "Sync keeps them in a private repository on your own GitHub. Tokens never leave this Mac.",
        missing: "",
    },
    Stop {
        chapter: "Getting started",
        view: View::Help,
        target: "guide",
        title: "Help is always here",
        body: "The whole guide, searchable. Each chapter has a Show me button that plays its part of this tour again.",
        missing: "",
    },
];

/// Whether a guide chapter has stops of its own, for its "Show me" button.
pub fn has_stops(chapter: &str) -> bool {
    STOPS.iter().any(|stop| stop.chapter == chapter)
}

/// Where the user was, to go back to when the tour ends.
#[derive(Clone)]
struct Before {
    repo: Option<PathBuf>,
    tab: Tab,
    home: bool,
    guide: bool,
    settings: bool,
    section: Section,
    reviews: bool,
    agent: bool,
}

/// How long auto-play lingers on each stop; tests make it brief.
fn play_step() -> Duration {
    let millis = std::env::var("MERGELINE_TOUR_STEP_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(4500);
    Duration::from_millis(millis)
}

#[derive(Clone, Copy)]
pub struct TourState {
    pub active: Signal<bool>,
    /// The stops of this run, as positions in [`STOPS`].
    pub stops: Signal<Vec<usize>>,
    /// Where in `stops` the tour is.
    pub at: Signal<usize>,
    pub playing: Signal<bool>,
    /// Bumped on every move the user makes, so a sleeping auto-play step
    /// knows it has been overtaken.
    moves: Signal<u64>,
    before: Signal<Option<Before>>,
    /// A problem making the demo, shown in place of the tour.
    pub problem: Signal<Option<String>>,
}

impl TourState {
    pub fn new() -> Self {
        Self {
            active: Signal::new(false),
            stops: Signal::new(Vec::new()),
            at: Signal::new(0),
            playing: Signal::new(false),
            moves: Signal::new(0),
            before: Signal::new(None),
            problem: Signal::new(None),
        }
    }

    /// The stop showing now.
    pub fn stop(&self) -> Option<&'static Stop> {
        let stops = self.stops.read();
        stops.get(*self.at.read()).map(|&index| &STOPS[index])
    }

    /// Starts the tour — the whole of it, or one guide chapter's stops.
    pub async fn start(mut self, state: AppState, reviews: ReviewState, chapter: Option<&str>) {
        if *self.active.peek() {
            return;
        }
        let stops: Vec<usize> = STOPS
            .iter()
            .enumerate()
            .filter(|(_, stop)| chapter.is_none_or(|c| stop.chapter == c))
            .map(|(index, _)| index)
            .collect();
        if stops.is_empty() {
            return;
        }
        self.problem.set(None);
        let demo = match blocking(make_demo).await {
            Ok(path) => path,
            Err(why) => {
                self.problem.set(Some(why));
                return;
            }
        };
        self.before.set(Some(Before {
            repo: state.repo.peek().as_ref().map(|r| r.root().to_path_buf()),
            tab: *state.tab.peek(),
            home: *state.home_open.peek(),
            guide: *state.guide_open.peek(),
            settings: *state.settings_open.peek(),
            section: *state.section.peek(),
            reviews: *reviews.open.peek(),
            agent: *state.agent_open.peek(),
        }));
        state.open_quietly(demo).await;
        self.stops.set(stops);
        self.at.set(0);
        self.active.set(true);
        self.show(state, reviews).await;
    }

    /// Moves by `step` stops; past the last one, the tour ends.
    pub async fn go(mut self, state: AppState, reviews: ReviewState, step: isize) {
        if !*self.active.peek() {
            return;
        }
        let at = *self.at.peek();
        let len = self.stops.peek().len();
        match at.checked_add_signed(step) {
            Some(next) if next < len => {
                self.at.set(next);
                self.show(state, reviews).await;
            }
            Some(_) => self.end(state, reviews).await,
            None => {}
        }
    }

    /// A move the user made: it stops auto-play.
    pub async fn step(self, state: AppState, reviews: ReviewState, step: isize) {
        self.pause();
        self.go(state, reviews, step).await;
    }

    pub fn pause(mut self) {
        self.playing.set(false);
        *self.moves.write() += 1;
    }

    /// Plays the stops one after another until the last, or a user move.
    pub fn play(mut self, state: AppState, reviews: ReviewState) {
        self.playing.set(true);
        *self.moves.write() += 1;
        let mine = *self.moves.peek();
        dioxus::core::spawn_forever(async move {
            loop {
                tokio::time::sleep(play_step()).await;
                if *self.moves.peek() != mine || !*self.playing.peek() || !*self.active.peek() {
                    return;
                }
                if *self.at.peek() + 1 >= self.stops.peek().len() {
                    self.playing.set(false);
                    return;
                }
                self.go(state, reviews, 1).await;
            }
        });
    }

    /// Ends the tour and puts the app back where the user had it.
    pub async fn end(mut self, mut state: AppState, reviews: ReviewState) {
        if !*self.active.peek() {
            return;
        }
        self.pause();
        // The overlay stays up until everything is back, so nothing the user
        // clicks meanwhile is undone by the restoring.
        let Some(before) = self.before.take() else {
            return;
        };
        state.agent_open.set(false);
        state.branch_menu.set(false);
        match &before.repo {
            Some(path) => state.open_quietly(path.clone()).await,
            None => state.close(),
        }
        if before.repo.is_some() {
            state.show_tab(before.tab).await;
        }
        state.home_open.set(before.home);
        state.section.set(before.section);
        state.settings_open.set(before.settings);
        state.guide_open.set(before.guide);
        state.agent_open.set(before.agent);
        if before.reviews {
            reviews.show();
        } else {
            reviews.hide();
        }
        self.active.set(false);
        let _ = blocking(|| std::fs::remove_dir_all(demo_root())).await;
    }

    /// Brings up the screen the current stop needs.
    async fn show(self, mut state: AppState, reviews: ReviewState) {
        let Some(stop) = self.stop() else {
            return;
        };
        state.account_menu.set(false);
        state.clone_open.set(false);
        state.branch_menu.set(false);
        state.guide_open.set(stop.view == View::Help);
        state
            .settings_open
            .set(matches!(stop.view, View::Settings(_)));
        state.agent_open.set(stop.view == View::Agent);
        match stop.view {
            View::Reviews => reviews.show(),
            _ => reviews.hide(),
        }
        state.home_open.set(stop.view == View::Home);
        match stop.view {
            View::Settings(section) => state.section.set(section),
            View::History => state.show_tab(Tab::History).await,
            View::Changes | View::Agent => state.show_tab(Tab::Changes).await,
            View::Home | View::Reviews | View::Help => {}
        }
    }
}

/// Where the demo lives: a folder of the app's own under the temporary
/// directory, made fresh for every tour and removed when it ends.
fn demo_root() -> PathBuf {
    std::env::temp_dir().join("universal-git-desktop-tour")
}

/// Runs git in the demo with an identity and settings of its own, so the
/// user's hooks, signing and templates have no say.
fn git(dir: &Path, arguments: &[&str]) -> Result<(), String> {
    let mut command = Command::new("git");
    mergeline_core::programs::quiet(&mut command);
    let output = command
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Ada Lovelace",
            "-c",
            "user.email=ada@example.test",
            "-c",
            "commit.gpgsign=false",
            "-c",
            if cfg!(windows) {
                "core.hooksPath=NUL"
            } else {
                "core.hooksPath=/dev/null"
            },
            "-c",
            "init.defaultBranch=main",
        ])
        .args(arguments)
        .output()
        .map_err(|err| format!("Git could not be run for the tour's demo: {err}."))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "The tour's demo repository could not be made: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

const CATALOG_START: &str = "use std::collections::HashMap;

/// Prices in cents, keyed by ISBN.
#[derive(Default)]
pub struct Catalog {
    prices: HashMap<String, u64>,
}

impl Catalog {
    pub fn add(&mut self, isbn: &str, cents: u64) {
        self.prices.insert(isbn.to_string(), cents);
    }

    pub fn price(&self, isbn: &str) -> Option<u64> {
        self.prices.get(isbn).copied()
    }
}
";

const CATALOG_NOW: &str = "use std::collections::HashMap;

/// Prices in cents, keyed by ISBN.
///
/// The catalog never edits a price in place: a new edition is a new entry,
/// so the price someone saw when they added a book to their basket is the
/// price they are charged.
#[derive(Default)]
pub struct Catalog {
    prices: HashMap<String, u64>,
}

impl Catalog {
    pub fn add(&mut self, isbn: &str, cents: u64) {
        self.prices.insert(isbn.to_string(), cents);
    }

    pub fn price(&self, isbn: &str) -> Option<u64> {
        self.prices.get(isbn).copied()
    }

    /// Total of everything in the basket, in cents.
    pub fn total(&self, basket: &[String]) -> u64 {
        basket
            .iter()
            .filter_map(|isbn| self.price(isbn))
            .sum()
    }
}
";

/// Makes the demo: a small book shop with a few commits of history, a
/// staged change and two unstaged ones, so every stop has something real
/// to point at.
pub fn make_demo() -> Result<PathBuf, String> {
    let root = demo_root();
    if root.exists() {
        std::fs::remove_dir_all(&root)
            .map_err(|err| format!("The old tour demo could not be cleared: {err}."))?;
    }
    let repo = root.join("book-store");
    let write = |name: &str, text: &str| {
        let path = repo.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)
    };
    let fail = |err: std::io::Error| format!("The tour's demo could not be written: {err}.");
    std::fs::create_dir_all(&repo).map_err(fail)?;
    git(&repo, &["init", "-q"])?;
    write(
        "README.md",
        "# book-store\n\nA small catalog of books, priced in cents.\n",
    )
    .map_err(fail)?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "Start the book store"])?;
    write("src/catalog.rs", CATALOG_START).map_err(fail)?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "Keep prices by ISBN"])?;
    write(
        "src/lib.rs",
        "//! A small book store.\n\npub mod catalog;\n",
    )
    .map_err(fail)?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "Expose the catalog"])?;
    // The work in progress the tour points at.
    write(
        "README.md",
        "# book-store\n\nA small catalog of books, priced in cents.\n\nPrices are in cents, so rounding never bites.\n",
    )
    .map_err(fail)?;
    git(&repo, &["add", "README.md"])?;
    write("src/catalog.rs", CATALOG_NOW).map_err(fail)?;
    write(
        "src/basket.rs",
        "//! What the reader has gathered so far.\n\npub struct Basket {\n    pub isbns: Vec<String>,\n}\n",
    )
    .map_err(fail)?;
    Ok(repo)
}

/// Keeps the spotlight, the card and the pointer on the stop's element as
/// the page changes underneath — screens switching, lists loading, the
/// window resizing. Installed once; it does nothing while no tour shows.
pub const TOUR_SCRIPT: &str = r#"
    if (!window.__tour) {
        window.__tour = true;
        let pending = false;
        const place = () => {
            pending = false;
            const tour = document.querySelector('.tour');
            if (!tour) return;
            const spot = tour.querySelector('.tour-spot');
            const card = tour.querySelector('.tour-card');
            const pointer = tour.querySelector('.tour-pointer');
            const id = tour.dataset.target;
            const W = window.innerWidth, H = window.innerHeight, margin = 12, pad = 6;
            const el = [...document.querySelectorAll(`[data-testid="${id}"]`)]
                .find((e) => !tour.contains(e) && e.getBoundingClientRect().width > 0);
            const fresh = tour.dataset.seen !== tour.dataset.step;
            if (fresh) {
                tour.dataset.seen = tour.dataset.step;
                if (el) el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
                if (!tour.contains(document.activeElement)) {
                    tour.querySelector('[data-testid=tour-next]')?.focus({ preventScroll: true });
                }
            }
            const cw = card.offsetWidth, ch = card.offsetHeight;
            let cx, cy;
            if (el) {
                const r = el.getBoundingClientRect();
                const x = Math.max(r.left - pad, 2), y = Math.max(r.top - pad, 2);
                const w = Math.min(r.right + pad, W - 2) - x, h = Math.min(r.bottom + pad, H - 2) - y;
                Object.assign(spot.style, { left: x + 'px', top: y + 'px', width: w + 'px', height: h + 'px' });
                tour.dataset.found = 'true';
                Object.assign(pointer.style, {
                    left: (r.left + Math.min(r.width * 0.6, 120)) + 'px',
                    top: (r.top + Math.min(r.height * 0.6, 60)) + 'px',
                });
                // Beside the element when there is room — right, below, above,
                // left — and kept inside the window either way.
                if (x + w + margin + cw < W - margin) {
                    cx = x + w + margin; cy = y;
                } else if (y + h + margin + ch < H - margin) {
                    cx = x; cy = y + h + margin;
                } else if (y - margin - ch > margin) {
                    cx = x; cy = y - margin - ch;
                } else if (x - margin - cw > margin) {
                    cx = x - margin - cw; cy = y;
                } else {
                    cx = W - cw - margin * 2; cy = H - ch - margin * 2;
                }
            } else {
                Object.assign(spot.style, { left: W / 2 + 'px', top: H / 2 + 'px', width: '0px', height: '0px' });
                tour.dataset.found = 'false';
                cx = (W - cw) / 2; cy = (H - ch) / 2;
            }
            cx = Math.min(Math.max(cx, margin), W - cw - margin);
            cy = Math.min(Math.max(cy, margin), H - ch - margin);
            Object.assign(card.style, { left: cx + 'px', top: cy + 'px' });
            if (fresh) {
                pointer.classList.remove('pulse');
                void pointer.offsetWidth;
                pointer.classList.add('pulse');
            }
        };
        // Placed on the next frame — or shortly after, when no frame comes:
        // a window that is covered or on another desktop is given none.
        const due = () => { if (pending) place(); };
        const schedule = () => {
            if (!pending) { pending = true; requestAnimationFrame(due); setTimeout(due, 120); }
        };
        new MutationObserver((changes) => {
            const tour = document.querySelector('.tour');
            if (!tour) return;
            // The tour's own moves are not news, except a new stop.
            const news = changes.some((c) => !tour.contains(c.target)
                || (c.target === tour && (c.attributeName === 'data-step' || c.attributeName === 'data-target')));
            if (news) schedule();
        }).observe(document.body, { subtree: true, childList: true, attributes: true });
        window.addEventListener('resize', schedule);
        document.addEventListener('scroll', schedule, true);
        // Keyboard focus stays with the tour while it shows.
        document.addEventListener('focusin', (e) => {
            const tour = document.querySelector('.tour');
            if (tour && !tour.contains(e.target)) {
                tour.querySelector('[data-testid=tour-next]')?.focus({ preventScroll: true });
            }
        });
    }
"#;

/// The tour itself: dimmed screen, spotlight, pointer and card.
#[component]
pub fn TourOverlay() -> Element {
    let state = use_context::<AppState>();
    let reviews = use_context::<ReviewState>();
    let mut tour = use_context::<TourState>();
    if let Some(problem) = tour.problem.read().clone() {
        return rsx! {
            div { class: "backdrop", onclick: move |_| tour.problem.set(None),
                div { class: "dialog", role: "alertdialog", "data-testid": "tour-problem",
                    p { "{problem}" }
                    div { class: "dialog-actions",
                        button { class: "action", onclick: move |_| tour.problem.set(None), "Close" }
                    }
                }
            }
        };
    }
    if !*tour.active.read() {
        return rsx! {};
    }
    let Some(stop) = tour.stop() else {
        return rsx! {};
    };
    let at = *tour.at.read();
    let total = tour.stops.read().len();
    let last = at + 1 == total;
    let playing = *tour.playing.read();
    rsx! {
        div {
            class: "tour",
            "data-testid": "tour",
            "data-target": "{stop.target}",
            "data-step": "{at}",
            // A click on the dimmed screen does nothing but pause: the tour
            // never presses anything underneath.
            onclick: move |_| tour.pause(),
            onkeydown: move |e| {
                let step = match e.key() {
                    Key::ArrowRight => 1,
                    Key::ArrowLeft => -1,
                    _ => return,
                };
                e.prevent_default();
                dioxus::core::spawn_forever(tour.step(state, reviews, step));
            },
            div { class: "tour-spot", "data-testid": "tour-spot" }
            div { class: "tour-pointer", "data-testid": "tour-pointer", aria_hidden: "true",
                svg { view_box: "0 0 24 24", width: "22", height: "22",
                    path { d: "M5 3l13 8.2-5.6 1.3 3.4 6.4-2.6 1.4-3.4-6.5L5 18z" }
                }
            }
            div {
                class: "tour-card",
                "data-testid": "tour-card",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "tour-title",
                onclick: move |e| e.stop_propagation(),
                div { key: "{at}", class: "tour-text",
                    p { class: "tour-count", "data-testid": "tour-count", "{at + 1} of {total}" }
                    h2 { id: "tour-title", "data-testid": "tour-title", "{stop.title}" }
                    p { class: "tour-body", aria_live: "polite", {crate::os::shortcut(stop.body)} }
                    if !stop.missing.is_empty() {
                        p { class: "tour-missing", "data-testid": "tour-missing", {crate::os::shortcut(stop.missing)} }
                    }
                }
                div { class: "tour-progress", aria_hidden: "true",
                    for dot in 0..total {
                        span { key: "{dot}", class: if dot == at { "tour-dot here" } else if dot < at { "tour-dot done" } else { "tour-dot" } }
                    }
                }
                div { class: "tour-actions",
                    button {
                        class: "action quiet",
                        "data-testid": "tour-end",
                        onclick: move |_| {
                            dioxus::core::spawn_forever(tour.end(state, reviews));
                        },
                        "End tour"
                    }
                    span { class: "spacer" }
                    button {
                        class: "action quiet",
                        "data-testid": "tour-play",
                        aria_pressed: "{playing}",
                        onclick: move |_| if playing { tour.pause() } else { tour.play(state, reviews) },
                        if playing { "Pause" } else { "Play" }
                    }
                    button {
                        class: "action",
                        "data-testid": "tour-back",
                        disabled: at == 0,
                        onclick: move |_| {
                            dioxus::core::spawn_forever(tour.step(state, reviews, -1));
                        },
                        "Back"
                    }
                    button {
                        class: "action primary",
                        "data-testid": "tour-next",
                        onclick: move |_| {
                            dioxus::core::spawn_forever(tour.step(state, reviews, 1));
                        },
                        if last { "Finish" } else { "Next" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every stop points at an element that exists: a renamed button breaks
    /// this test, not the tour.
    #[test]
    fn every_target_is_a_test_id_in_the_interface() {
        let sources: String = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name() != "tour.rs" && entry.file_name() != "e2e.rs")
            .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
            .collect();
        for stop in STOPS {
            assert!(
                sources.contains(&format!("\"data-testid\": \"{}\"", stop.target))
                    || sources.contains(&format!("testid: \"{}\"", stop.target)),
                "no element has data-testid {:?}",
                stop.target
            );
        }
    }

    /// Every stop names a real guide chapter, so "Show me" finds it.
    #[test]
    fn every_chapter_is_in_the_guide() {
        for stop in STOPS {
            assert!(
                crate::guide::GUIDE
                    .iter()
                    .any(|section| section.title == stop.chapter),
                "no guide chapter is called {:?}",
                stop.chapter
            );
        }
    }

    #[test]
    fn the_demo_has_history_staged_and_unstaged_work() {
        let repo = make_demo().expect("the demo is made");
        let status = Command::new("git")
            .current_dir(&repo)
            .args(["status", "--porcelain"])
            .output()
            .unwrap();
        let status = String::from_utf8_lossy(&status.stdout);
        assert!(status.contains("M  README.md"), "{status}");
        assert!(status.contains(" M src/catalog.rs"), "{status}");
        assert!(status.contains("?? src/basket.rs"), "{status}");
        let log = Command::new("git")
            .current_dir(&repo)
            .args(["log", "--oneline"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&log.stdout).lines().count(), 3);
    }
}
