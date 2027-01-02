//! The Settings page: a panel of sections on the left, the chosen section's
//! settings on the right. Every setting applies as soon as it is changed.

use dioxus::prelude::*;

use mergeline_core::review::ForgeKind;
use mergeline_forge::setup::{self, ToolStatus};

use mergeline_git::config::{GitConfig, PullMode};

use crate::platform::{self, Launch, Prefs, Theme};
use crate::review_state::ReviewState;
use crate::state::{AppState, UpdateStatus};

/// Every shortcut: where it applies, the keys, and what it does.
pub const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("Anywhere", "⌘O", "Open a repository"),
    (
        "Anywhere",
        "⌘R",
        "Re-read the repository, or the review inbox",
    ),
    ("Anywhere", "⌘1  ⌘2", "Changes and History"),
    ("Anywhere", "⌘3", "Reviews"),
    ("Anywhere", "⌘4", "Stashes"),
    ("Anywhere", "⌘B", "Branch menu"),
    ("Anywhere", "⇧⌘E", "Open the repository in your editor"),
    (
        "Anywhere",
        "⇧⌘T",
        "Open the repository in your terminal app",
    ),
    ("Anywhere", "⌘,", "Settings"),
    ("Anywhere", "⌘/", "User guide"),
    ("Anywhere", "Esc", "Close a dialog or menu; leave Reviews"),
    ("File list", "↑  ↓", "Select a file"),
    ("File list", "Enter", "Stage or unstage the file"),
    (
        "File list",
        "Delete",
        "Discard the file's changes (asks first)",
    ),
    ("File list", "i", "Ignore the file, its folder or its type"),
    ("Commit message", "⌘↩", "Commit"),
    ("Diff", "↑  ↓  j  k", "Move by line"),
    (
        "Diff",
        "Page Up  Page Down  Home  End",
        "Move by page, or to either end",
    ),
    ("Diff", "n  p", "Next or previous file"),
    ("Diff", "s", "Stage or unstage the hunk under the cursor"),
    ("Diff", "d", "Discard that hunk (asks first)"),
    ("Request diff", "c", "Comment on the line under the cursor"),
    (
        "Request diff",
        "v",
        "Mark the file under the cursor as viewed, or clear the mark",
    ),
    ("Comment box", "⌘↩", "Send"),
    (
        "Branch menu",
        "↑  ↓  Enter",
        "Pick a branch; a new name creates one",
    ),
    (
        "History, Stashes, Reviews",
        "↑  ↓",
        "Select a commit, a stash or a request",
    ),
];

/// The pages of Settings, in the order the left panel lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Appearance,
    Notifications,
    Keyboard,
    Accounts,
    Sync,
    Agents,
    Git,
    Syntax,
    Editor,
    Terminal,
    Updates,
    About,
}

impl Section {
    pub const ALL: [Section; 13] = [
        Section::General,
        Section::Appearance,
        Section::Notifications,
        Section::Keyboard,
        Section::Accounts,
        Section::Sync,
        Section::Agents,
        Section::Git,
        Section::Syntax,
        Section::Editor,
        Section::Terminal,
        Section::Updates,
        Section::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::Appearance => "Appearance",
            Section::Notifications => "Notifications",
            Section::Keyboard => "Keyboard",
            Section::Accounts => "Accounts",
            Section::Sync => "Sync",
            Section::Agents => "AI agents",
            Section::Git => "Git",
            Section::Syntax => "Syntax",
            Section::Editor => "External editor",
            Section::Terminal => "Terminal",
            Section::Updates => "Updates",
            Section::About => "About",
        }
    }

    /// A short name for selectors and saved state.
    /// The section with this [`Section::id`], for opening one directly.
    pub fn from_id(id: &str) -> Option<Section> {
        Section::ALL.into_iter().find(|section| section.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Section::Editor => "editor",
            other => match other.title() {
                "General" => "general",
                "Appearance" => "appearance",
                "Notifications" => "notifications",
                "Keyboard" => "keyboard",
                "Accounts" => "accounts",
                "Sync" => "sync",
                "AI agents" => "agents",
                "Git" => "git",
                "Syntax" => "syntax",
                "Terminal" => "terminal",
                "Updates" => "updates",
                _ => "about",
            },
        }
    }
}

