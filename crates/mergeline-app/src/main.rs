//! Mergeline's desktop application.

// A released Windows build is a window, not a console program with one.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent_screen;
mod agent_state;
mod bench;
mod branches;
mod changes;
mod clone_screen;
mod clone_state;
mod dialog;
mod diff_view;
mod e2e;
mod guide;
mod history;
mod icons;
mod menu;
mod os;
mod platform;
mod rail;
mod review;
mod review_state;
mod settings;
mod stashes;
mod state;
mod sync_state;
mod toolbar;
mod tour;
mod welcome;

use std::path::PathBuf;

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;

use crate::branches::BranchMenu;
use crate::changes::ChangesTab;
use crate::clone_screen::CloneScreen;
use crate::clone_state::CloneState;
use crate::dialog::{ConfirmDialog, IgnoreDialog};
use crate::guide::GuideScreen;
use crate::history::HistoryTab;
use crate::rail::Rail;
use crate::review::ReviewScreen;
use crate::review_state::ReviewState;
use crate::settings::{Section, SettingsScreen};
use crate::stashes::StashesTab;
use crate::state::{AppState, RemoteOp, Tab};
use crate::toolbar::Toolbar;
use crate::welcome::Welcome;

const THEME: &str = include_str!("../assets/theme.css");
/// The dark theme's colour declarations, without a selector.
const DARK: &str = include_str!("../assets/dark.css");

/// The page's head: the stylesheet, the dark colours under both the selector
/// for a forced dark theme and the system's dark appearance, and the saved
/// theme applied before anything is drawn.
fn head(settings: platform::Settings) -> String {
    let prefs = settings.prefs.script();
    let forced = match settings.theme.attribute() {
        "" => String::new(),
        name => format!("<script>document.documentElement.dataset.theme = '{name}';</script>"),
    };
    format!(
        "<style>{THEME}\n:root[data-theme=\"dark\"] {{ {DARK} }}\n\
         @media (prefers-color-scheme: dark) {{ :root:not([data-theme=\"light\"]) {{ {DARK} }} }}</style>{forced}<script>{prefs}</script>"
    )
}

/// The window's icon, decoded from the app's own PNG. Without it Windows
/// and Linux show the system's generic window icon instead of the app's.
fn window_icon() -> Option<dioxus::desktop::tao::window::Icon> {
    let png = std::io::Cursor::new(include_bytes!("../assets/icon.png"));
    let mut reader = png::Decoder::new(png).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    dioxus::desktop::tao::window::Icon::from_rgba(
        pixels[..info.buffer_size()].to_vec(),
        info.width,
        info.height,
    )
    .ok()
}

fn main() {
    // A self-update swaps the running program for the new one and leaves
    // the old behind, still locked for deletion until this process ends.
    // Whatever is left over is this process's own doing — sweep it now.
    #[cfg(windows)]
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
    {
        os::update::sweep(&dir);
    }
    let settings = platform::load_settings();
    let dark = settings.theme == platform::Theme::Dark;
    let window = WindowBuilder::new()
        .with_title(platform::APP_NAME)
        // The title bar is drawn by the system; it follows the app's theme.
        .with_theme(settings.theme.window())
        .with_window_icon(window_icon())
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(820.0, 520.0));
    let config = Config::new()
        .with_window(window)
        .with_menu(menu::build())
        // Web and mail links open in the browser (the framework does that);
        // nothing else may take the window away from the app.
        .with_navigation_handler(|_| false)
        // What shows before the page first draws.
        .with_background_color(if dark {
            (0x19, 0x19, 0x19, 0xff)
        } else {
            (0xf8, 0xf8, 0xf8, 0xff)
        })
        .with_custom_head(head(settings));
    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(App);
}

