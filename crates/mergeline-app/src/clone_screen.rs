//! The Clone screen: search every forge you are signed into for one of your
//! repositories, pick it, and copy it to the Mac.

use dioxus::prelude::*;

use crate::clone_state::{CloneState, Hit, PAGE, host_label};
use crate::icons::{Glyph, Icon};
use crate::review_state::ReviewState;
use crate::state::AppState;
use crate::toolbar::NoticeBar;

#[component]
pub fn CloneScreen() -> Element {
    let state = use_context::<AppState>();
    let reviews = use_context::<ReviewState>();
    let mut clone = use_context::<CloneState>();

    // Opening the screen with nothing in the list searches right away, so
    // the first thing seen is the user's own repositories, not an empty page.
    use_future(move || async move {
        if clone.hits.peek().is_empty() && !*clone.searching.peek() {
            clone.search(state, reviews).await;
        }
    });

    let hits = clone.hits.read().clone();
    let searching = *clone.searching.read();
    let progress = clone.progress.read().clone();
    let busy = progress.is_some();
    let shown = *clone.shown.read();
    let selected = *clone.selected.read();
    let filter = clone.filter.read().clone();
    let accounts = clone.signed_in_accounts(reviews);
    let visible: Vec<(usize, Hit)> = hits.iter().take(shown).cloned().enumerate().collect();
    let more = hits.len() > shown;
    let chosen = selected.and_then(|index| hits.get(index).cloned());

    rsx! {
        header { class: "toolbar",
            h1 { class: "screen-title", "Clone from a server" }
        }
        main { class: "clone-screen", "data-testid": "clone-screen",
            div { class: "clone-controls",
                div { class: "clone-field",
                    input {
                        r#type: "text",
                        "data-testid": "clone-search-input",
                        placeholder: "Search your repositories…",
                        aria_label: "Search your repositories",
                        autofocus: true,
                        disabled: busy,
                        value: "{clone.query}",
                            // Typing searches after a short pause; Enter picks
                            // the selection, the arrow keys move it.
                        oninput: move |event| {
                            clone.query.set(event.value());
                            dioxus::core::spawn_forever(clone.search_soon(state, reviews));
                        },
                        onkeydown: move |event| {
                            match event.key() {
                                Key::ArrowDown => {
                                    clone.move_selection(1);
                                    event.prevent_default();
                                }
                                Key::ArrowUp => {
                                    clone.move_selection(-1);
                                    event.prevent_default();
                                }
                                Key::Enter => {
                                    event.prevent_default();
                                    let hits = clone.hits.peek();
                                    let hit = clone
                                        .selected
                                        .peek()
                                        .and_then(|index| hits.get(index).cloned())
                                        .or_else(|| hits.first().cloned());
                                    drop(hits);
                                    if let Some(hit) = hit {
                                        dioxus::core::spawn_forever(clone_a_hit(clone, state, hit));
                                    }
                                }
                                _ => {}
                            }
                        },
                    }
                    if searching {
                        span { class: "clone-spinner", "data-testid": "clone-searching", "Searching…" }
                    }
                }
                select {
                    class: "clone-filter",
                    "data-testid": "clone-filter",
                    aria_label: "Which forge to search",
                    disabled: busy,
                    onchange: move |event| {
                        let account = accounts
                            .iter()
                            .find(|account| account.host == event.value())
                            .cloned();
                        clone.filter.set(account);
                        dioxus::core::spawn_forever(clone.search(state, reviews));
                    },
                    option { value: "", selected: filter.is_none(), "All forges" }
                    for account in accounts.iter() {
                        option {
                            key: "{account.host}",
                            value: "{account.host}",
                            selected: filter.as_ref() == Some(account),
                            "{host_label(account.kind, &account.host)}"
                        }
                    }
                }
            }
            NoticeBar {}
            if let Some(line) = &progress {
                p { class: "hint", "data-testid": "clone-progress", "{line}" }
            }
            if accounts.is_empty() && !searching {
                p { class: "hint", "data-testid": "clone-empty",
                    "Sign in to a forge in Settings to clone your repositories."
                }
            } else if hits.is_empty() && !searching && progress.is_none() {
                p { class: "hint", "data-testid": "clone-no-hits",
                    "No repositories match."
                }
            }
            ul { class: "clone-results",
                for (index, hit) in visible {
                    CloneRow {
                        key: "{hit.account.host}/{hit.repo.full_name}",
                        hit,
                        index,
                        selected: selected == Some(index),
                        busy,
                    }
                }
            }
            if more {
                button {
                    class: "clone-more",
                    "data-testid": "clone-more",
                    onclick: move |_| clone.shown.set(shown + PAGE),
                    "Show more ({hits.len() - shown} further)"
                }
            }
            if let Some(hit) = chosen {
                footer { class: "clone-action", "data-testid": "clone-action",
                    span { class: "clone-action-text",
                        "Clone "
                        strong { "{hit.repo.full_name}" }
                        " from {host_label(hit.account.kind, &hit.account.host)}"
                    }
                    button {
                        class: "action",
                        "data-testid": "clone-button",
                        disabled: busy,
                        onclick: {
                            let hit = hit.clone();
                            move |_| {
                                dioxus::core::spawn_forever(clone_a_hit(clone, state, hit.clone()));
                            }
                        },
                        Icon { glyph: Glyph::Cloud }
                        "Clone"
                    }
                }
            }
        }
    }
}

/// One repository in the results: its name first, what it is about beneath,
/// the way a search engine writes its answers.
#[component]
fn CloneRow(hit: Hit, index: usize, selected: bool, busy: bool) -> Element {
    let mut clone = use_context::<CloneState>();
    rsx! {
        li {
            button {
                class: if selected { "clone-row selected" } else { "clone-row" },
                "data-testid": "clone-row",
                aria_current: if selected { "true" } else { "false" },
                disabled: busy,
                onclick: move |_| clone.selected.set(Some(index)),
                span { class: "clone-row-name",
                    "{hit.repo.full_name}"
                    span { class: "tag quiet", "{host_label(hit.account.kind, &hit.account.host)}" }
                    if hit.repo.private {
                        span { class: "tag quiet", "Private" }
                    }
                }
                if !hit.repo.description.is_empty() {
                    span { class: "clone-row-desc", "{hit.repo.description}" }
                }
            }
        }
    }
}

/// Picks where the clone goes and copies it there.
async fn clone_a_hit(clone: CloneState, state: AppState, hit: Hit) {
    if let Some(parent) = crate::platform::pick_folder_for("Choose where to clone").await {
        clone.clone(state, hit, parent).await;
    }
}