#[component]
pub fn SettingsScreen() -> Element {
    let mut state = use_context::<AppState>();
    let reviews = use_context::<ReviewState>();
    let mut tools = use_signal(find_tools);
    let mut notify_problem = use_signal(|| None::<String>);
    let open = *state.settings_open.read();
    // Each time the dialog opens: the user may have installed a tool or
    // signed in since it was last shown.
    use_effect(use_reactive!(|open| {
        if open {
            tools.set(find_tools());
            if reviews.accounts.peek().is_empty() {
                spawn(reviews.refresh());
            }
        }
    }));
    let theme = *state.theme.read();
    let update = state.update.read().clone();
    let current = env!("CARGO_PKG_VERSION");
    let checking = *reviews.loading.read();
    // Looks again for the tools, then asks each forge who is signed in.
    let mut recheck = move || {
        tools.set(find_tools());
        spawn(reviews.refresh());
    };

    let section = *state.section.read();
    let mut query = use_signal(String::new);
    let searching = !query.read().trim().is_empty();
    let results = find(&query.read());
    // While searching, the panel lists only the sections that hold a match.
    let listed: Vec<Section> = Section::ALL
        .into_iter()
        .filter(|item| !searching || results.iter().any(|(found, _)| found == item))
        .collect();
    let mut filter = use_signal(String::new);
    let needle = filter.read().to_lowercase();
    let shortcuts: Vec<(&str, String, &str)> = SHORTCUTS
        .iter()
        .map(|(place, keys, what)| (*place, crate::os::shortcut(keys), *what))
        .filter(|(place, keys, what)| {
            needle.is_empty()
                || [place, &keys.as_str(), what]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&needle))
        })
        .collect();
    let launch = *state.launch.read();
    let prefs = state.prefs.read().clone();
    let recent = state.recent.read().len();

    rsx! {
        header { class: "toolbar",
            h1 { class: "screen-title", "Settings" }
        }
        div { class: "settings", "data-testid": "settings",
            div { class: "settings-side",
            input {
                class: "menu-filter settings-search",
                r#type: "search",
                "data-testid": "settings-search",
                placeholder: "Search settings",
                aria_label: "Search settings",
                value: "{query}",
                oninput: move |e| query.set(e.value()),
                onkeydown: move |e| {
                    if e.key() != Key::Enter {
                        return;
                    }
                    let first = find(&query.peek()).first().copied();
                    if let Some((section, _)) = first {
                        state.section.set(section);
                        query.set(String::new());
                    }
                },
            }
            nav {
                class: "settings-nav",
                role: "tablist",
                aria_label: "Settings sections",
                aria_orientation: "vertical",
                onkeydown: move |e| {
                    let step: isize = match e.key() {
                        Key::ArrowDown => 1,
                        Key::ArrowUp => -1,
                        _ => return,
                    };
                    e.prevent_default();
                    let current = Section::ALL.iter().position(|s| *s == *state.section.peek()).unwrap_or(0);
                    if let Some(next) = current.checked_add_signed(step).and_then(|i| Section::ALL.get(i)) {
                        state.section.set(*next);
                        document::eval(&format!(
                            "document.querySelector('[data-testid=settings-nav-{}]')?.focus();",
                            next.id()
                        ));
                    }
                },
                if listed.is_empty() {
                    p { class: "hint", "No setting matches." }
                }
                for item in listed {
                    button {
                        key: "{item.id()}",
                        class: "settings-nav-item",
                        role: "tab",
                        "data-testid": "settings-nav-{item.id()}",
                        aria_selected: "{item == section}",
                        tabindex: if item == section { "0" } else { "-1" },
                        onclick: move |_| state.section.set(item),
                        "{item.title()}"
                    }
                }
            }
            }
            if searching {
                section { class: "settings-page", "data-testid": "settings-results", aria_label: "Search results",
                    h2 { "Results" }
                    if results.is_empty() {
                        p { class: "hint", "No setting matches. Try another word." }
                    }
                    for (found, label) in results {
                        button {
                            key: "{found.id()}{label}",
                            class: "result",
                            "data-testid": "settings-result",
                            onclick: move |_| {
                                state.section.set(found);
                                query.set(String::new());
                            },
                            span { class: "result-label", "{label}" }
                            span { class: "result-place", "{found.title()}" }
                        }
                    }
                }
            } else {
            section {
                class: "settings-page",
                role: "tabpanel",
                aria_label: "{section.title()}",
                "data-testid": "settings-page",
                "data-section": "{section.id()}",
                h2 { "{section.title()}" }
                match section {
                    Section::General => rsx! {
                        label { class: "settings-row",
                            "When the app starts, show"
                            select {
                                "data-testid": "launch",
                                onchange: move |e| state.set_launch(Launch::from_id(&e.value())),
                                option { value: "last", selected: launch == Launch::LastRepository, "The last repository" }
                                option { value: "welcome", selected: launch == Launch::Welcome, "Home" }
                                option { value: "reviews", selected: launch == Launch::Reviews, "Reviews" }
                            }
                        }
                        div { class: "settings-row",
                            span { "data-testid": "recent-count", "{recent} recent repositories remembered." }
                            button {
                                class: "action",
                                "data-testid": "clear-recent",
                                disabled: recent == 0,
                                onclick: move |_| state.clear_recent(),
                                "Forget them"
                            }
                        }
                    },
                    Section::Appearance => rsx! {
                    label { class: "settings-row",
                        "Theme"
                        select {
                            "data-testid": "theme",
                            onmounted: move |e| async move {
                                let _ = e.set_focus(true).await;
                            },
                            onchange: move |e| state.set_theme(Theme::from_attribute(&e.value())),
                            option { value: "", selected: theme == Theme::System, "Match the system" }
                            option { value: "light", selected: theme == Theme::Light, "Light" }
                            option { value: "dark", selected: theme == Theme::Dark, "Dark" }
                        }
                    }
                        label { class: "settings-row",
                            "Interface text"
                            select {
                                "data-testid": "text-size",
                                onchange: move |e| state.update_prefs(move |p| p.text_size = e.value().parse().unwrap_or(13)),
                                for size in Prefs::TEXT_SIZES {
                                    option { value: "{size}", selected: prefs.text_size == size, "{size} px" }
                                }
                            }
                        }
                        label { class: "settings-row",
                            "Code in diffs"
                            select {
                                "data-testid": "code-size",
                                onchange: move |e| state.update_prefs(move |p| p.code_size = e.value().parse().unwrap_or(12)),
                                for size in Prefs::CODE_SIZES {
                                    option { value: "{size}", selected: prefs.code_size == size, "{size} px" }
                                }
                            }
                        }
                        label { class: "check settings-row",
                            input {
                                r#type: "checkbox",
                                "data-testid": "compact",
                                checked: prefs.compact,
                                onchange: move |e| state.update_prefs(move |p| p.compact = e.checked()),
                            }
                            "Compact rows in lists"
                        }
                    },
                    Section::Syntax => rsx! {
                        label { class: "check settings-row",
                            input {
                                r#type: "checkbox",
                                "data-testid": "highlight",
                                checked: prefs.highlight,
                                onchange: move |e| state.update_prefs(move |p| p.highlight = e.checked()),
                            }
                            "Colour code by its syntax"
                        }
                        label { class: "settings-row",
                            "A tab is as wide as"
                            select {
                                "data-testid": "tab-width",
                                onchange: move |e| state.update_prefs(move |p| p.tab_width = e.value().parse().unwrap_or(4)),
                                for width in Prefs::TAB_WIDTHS {
                                    option { value: "{width}", selected: prefs.tab_width == width, "{width} spaces" }
                                }
                            }
                        }
                        label { class: "check settings-row",
                            input {
                                r#type: "checkbox",
                                "data-testid": "hide-whitespace",
                                checked: prefs.hide_whitespace,
                                onchange: move |e| state.update_prefs(move |p| p.hide_whitespace = e.checked()),
                            }
                            "Leave out lines that differ only in spacing"
                        }
                        p { class: "hint",
                            "This applies to your local changes and to History. While it is on, single hunks cannot be staged, because a diff with lines left out does not apply."
                        }
                    },
                    Section::Git => rsx! {
                        GitSection {}
                    },
                    Section::Editor => rsx! {
                        AppChoice {
                            label: "Open files and repositories in",
                            testid: "editor-choice",
                            apps: platform::EDITORS,
                            chosen: prefs.editor.clone(),
                            on_choose: move |choice| state.update_prefs(move |p| p.editor = choice),
                        }
                        p { class: "hint",
                            {crate::os::shortcut("Used by Editor in the toolbar (⇧⌘E), which opens the repository, and by \"Open in editor\" above a file's diff.")}
                        }
                    },
                    Section::Terminal => rsx! {
                        AppChoice {
                            label: "Open repositories in",
                            testid: "terminal-choice",
                            apps: platform::TERMINALS,
                            chosen: prefs.terminal.clone(),
                            on_choose: move |choice| state.update_prefs(move |p| p.terminal = choice),
                        }
                        p { class: "hint", {crate::os::shortcut("Used by Terminal in the toolbar (⇧⌘T), which opens a window in the repository's folder.")} }
                    },
                    Section::Keyboard => rsx! {
                        input {
                            class: "menu-filter keys-filter",
                            r#type: "search",
                            "data-testid": "keys-filter",
                            placeholder: "Find a shortcut",
                            aria_label: "Find a shortcut",
                            value: "{filter}",
                            oninput: move |e| filter.set(e.value()),
                        }
                        if shortcuts.is_empty() {
                            p { class: "hint", "No shortcut matches." }
                        }
                        table { class: "keys",
                            tbody {
                                for (place, keys, what) in shortcuts {
                                    tr { key: "{place}{keys}",
                                        td { "{place}" }
                                        td { kbd { "{keys}" } }
                                        td { "{what}" }
                                    }
                                }
                            }
                        }
                    },
                    Section::Accounts => rsx! {
                    p { class: "hint",
                        "The app signs in through each forge's own command-line tool where there is one, or through an API token you paste. Tokens are kept in the system's credential store."
                    }
                    for account in account_rows(&reviews) {
                        if let Some(tool) = tools.read().iter().find(|tool| tool.kind == account.kind).cloned() {
                            AccountRow {
                                key: "{account.host}",
                                tool,
                                host: account.host.clone(),
                                on_changed: move |_| recheck(),
                            }
                        }
                    }
                    AddHost { on_added: move |_| recheck() }
                    button {
                        class: "action",
                        "data-testid": "check-accounts",
                        disabled: checking,
                        onclick: move |_| recheck(),
                        if checking { "Checking…" } else { "Check accounts" }
                    }
                    },
                    Section::Sync => rsx! {
                        SyncSection {}
                    },
                    Section::Agents => rsx! {
                        AgentsSection {}
                    },
                    Section::Updates => rsx! {
                        div { "data-testid": "updates",
                    p { class: "account", "data-testid": "update-status",
                        match &update {
                            UpdateStatus::NotChecked => format!("You have version {current}."),
                            UpdateStatus::Checking => "Checking for a newer version…".to_string(),
                            UpdateStatus::UpToDate => format!("Version {current} is the latest."),
                            UpdateStatus::Available(release) => {
                                format!("Version {} is available. You have {current}.", release.version)
                            }
                            UpdateStatus::Failed(why) => format!("The check did not finish. {why}"),
                        }
                    }
                    if let UpdateStatus::Available(release) = &update {
                        if !release.notes.is_empty() {
                            pre { class: "prose release-notes", "data-testid": "release-notes", "{release.notes}" }
                        }
                        UpdateAction { release: release.clone() }
                    }
                    div { class: "settings-row",
                        button {
                            class: "action",
                            "data-testid": "check-update",
                            disabled: update == UpdateStatus::Checking,
                            onclick: move |_| async move { state.check_for_update().await },
                            "Check for updates"
                        }
                        label { class: "check",
                            input {
                                r#type: "checkbox",
                                "data-testid": "auto-update",
                                checked: *state.check_updates.read(),
                                onchange: move |e| state.set_check_updates(e.checked()),
                            }
                            "Check when the app starts"
                        }
                    }
                        }
                    },
                    Section::About => rsx! {
                        p { class: "about-name", "{platform::APP_NAME} {current}" }
                        p { class: "account", "Free software under the MIT licence." }
                        div { class: "settings-row",
                            button {
                                class: "action",
                                "data-testid": "about-guide",
                                onclick: move |_| state.guide_open.set(true),
                                "User guide"
                            }
                            button {
                                class: "action",
                                onclick: move |_| platform::open_url(crate::menu::PROJECT_URL),
                                "Project on GitHub"
                            }
                            button {
                                class: "action",
                                onclick: move |_| platform::open_url(&format!("{}/issues/new", crate::menu::PROJECT_URL)),
                                "Report a problem"
                            }
                        }
                        div { class: "settings-row",
                            span { "Settings folder" }
                            code { class: "config-path", title: "{platform::config_path()}", "{platform::config_path()}" }
                            button {
                                class: "action",
                                "data-testid": "show-config",
                                onclick: move |_| platform::reveal(&platform::config_path()),
                                "Show in {crate::os::FILE_MANAGER}"
                            }
                        }
                    },
                    Section::Notifications => rsx! {
                        label { class: "check settings-row",
                            input {
                                r#type: "checkbox",
                                "data-testid": "notify-review",
                                checked: prefs.notify_review,
                                onchange: move |e| state.update_prefs(move |p| p.notify_review = e.checked()),
                            }
                            "Notify me when a new request names me as reviewer"
                        }
                        label { class: "settings-row",
                            "Look for new requests every"
                            select {
                                "data-testid": "notify-minutes",
                                disabled: !prefs.notify_review,
                                onchange: move |e| state.update_prefs(move |p| p.notify_minutes = e.value().parse().unwrap_or(5)),
                                for minutes in Prefs::NOTIFY_MINUTES {
                                    option { value: "{minutes}", selected: prefs.notify_minutes == minutes, "{minutes} minutes" }
                                }
                            }
                        }
                        div { class: "settings-row",
                            button {
                                class: "action",
                                "data-testid": "notify-test",
                                // Off the interface's thread: macOS may be
                                // asking whether the app may notify at all.
                                onclick: move |_| async move {
                                    let shown = crate::state::blocking(|| {
                                        platform::notify(platform::APP_NAME, "Test", "Notifications are working.", None)
                                    })
                                    .await;
                                    notify_problem.set(shown.err());
                                },
                                "Send a test notification"
                            }
                        }
                        if let Some(why) = notify_problem.read().as_ref() {
                            p { class: "account error", "data-testid": "notify-problem", "{why}" }
                        }
                        p { class: "hint",
                            "The app looks only while it is running, on GitHub and GitLab. The first look takes note of the requests already waiting for you and announces none of them. A new one also puts a count on the Reviews button."
                        }
                        if cfg!(target_os = "macos") {
                            p { class: "hint",
                                "macOS lists these under Script Editor in System Settings > Notifications. If the test shows nothing, allow notifications for Script Editor there."
                            }
                        }
                    },
                }
            }
            }
        }
    }
}