/// The repository to open at launch: the first command-line argument, then
/// `MERGELINE_REPO`, then the most recently opened one.
fn startup_repo(state: &AppState) -> Option<PathBuf> {
    std::env::args_os()
        .nth(1)
        .or_else(|| std::env::var_os("MERGELINE_REPO"))
        .map(PathBuf::from)
        .or_else(|| {
            // Only "the last repository" reopens one; a path given on the
            // command line is always honoured.
            (*state.launch.peek() == platform::Launch::LastRepository)
                .then(|| state.recent.peek().first().cloned())
                .flatten()
        })
}

/// Listens for window focus and the app-wide shortcuts. The script never
/// returns: its channel to Rust closes as soon as it does.
const WINDOW_EVENTS: &str = r#"
    window.addEventListener('focus', () => dioxus.send('focus'));
    window.addEventListener('keydown', (e) => {
        if (e.key === 'Escape') {
            dioxus.send('escape');
        } else if ((e.metaKey || e.ctrlKey) && ['o', 'r', 'b', '1', '2', '3', '4', ',', '/'].includes(e.key.toLowerCase())) {
            e.preventDefault();
            dioxus.send(e.key.toLowerCase());
        }
    });
    // An image in a description or comment loads only when clicked; the
    // marked link keeps the browser from opening it first.
    document.addEventListener('click', (e) => {
        const a = e.target instanceof Element ? e.target.closest('a.md-image') : null;
        if (!a) return;
        e.preventDefault();
        e.stopPropagation();
        dioxus.send('img:' + a.dataset.src);
    });
    await new Promise(() => {});
"#;

async fn handle_window_event(
    mut state: AppState,
    reviews: ReviewState,
    tour: tour::TourState,
    event: &str,
) {
    // A click on an image in a description or comment asks for the
    // picture; it is fetched and swapped in, never loaded silently.
    if let Some(url) = event.strip_prefix("img:") {
        spawn(reviews.load_image(url.to_string()));
        return;
    }
    // While the tour shows, Escape ends it and nothing else reaches the app.
    if *tour.active.peek() {
        if event == "escape" {
            tour.end(state, reviews).await;
        }
        return;
    }
    let open = state.repo.peek().is_some();
    let reviewing = *reviews.open.peek();
    match event {
        "escape" if *state.account_menu.peek() => state.account_menu.set(false),
        "," => {
            state.guide_open.set(false);
            state.clone_open.set(false);
            state.agent_open.set(false);
            state.settings_open.set(true);
        }
        "shortcuts" => state.open_settings(Section::Keyboard),
        "about" => state.open_settings(Section::About),
        "guide" | "/" => {
            state.settings_open.set(false);
            state.clone_open.set(false);
            state.agent_open.set(false);
            state.guide_open.set(true);
        }
        "update" => {
            state.open_settings(Section::Updates);
            state.check_for_update().await;
        }
        "tour" => tour.start(state, reviews, None).await,
        "project" => platform::open_url(menu::PROJECT_URL),
        "issue" => platform::open_url(&format!("{}/issues/new", menu::PROJECT_URL)),
        "escape"
            if *reviews.merge_open.peek()
                || *reviews.close_open.peek()
                || *reviews.delete_open.peek() =>
        {
            let mut reviews = reviews;
            reviews.merge_open.set(false);
            reviews.close_open.set(false);
            reviews.delete_open.set(false);
        }
        "escape" if *state.guide_open.peek() => state.guide_open.set(false),
        "escape" if *state.agent_open.peek() => state.agent_open.set(false),
        "escape" if *state.clone_open.peek() => state.clone_open.set(false),
        "escape" if *state.settings_open.peek() => state.settings_open.set(false),
        "3" => {
            state.settings_open.set(false);
            state.guide_open.set(false);
            state.clone_open.set(false);
            state.agent_open.set(false);
            reviews.show();
        }
        "r" if reviewing => reviews.refresh().await,
        "escape" if reviewing => reviews.hide(),
        "focus" if reviewing => {}
        "o" => {
            reviews.hide();
            state.choose_and_open().await;
        }
        "escape" if state.confirm.peek().is_some() => state.cancel_confirm(),
        "escape" if state.ignoring.peek().is_some() => state.cancel_ignore(),
        "escape" => state.branch_menu.set(false),
        _ if !open => {}
        "focus" | "r" => state.refresh().await,
        "b" if !reviewing => state.open_branch_menu().await,
        "close-repository" => {
            reviews.hide();
            state.close();
        }
        "editor" => state.open_in_editor(None),
        "terminal" => state.open_in_terminal(),
        "fetch" => state.remote(RemoteOp::Fetch).await,
        "pull" => state.remote(RemoteOp::Pull).await,
        "push" => state.remote(RemoteOp::Push).await,
        "force-push" => state.ask_force_push().await,
        "stash" if !reviewing => state.stash().await,
        "1" | "2" | "4" => {
            // Settings, the guide and Clone draw over the repository; a tab
            // chosen from the menu or keyboard is meant to be seen.
            state.settings_open.set(false);
            state.guide_open.set(false);
            state.clone_open.set(false);
            reviews.hide();
            state.home_open.set(false);
            let tab = match event {
                "1" => Tab::Changes,
                "2" => Tab::History,
                _ => Tab::Stashes,
            };
            state.show_tab(tab).await;
        }
        _ => {}
    }
}