/// The one-click update: download, install, and the restart that is always
/// the user's own click. The manual links stay underneath in case the
/// automatic path cannot go through.
#[component]
fn UpdateAction(release: mergeline_forge::updates::Release) -> Element {
    let state = use_context::<AppState>();
    let step = state.update_step.read().clone();
    rsx! {
        match &step {
            Some(crate::state::UpdateStep::Downloading { got, total }) => rsx! {
                p { class: "account", "data-testid": "update-progress",
                    match total {
                        Some(total) if *total > 0 => format!(
                            "Downloading… {:.0} of {:.0} MB",
                            *got as f64 / 1_000_000.0,
                            *total as f64 / 1_000_000.0
                        ),
                        _ => format!("Downloading… {:.0} MB", *got as f64 / 1_000_000.0),
                    }
                }
            },
            Some(crate::state::UpdateStep::Installing) => rsx! {
                p { class: "account", "data-testid": "update-progress", "Installing…" }
            },
            Some(crate::state::UpdateStep::Ready(_)) => rsx! {
                div { class: "settings-row",
                    button {
                        class: "action primary",
                        "data-testid": "restart-update",
                        onclick: move |_| state.restart_for_update(),
                        "Restart now"
                    }
                }
                p { class: "hint",
                    "The update is in place. Restarting opens the new version; if you do nothing, it applies when you next quit and open the app."
                }
            },
            Some(crate::state::UpdateStep::Failed(why)) => rsx! {
                p { class: "account error", "data-testid": "update-progress", "The update did not go through. {why}" }
                ManualLinks { release: release.clone() }
            },
            None => rsx! {
                if release.update.is_some() {
                    div { class: "settings-row",
                        button {
                            class: "action primary",
                            "data-testid": "install-update",
                            onclick: {
                                let for_install = release.clone();
                                move |_| {
                                    let release = for_install.clone();
                                    async move { state.install_update(release).await }
                                }
                            },
                            "Update to version {release.version}"
                        }
                    }
                    p { class: "hint",
                        "Downloads the new version, puts it in place of this one, and offers a restart. Nothing else is touched."
                    }
                }
                ManualLinks { release: release.clone() }
            },
        }
    }
}

/// The Sync section: one switch, one button, and the plain truth about
/// what goes where.
#[component]
fn SyncSection() -> Element {
    let state = use_context::<AppState>();
    let status = state.sync.read().clone();
    let signed = crate::sync_state::signed_in();
    rsx! {
        div { "data-testid": "sync",
            if !signed {
                p { class: "account", "data-testid": "sync-status",
                    "Sync uses your GitHub sign-in, and there is none yet. Sign in with gh auth login in a terminal, then come back."
                }
            } else {
                match &status {
                    crate::state::SyncStatus::Off => rsx! {
                        p { class: "account", "data-testid": "sync-status",
                            "Keep this app's settings the same on every computer you use. They live in a private repository on your own GitHub — only you can see it."
                        }
                        div { class: "settings-row",
                            button {
                                class: "action primary",
                                "data-testid": "sync-enable",
                                onclick: move |_| async move { state.enable_sync().await },
                                "Turn sync on"
                            }
                        }
                        SyncFootnote {}
                    },
                    other => rsx! {
                        p { class: "account", "data-testid": "sync-status",
                            match other {
                                crate::state::SyncStatus::Idle => "Sync is on.".to_string(),
                                crate::state::SyncStatus::Busy => "Syncing…".to_string(),
                                crate::state::SyncStatus::Done(what) => what.clone(),
                                crate::state::SyncStatus::Failed(why) => {
                                    format!("The sync did not go through. {why}")
                                }
                                crate::state::SyncStatus::Off => String::new(),
                            }
                        }
                        div { class: "settings-row",
                            button {
                                class: "action",
                                "data-testid": "sync-now",
                                disabled: *other == crate::state::SyncStatus::Busy,
                                onclick: move |_| async move { state.sync_now().await },
                                "Sync now"
                            }
                            button {
                                class: "action quiet",
                                "data-testid": "sync-disable",
                                onclick: move |_| state.disable_sync(),
                                "Turn sync off"
                            }
                        }
                        SyncFootnote {}
                    },
                }
            }
        }
    }
}

/// What syncs and what never does, in one small paragraph.
#[component]
fn SyncFootnote() -> Element {
    rsx! {
        p { class: "hint",
            "Settings, recent repositories, and custom forge hosts are synced. Tokens never are — sign-in stays in each machine's own credential store. Changes push a moment after you make them, and the app pulls when it starts."
        }
    }
}

/// The manual route, small, for when the automatic one cannot go.
#[component]
fn ManualLinks(release: mergeline_forge::updates::Release) -> Element {
    rsx! {
        div { class: "settings-row",
            if let Some(download) = release.download.clone() {
                button {
                    class: "action quiet",
                    "data-testid": "download-update",
                    onclick: move |_| platform::open_url(&download),
                    "Download it myself"
                }
            }
            button {
                class: "action quiet",
                "data-testid": "release-page",
                onclick: {
                    let page = release.page.clone();
                    move |_| platform::open_url(&page)
                },
                "Release page"
            }
        }
    }
}