#[component]
fn App() -> Element {
    if std::env::var_os("MERGELINE_BENCH").is_some() {
        return rsx! { bench::BenchScreen {} };
    }
    let state = use_hook(AppState::new);
    use_context_provider(|| state);
    let reviews = use_hook(ReviewState::new);
    use_context_provider(|| reviews);
    let clone = use_hook(CloneState::new);
    use_context_provider(|| clone);
    let agents = use_hook(crate::agent_state::AgentState::new);
    use_context_provider(|| agents);
    let tour = use_hook(tour::TourState::new);
    use_context_provider(|| tour);

    use_future(move || async move {
        agents.refresh();
        state.watch_repo();
        if let Some(path) = startup_repo(&state) {
            state.open(path).await;
        }
        if *state.launch.peek() == platform::Launch::Reviews {
            reviews.show();
        }
        // A section can be opened directly, for development and screenshots.
        if let Ok(id) = std::env::var("MERGELINE_OPEN_SETTINGS")
            && let Some(section) = Section::from_id(&id)
        {
            state.open_settings(section);
        }
        // Same idea as the settings hook: open the Clone screen directly.
        if std::env::var_os("MERGELINE_OPEN_CLONE").is_some() {
            let mut state = state;
            state.clone_open.set(true);
        }
        if std::env::var_os("MERGELINE_OPEN_AGENT").is_some() {
            let mut state = state;
            state.agent_open.set(true);
        }
        // And this one both opens the panel and asks, so a screenshot can
        // hold a real conversation.
        if let Ok(question) = std::env::var("MERGELINE_AGENT_ASK") {
            let mut state = state;
            state.agent_open.set(true);
            agents.ask(state, question);
        }
        // A request opened directly, by its label (`acme/app#7`), and with
        // `MERGELINE_OPEN_MERGE` or `MERGELINE_OPEN_CLOSE` the dialog that
        // asks about merging or closing it: for development and screenshots.
        if let Ok(label) = std::env::var("MERGELINE_OPEN_REQUEST") {
            let mut reviews = reviews;
            reviews.open.set(true);
            reviews.refresh().await;
            let found = reviews
                .requests
                .peek()
                .iter()
                .find(|request| request.id.label() == label)
                .map(|request| request.id.clone());
            if let Some(id) = found {
                reviews.select(id).await;
                if std::env::var_os("MERGELINE_OPEN_MERGE").is_some() {
                    reviews.merge_open.set(true);
                }
                if std::env::var_os("MERGELINE_OPEN_CLOSE").is_some() {
                    reviews.close_open.set(true);
                }
            }
        }
        // The tour, started at a given stop, for development and screenshots.
        if let Ok(stop) = std::env::var("MERGELINE_TOUR") {
            tour.start(state, reviews, None).await;
            let stop = stop.parse::<isize>().unwrap_or(0);
            tour.go(state, reviews, stop).await;
        }
        if *state.check_updates.peek() {
            spawn(state.check_for_update());
        }
        if crate::sync_state::load_bookkeeping().enabled {
            spawn(async move { state.sync_now().await });
        }
        if std::env::var_os("MERGELINE_E2E").is_some() {
            e2e::run(state).await;
        }
        match std::env::var("MERGELINE_PROBE").as_deref() {
            Ok("reviews") => e2e::probe_reviews().await,
            Ok("accounts") => e2e::probe_accounts().await,
            Ok("window") => e2e::probe_window().await,
            Ok("sync") => e2e::probe_sync().await,
            Ok("notify") => e2e::probe_notify().await,
            Ok("signin") => e2e::probe_signin().await,
            Ok("open") => e2e::probe_open().await,
            _ => {}
        }
    });
    use_future(move || async move {
        document::eval(tour::TOUR_SCRIPT);
        let mut events = document::eval(WINDOW_EVENTS);
        while let Ok(event) = events.recv::<String>().await {
            handle_window_event(state, reviews, tour, &event).await;
        }
    });

    // A clicked notification leaves word of the request it was about; the
    // app opens that request and comes forward. Looked for often, since the
    // click may come while the app is already in front.
    use_future(move || async move {
        loop {
            if let Some(request) = platform::take_notification_click() {
                let mut state = state;
                state.settings_open.set(false);
                state.guide_open.set(false);
                state.clone_open.set(false);
                state.account_menu.set(false);
                // The end-to-end check runs beside someone's own work, and
                // must not take the screen from it.
                if std::env::var_os("MERGELINE_E2E").is_none() {
                    let window = dioxus::desktop::window();
                    window.set_minimized(false);
                    window.set_visible(true);
                    window.set_focus();
                }
                reviews.open_notified(&request).await;
            }
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        }
    });

    // Looks for new review requests while the app runs.
    use_future(move || async move {
        let test_seconds = std::env::var("MERGELINE_NOTIFY_SECONDS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok());
        tokio::time::sleep(std::time::Duration::from_secs(test_seconds.unwrap_or(5))).await;
        loop {
            let prefs = state.prefs.peek().clone();
            if prefs.notify_review {
                reviews.poll_review_requests().await;
            }
            let wait = test_seconds.unwrap_or(u64::from(prefs.notify_minutes) * 60);
            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        }
    });

    // The menu bar sends the id of the item that was chosen.
    dioxus::desktop::use_muda_event_handler(move |event| {
        let id = event.id().0.clone();
        spawn(async move { handle_window_event(state, reviews, tour, &id).await });
    });

    let open = state.repo.read().is_some() && !*state.home_open.read();
    let tab = *state.tab.read();
    rsx! {
        div { class: "app",
            Rail {}
            div { class: "stage",
                if *state.guide_open.read() {
                    GuideScreen {}
                } else if *state.clone_open.read() {
                    CloneScreen {}
                } else if *state.settings_open.read() {
                    SettingsScreen {}
                } else if *reviews.open.read() {
                    div { class: "repo-body",
                        div { class: "review-wrap",
                            ReviewScreen {}
                        }
                        if *state.agent_open.read() {
                            agent_screen::AgentScreen {}
                        }
                    }
                } else if open {
                    Toolbar {}
                    div { class: "repo-body",
                        match tab {
                            Tab::Changes => rsx! { ChangesTab {} },
                            Tab::History => rsx! { HistoryTab {} },
                            Tab::Stashes => rsx! { StashesTab {} },
                        }
                        if *state.agent_open.read() {
                            agent_screen::AgentScreen {}
                        }
                    }
                    if *state.branch_menu.read() {
                        BranchMenu {}
                    }
                } else {
                    Welcome {}
                }
            }
            ConfirmDialog {}
            IgnoreDialog {}
            crate::dialog::ExplanationDialog {}
            tour::TourOverlay {}
        }
    }
}