/// The AI agents section: what is on the machine, and which one the app
/// asks. Agents sign in through their own command-line tools; the app never
/// holds a token.
#[component]
fn AgentsSection() -> Element {
    let state = use_context::<AppState>();
    let agents = use_context::<crate::agent_state::AgentState>();
    let prefs = state.prefs.read().clone();
    rsx! {
        p { class: "hint",
            "AI agents can write commit messages and explain changes. Each agent signs in with its own command-line tool — nothing is stored in the app."
        }
        label { class: "settings-row",
            "Ask"
            select {
                "data-testid": "agent-choice",
                onchange: move |e| {
                    state.update_prefs(move |p| p.agent = e.value().parse().unwrap_or(0));
                },
                for (index, setup) in agents.setups.read().iter().enumerate() {
                    option {
                        value: "{index}",
                        selected: prefs.agent as usize == index,
                        disabled: setup.command.is_none(),
                        if setup.command.is_some() {
                            "{setup.kind.name()}"
                        } else {
                            "{setup.kind.name()} (not installed)"
                        }
                    }
                }
            }
        }
        for setup in agents.setups.read().iter() {
            div { class: "settings-row agent-status", "data-testid": "agent-{setup.kind.cli()}",
                span { class: "agent-name", "{setup.kind.name()}" }
                span { class: "agent-state",
                    if setup.command.is_some() {
                        "Ready"
                    } else if setup.cli_present {
                        "{setup.kind.cli()} is installed; its agent adapter is not"
                    } else {
                        "Not installed"
                    }
                }
            }
        }
        p { class: "hint",
            "To use Claude Code, install claude-agent-acp. Codex uses codex-acp. Gemini CLI, opencode and Grok speak the agent protocol themselves."
        }
    }
}

/// A menu of apps: "the first one installed", then each app, with those
/// that are not installed greyed out. A choice synced from another system
/// may not be on this one's list; it stays selectable under its own name.
#[component]
fn AppChoice(
    label: &'static str,
    testid: &'static str,
    apps: &'static [&'static str],
    chosen: String,
    on_choose: EventHandler<String>,
) -> Element {
    let automatic = platform::chosen_app(apps, "").map_or_else(
        || "none is installed".to_string(),
        |name| format!("now {name}"),
    );
    let elsewhere = !chosen.is_empty() && !apps.contains(&chosen.as_str());
    rsx! {
        label { class: "settings-row",
            "{label}"
            select {
                "data-testid": testid,
                onchange: move |e| on_choose.call(e.value()),
                option { value: "", selected: chosen.is_empty(), "The first one installed ({automatic})" }
                if elsewhere {
                    option { value: "{chosen}", selected: true, "{chosen} (not on this system)" }
                }
                for name in apps.iter().copied() {
                    option {
                        key: "{name}",
                        value: "{name}",
                        selected: chosen == name,
                        disabled: !platform::app_installed(name),
                        if platform::app_installed(name) { "{name}" } else { "{name} (not installed)" }
                    }
                }
            }
        }
    }
}

/// Every setting, for the search box: its section, its name as the page
/// shows it, and other words someone might type to find it.
const INDEX: &[(Section, &str, &str)] = &[
    (
        Section::General,
        "What the app shows when it starts",
        "launch startup open last repository welcome",
    ),
    (
        Section::Agents,
        "Which AI agent to ask",
        "claude codex gemini opencode grok commit message explain artificial intelligence",
    ),
    (
        Section::General,
        "Recent repositories",
        "forget clear history list",
    ),
    (
        Section::Appearance,
        "Theme",
        "dark light colours colors mode system",
    ),
    (
        Section::Appearance,
        "Interface text size",
        "font bigger smaller zoom",
    ),
    (
        Section::Appearance,
        "Code size in diffs",
        "font monospace bigger smaller",
    ),
    (
        Section::Appearance,
        "Compact rows in lists",
        "density spacing tight",
    ),
    (
        Section::Notifications,
        "Notify on a new review request",
        "reviewer alert assigned",
    ),
    (
        Section::Notifications,
        "How often to look for new requests",
        "interval minutes poll check",
    ),
    (Section::Notifications, "Send a test notification", "try"),
    (
        Section::Keyboard,
        "Keyboard shortcuts",
        "keys hotkeys bindings",
    ),
    (
        Section::Accounts,
        "GitHub account",
        "sign in login gh install token",
    ),
    (
        Section::Accounts,
        "GitLab account",
        "sign in login glab install token",
    ),
    (
        Section::Accounts,
        "Add a server",
        "host company self-managed enterprise self-hosted domain",
    ),
    (Section::Git, "Your name", "user author identity commit"),
    (
        Section::Git,
        "Your email",
        "user author identity commit address",
    ),
    (Section::Git, "Default branch name", "main master init"),
    (
        Section::Git,
        "How Pull combines changes",
        "merge rebase fast-forward",
    ),
    (Section::Git, "Git version", "installed path"),
    (
        Section::Syntax,
        "Colour code by its syntax",
        "highlighting color",
    ),
    (Section::Syntax, "Tab width", "spaces indent"),
    (
        Section::Syntax,
        "Leave out whitespace-only changes",
        "hide spacing ignore diff",
    ),
    (
        Section::Editor,
        "External editor",
        "open code vscode cursor zed sublime xcode",
    ),
    (
        Section::Terminal,
        "Terminal app",
        "shell iterm warp ghostty command line",
    ),
    (
        Section::Sync,
        "Sync now",
        "account github private repository machines",
    ),
    (
        Section::Sync,
        "Turn sync on",
        "account github private repository machines",
    ),
    (
        Section::Updates,
        "Check for updates",
        "version release download new",
    ),
    (
        Section::Updates,
        "Check when the app starts",
        "automatic update launch",
    ),
    (Section::About, "Version and licence", "mit about"),
    (
        Section::About,
        "Settings folder",
        "finder files config where",
    ),
    (Section::About, "Report a problem", "issue bug feedback"),
];

/// The settings that match `query`: every word typed must appear in the
/// setting's name, its other words, or its section's title.
fn find(query: &str) -> Vec<(Section, &'static str)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    INDEX
        .iter()
        .filter(|(section, label, more)| {
            let text = format!("{} {label} {more}", section.title()).to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .map(|(section, label, _)| (*section, *label))
        .collect()
}

/// One change to the user's Git configuration, run off the interface thread.
type GitChange = Box<dyn FnOnce(&GitConfig) -> mergeline_git::GitResult<()> + Send>;

/// What the Git page shows, read from the user's configuration.
#[derive(Clone, PartialEq)]
struct GitValues {
    version: String,
    path: String,
    name: String,
    email: String,
    branch: String,
    pull: PullMode,
}

fn read_git() -> GitValues {
    let config = GitConfig::global();
    let get = |key: &str| config.get(key).unwrap_or_default();
    GitValues {
        version: mergeline_git::config::version().unwrap_or_default(),
        path: setup::find_tool("git").map_or_else(String::new, |p| p.display().to_string()),
        name: get("user.name"),
        email: get("user.email"),
        branch: get("init.defaultBranch"),
        pull: config.pull_mode(),
    }
}

/// The Git page: your identity and a few defaults, kept in Git's own
/// configuration so the command line sees the same values.
#[component]
fn GitSection() -> Element {
    let mut values = use_signal(|| None::<GitValues>);
    let mut problem = use_signal(|| None::<String>);
    use_future(move || async move {
        if let Ok(read) = tokio::task::spawn_blocking(read_git).await {
            values.set(Some(read));
        }
    });
    // Writes one value, then reads everything back so the page shows what Git holds.
    let save = move |change: GitChange| async move {
        let result = tokio::task::spawn_blocking(move || {
            let outcome = change(&GitConfig::global());
            (outcome, read_git())
        })
        .await;
        if let Ok((outcome, read)) = result {
            problem.set(
                outcome
                    .err()
                    .map(|err| format!("Git did not save that. {err}")),
            );
            values.set(Some(read));
        }
    };
    let Some(git) = values.read().clone() else {
        return rsx! {
            p { class: "hint", "Reading your Git configuration…" }
        };
    };
    let field = move |label: &'static str,
                      key: &'static str,
                      testid: &'static str,
                      value: String,
                      hint: &'static str| {
        rsx! {
            label { class: "field",
                "{label}"
                input {
                    r#type: "text",
                    "data-testid": testid,
                    spellcheck: "false",
                    value: "{value}",
                    onchange: move |e| {
                        let text = e.value();
                        spawn(save(Box::new(move |config| config.set(key, &text))));
                    },
                }
                if !hint.is_empty() {
                    span { class: "hint", "{hint}" }
                }
            }
        }
    };
    rsx! {
        p { class: "account", "data-testid": "git-version",
            if git.version.is_empty() { "Git was not found." } else { "Git {git.version} at {git.path}" }
        }
        p { class: "hint", "These are Git's own settings for your account on this computer. Git on the command line uses the same values." }
        {field("Your name", "user.name", "git-name", git.name.clone(), "")}
        {field("Your email", "user.email", "git-email", git.email.clone(), "Both are recorded in every commit you make.")}
        {field("Default branch name", "init.defaultBranch", "git-branch", git.branch.clone(), "For repositories you create. Empty leaves Git's own default.")}
        label { class: "field",
            "Pull combines changes by"
            select {
                "data-testid": "git-pull",
                onchange: move |e| {
                    let mode = PullMode::from_id(&e.value());
                    spawn(save(Box::new(move |config| config.set_pull_mode(mode))));
                },
                option { value: "", selected: git.pull == PullMode::NotSet, "Git's default" }
                option { value: "merge", selected: git.pull == PullMode::Merge, "Merging" }
                option { value: "rebase", selected: git.pull == PullMode::Rebase, "Rebasing your commits on top" }
                option { value: "ff-only", selected: git.pull == PullMode::FastForwardOnly, "Fast-forward only, refusing if they diverged" }
            }
        }
        if let Some(text) = problem.read().as_ref() {
            p { class: "account error", "data-testid": "git-problem", "{text}" }
        }
    }
}

/// The accounts listed in Settings: every configured one, plus Bitbucket
/// whether or not it is configured, since pasting a token is the only way
/// in and the row is where that happens.
fn account_rows(reviews: &ReviewState) -> Vec<mergeline_forge::Account> {
    let mut accounts = reviews.all_accounts();
    let bitbucket = mergeline_forge::Account {
        kind: ForgeKind::Bitbucket,
        host: mergeline_forge::BITBUCKET_HOST.to_string(),
    };
    if !accounts.contains(&bitbucket) {
        accounts.push(bitbucket);
    }
    accounts
}

fn find_tools() -> Vec<ToolStatus> {
    vec![
        setup::tool_status(ForgeKind::GitHub),
        setup::tool_status(ForgeKind::GitLab),
        setup::tool_status(ForgeKind::Bitbucket),
    ]
}

/// A form to add another host: a company's GitLab, or GitHub Enterprise.
#[component]
fn AddHost(on_added: EventHandler<()>) -> Element {
    let reviews = use_context::<ReviewState>();
    let mut kind = use_signal(|| ForgeKind::GitLab);
    let mut host = use_signal(String::new);
    let mut problem = use_signal(|| None::<String>);
    rsx! {
        form {
            class: "add-host",
            onsubmit: move |e| {
                e.prevent_default();
                let typed = host.peek().clone();
                match reviews.add_host(*kind.peek(), &typed) {
                    Ok(()) => {
                        host.set(String::new());
                        problem.set(None);
                        on_added.call(());
                    }
                    Err(why) => problem.set(Some(why)),
                }
            },
            label { class: "settings-row",
                "Add a server"
                select {
                    "data-testid": "host-kind",
                    aria_label: "Kind of server",
                    onchange: move |e| kind.set(if e.value() == "github" { ForgeKind::GitHub } else { ForgeKind::GitLab }),
                    option { value: "gitlab", selected: *kind.read() == ForgeKind::GitLab, "GitLab (self-managed)" }
                    option { value: "github", selected: *kind.read() == ForgeKind::GitHub, "GitHub Enterprise" }
                }
                input {
                    r#type: "text",
                    "data-testid": "host-name",
                    aria_label: "Server address",
                    placeholder: "gitlab.example.com",
                    spellcheck: "false",
                    value: "{host}",
                    oninput: move |e| host.set(e.value()),
                }
                button { class: "action", r#type: "submit", "data-testid": "host-add", "Add" }
            }
            if let Some(text) = problem.read().as_ref() {
                p { class: "account error", "data-testid": "host-problem", "{text}" }
            }
            p { class: "hint",
                "For a company's own GitLab or GitHub Enterprise server. After adding it, press \"Sign in…\" on its row."
            }
        }
    }
}

/// How far along one forge's setup is, in the order the user goes through it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// The forge's tool is not installed; Homebrew is there to install it.
    InstallWithHomebrew,
    /// Neither the tool nor Homebrew is installed.
    InstallByHand,
    /// The tool is installed but holds no sign-in, or the forge refused it.
    SignIn(String),
    /// The forge has no tool; a pasted token is the way in. The string is
    /// what went wrong with the last one, if anything did.
    PasteToken(String),
    /// The forge has not been asked yet.
    Unknown,
    SignedIn(String),
}

fn step(tool: &ToolStatus, outcome: Option<&Result<(String, usize), String>>) -> Step {
    // A working sign-in is a working sign-in, however it was found.
    if let Some(Ok((viewer, _))) = outcome {
        return Step::SignedIn(viewer.clone());
    }
    // A forge without a tool (Bitbucket) is reached only by pasting a token.
    if setup::tool_name(tool.kind).is_none() {
        return match outcome {
            Some(Err(problem)) => Step::PasteToken(problem.clone()),
            _ => Step::PasteToken(String::new()),
        };
    }
    match (&tool.tool, &tool.homebrew, outcome) {
        (None, Some(_), _) => Step::InstallWithHomebrew,
        (None, None, _) => Step::InstallByHand,
        (Some(_), _, Some(Err(problem))) => Step::SignIn(problem.clone()),
        (Some(_), _, _) => Step::Unknown,
    }
}

/// Where a token for one forge is made, for the public hosts.
fn token_page(kind: ForgeKind, host: &str) -> Option<&'static str> {
    match (kind, host) {
        (ForgeKind::GitHub, "github.com") => Some("https://github.com/settings/tokens"),
        (ForgeKind::GitLab, "gitlab.com") => {
            Some("https://gitlab.com/-/user_settings/personal_access_tokens")
        }
        (ForgeKind::Bitbucket, "bitbucket.org") => {
            Some("https://id.atlassian.com/manage-profile/security/api-tokens")
        }
        _ => None,
    }
}

/// The paste-a-token form. Bitbucket needs a user name or email with its
/// token; the others take the token alone.
#[component]
fn PasteToken(kind: ForgeKind, host: String, on_saved: EventHandler<()>) -> Element {
    let mut open = use_signal(|| false);
    let mut user = use_signal(String::new);
    let mut token = use_signal(String::new);
    let mut problem = use_signal(|| None::<String>);
    let needs_user = kind == ForgeKind::Bitbucket;

    if !open() {
        // Where pasting is the only way in (Bitbucket) it is the row's main
        // action; beside a Sign in button it stays quiet.
        let class = if mergeline_forge::setup::tool_name(kind).is_none() {
            "action"
        } else {
            "action quiet"
        };
        return rsx! {
            button {
                class,
                "data-testid": "paste-open",
                onclick: move |_| open.set(true),
                "Paste an API token…"
            }
        };
    }
    rsx! {
        div { class: "paste-token", "data-testid": "paste-form",
            if needs_user {
                input {
                    class: "text",
                    "data-testid": "paste-user",
                    placeholder: "User name or email",
                    aria_label: "User name or email",
                    value: "{user}",
                    oninput: move |e| user.set(e.value()),
                }
            }
            input {
                class: "text",
                "data-testid": "paste-token",
                r#type: "password",
                placeholder: "API token",
                aria_label: "API token",
                value: "{token}",
                oninput: move |e| token.set(e.value()),
            }
            button {
                class: "action",
                "data-testid": "paste-save",
                disabled: token.read().trim().is_empty() || (needs_user && user.read().trim().is_empty()),
                onclick: move |_| {
                    let account = mergeline_forge::Account {
                        kind,
                        host: host.clone(),
                    };
                    let user = user.read().trim().to_string();
                    let user = needs_user.then_some(user.as_str());
                    match mergeline_forge::token::store(&account, user, token.read().trim()) {
                        Ok(()) => {
                            problem.set(None);
                            open.set(false);
                            on_saved.call(());
                        }
                        Err(why) => problem.set(Some(why)),
                    }
                },
                "Save"
            }
            button {
                class: "action quiet",
                "data-testid": "paste-cancel",
                onclick: move |_| open.set(false),
                "Cancel"
            }
            if let Some(page) = token_page(kind, &host) {
                button {
                    class: "action quiet",
                    "data-testid": "token-page",
                    onclick: move |_| platform::open_url(page),
                    "Make a token"
                }
            }
            if let Some(text) = problem.read().as_ref() {
                p { class: "account error", "{text}" }
            }
        }
    }
}

/// One forge in Settings: where its setup stands and the button for the next step.
#[component]
fn AccountRow(tool: ToolStatus, host: String, on_changed: EventHandler<()>) -> Element {
    let reviews = use_context::<ReviewState>();
    let mut installing = use_signal(|| false);
    let mut problem = use_signal(|| None::<String>);
    let kind = tool.kind;
    let name = setup::tool_name(kind).unwrap_or("");
    let account = mergeline_forge::Account {
        kind,
        host: host.clone(),
    };
    // A token saved in the keychain that macOS will not hand over without
    // asking. Read quietly, once: the question is asked only on a click.
    let mut locked = use_signal({
        let account = account.clone();
        move || mergeline_forge::token::locked(&account)
    });
    // The public hosts are always listed; one the user added can go.
    let added = !matches!(host.as_str(), "github.com" | "gitlab.com" | "bitbucket.org");
    let outcome = reviews
        .accounts
        .read()
        .iter()
        .find(|status| status.account == account)
        .map(|status| status.outcome.clone());
    let step = step(&tool, outcome.as_ref());
    let state_name = match &step {
        Step::InstallWithHomebrew | Step::InstallByHand => "not-installed",
        Step::SignIn(_) | Step::PasteToken(_) => "signed-out",
        Step::Unknown => "unknown",
        Step::SignedIn(_) => "signed-in",
    };

    rsx! {
        div { class: "account-row", "data-testid": "account-row", "data-kind": "{kind.name()}", "data-host": "{host}", "data-state": state_name,
            div { class: "account-text",
                p { class: "account-name",
                    b { "{kind.name()}" }
                    if added {
                        span { class: "account-host", " · {host}" }
                    }
                }
                p { class: "account-state",
                    match &step {
                        Step::SignedIn(viewer) => rsx! {
                            span { class: "approved-text", "Signed in as {viewer}" }
                        },
                        Step::Unknown => rsx! {
                            span { "Checking…" }
                        },
                        Step::SignIn(_) => rsx! {
                            span { "The {name} tool is installed, but not signed in." }
                        },
                        Step::InstallWithHomebrew | Step::InstallByHand => rsx! {
                            span { "The {name} tool is not installed." }
                        },
                        Step::PasteToken(problem) => rsx! {
                            if problem.is_empty() {
                                span { "Not signed in." }
                            } else {
                                span { "Not signed in. {problem}" }
                            }
                        },
                    }
                }
                if let Some(text) = problem.read().as_ref() {
                    p { class: "account error", "{text}" }
                }
            }
            match step {
                Step::InstallWithHomebrew => rsx! {
                    button {
                        class: "action",
                        "data-testid": "install-tool",
                        disabled: installing(),
                        onclick: move |_| async move {
                            installing.set(true);
                            problem.set(None);
                            let result = tokio::task::spawn_blocking(move || setup::install_with_homebrew(kind)).await;
                            installing.set(false);
                            match result {
                                Ok(Ok(())) => on_changed.call(()),
                                Ok(Err(why)) => problem.set(Some(why)),
                                Err(_) => problem.set(Some("The installation stopped unexpectedly.".to_string())),
                            }
                        },
                        if installing() { "Installing {name}…" } else { "Install {name} with Homebrew" }
                    }
                },
                Step::InstallByHand => rsx! {
                    button {
                        class: "action",
                        "data-testid": "install-page",
                        onclick: move |_| platform::open_url(setup::install_page(kind)),
                        "How to install {name}"
                    }
                },
                Step::SignIn(_) => rsx! {
                    button {
                        class: "action",
                        "data-testid": "sign-in",
                        onclick: {
                            let path = tool.tool.clone();
                            let host = host.clone();
                            move |_| {
                                let Some(path) = path.as_ref() else { return };
                                let script = setup::sign_in_script(kind, path, &host);
                                match platform::run_in_terminal(&format!("sign-in-{name}"), &script) {
                                    Ok(()) => problem.set(Some(
                                        "Finish signing in in the terminal window, then press Check accounts."
                                            .to_string(),
                                    )),
                                    Err(err) => problem.set(Some(format!("Terminal could not be opened: {err}."))),
                                }
                            }
                        },
                        "Sign in…"
                    }
                },
                Step::PasteToken(_) => rsx! {},
                Step::Unknown | Step::SignedIn(_) => rsx! {},
            }
            if locked() && !matches!(step, Step::SignedIn(_)) {
                p { class: "hint", "data-testid": "token-locked",
                    "A token is saved in the keychain. macOS asks your permission before the app reads it, which it does only when you press the button."
                }
                button {
                    class: "action",
                    "data-testid": "token-unlock",
                    onclick: {
                        let account = account.clone();
                        move |_| {
                            let account = account.clone();
                            async move {
                                problem.set(None);
                                match tokio::task::spawn_blocking(move || mergeline_forge::token::unlock(&account)).await {
                                    Ok(Ok(())) => {
                                        locked.set(false);
                                        on_changed.call(());
                                    }
                                    Ok(Err(why)) => problem.set(Some(why)),
                                    Err(_) => problem.set(Some("The saved token could not be read.".to_string())),
                                }
                            }
                        }
                    },
                    "Use the saved token"
                }
            }
            if !matches!(step, Step::SignedIn(_) | Step::Unknown) {
                PasteToken {
                    kind,
                    host: host.clone(),
                    on_saved: move |_| on_changed.call(()),
                }
            }
            if added {
                button {
                    class: "mini danger",
                    "data-testid": "remove-host",
                    aria_label: "Remove {host}",
                    onclick: move |_| reviews.remove_host(&account),
                    "Remove"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn search_matches_names_other_words_and_section_titles() {
        let labels = |query: &str| -> Vec<&str> {
            find(query).into_iter().map(|(_, label)| label).collect()
        };
        assert!(find("").is_empty() && find("   ").is_empty());
        assert_eq!(labels("theme"), ["Theme"]);
        assert_eq!(
            labels("DARK"),
            ["Theme"],
            "by another word, whatever the case"
        );
        assert_eq!(labels("rebase"), ["How Pull combines changes"]);
        assert_eq!(labels("git email"), ["Your email"], "every word must match");
        assert_eq!(
            find("syntax").len(),
            3,
            "a section's title finds all of its settings"
        );
        assert!(labels("no such setting zz").is_empty());
    }

    #[test]
    fn every_section_with_settings_can_be_found() {
        for section in Section::ALL {
            assert!(
                INDEX.iter().any(|(found, _, _)| *found == section),
                "{}",
                section.title()
            );
        }
    }

    #[test]
    fn the_next_step_follows_what_is_installed_and_signed_in() {
        let tool = |tool: bool, brew: bool| ToolStatus {
            kind: ForgeKind::GitHub,
            tool: tool.then(|| PathBuf::from("/bin/gh")),
            homebrew: brew.then(|| PathBuf::from("/bin/brew")),
        };
        let signed_in = Ok(("ada".to_string(), 3));
        let refused = Err("Not signed in".to_string());
        assert_eq!(step(&tool(false, true), None), Step::InstallWithHomebrew);
        assert_eq!(
            step(&tool(false, true), Some(&refused)),
            Step::InstallWithHomebrew
        );
        assert_eq!(
            step(&tool(false, false), Some(&refused)),
            Step::InstallByHand
        );
        assert_eq!(step(&tool(true, false), None), Step::Unknown);
        assert_eq!(
            step(&tool(true, true), Some(&refused)),
            Step::SignIn("Not signed in".to_string())
        );
        assert_eq!(
            step(&tool(true, true), Some(&signed_in)),
            Step::SignedIn("ada".to_string())
        );
        assert_eq!(
            step(&tool(false, false), Some(&signed_in)),
            Step::SignedIn("ada".to_string()),
            "a token from the environment needs no tool"
        );
    }
}
