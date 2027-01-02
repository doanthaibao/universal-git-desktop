//! The Stashes tab: changes that were set aside, and bringing them back.

use std::time::{SystemTime, UNIX_EPOCH};

use dioxus::prelude::*;
use mergeline_view::time::ago;

use crate::diff_view::DiffView;
use crate::state::AppState;

// Making and restoring a stash run from the app's root: restoring leaves this
// tab, and a task dies with the component that began it.

#[component]
pub fn StashesTab() -> Element {
    let state = use_context::<AppState>();
    let stashes = state.stashes.read().clone();
    let selected = state.selected_stash.read().clone();
    let working = *state.stashing.read();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let oids: Vec<String> = stashes.iter().map(|s| s.oid.clone()).collect();
    let current = stashes
        .iter()
        .find(|s| Some(&s.oid) == selected.as_ref())
        .cloned();
    let diff = state.stash_diff.read().clone();

    rsx! {
        div { class: "history",
            div { class: "sidebar stash-side",
                StashForm {}
                div {
                    class: "stash-list",
                    tabindex: "0",
                    role: "listbox",
                    aria_label: "Stashes",
                    "data-testid": "stash-list",
                    onkeydown: move |e| {
                        let step: isize = match e.key() {
                            Key::ArrowDown => 1,
                            Key::ArrowUp => -1,
                            _ => return,
                        };
                        e.prevent_default();
                        let position = state
                            .selected_stash
                            .peek()
                            .as_ref()
                            .and_then(|oid| oids.iter().position(|other| other == oid));
                        let target = match position {
                            Some(index) => index.checked_add_signed(step),
                            None => Some(0),
                        };
                        if let Some(oid) = target.and_then(|index| oids.get(index)) {
                            spawn(state.select_stash(oid.clone()));
                        }
                    },
                    if stashes.is_empty() {
                        p { class: "hint", "No stashes. A stash sets your uncommitted changes aside, so you can switch to something else and bring them back later." }
                    }
                    for stash in stashes {
                        div {
                            key: "{stash.oid}",
                            class: if Some(&stash.oid) == selected.as_ref() { "commit selected" } else { "commit" },
                            role: "option",
                            aria_selected: "{Some(&stash.oid) == selected.as_ref()}",
                            "data-testid": "stash-row",
                            onclick: {
                                let oid = stash.oid.clone();
                                move |_| {
                                    let oid = oid.clone();
                                    async move { state.select_stash(oid).await }
                                }
                            },
                            div { class: "commit-subject", "{stash.title()}" }
                            div { class: "commit-meta",
                                if let (Some(_), Some(branch)) = (&stash.message, &stash.branch) {
                                    "on {branch} · "
                                }
                                {ago(now, stash.time)}
                            }
                        }
                    }
                }
            }
            section { class: "diff-pane", aria_label: "Stash details",
                if let Some(stash) = current {
                    header { class: "commit-head",
                        h2 { "{stash.title()}" }
                        div { class: "stash-actions",
                            button {
                                class: "action primary",
                                "data-testid": "stash-restore",
                                disabled: working,
                                title: "Bring these changes back and remove the stash",
                                onclick: {
                                    let oid = stash.oid.clone();
                                    move |_| {
                                        dioxus::core::spawn_forever(state.restore_stash(oid.clone(), false));
                                    }
                                },
                                "Restore"
                            }
                            button {
                                class: "action",
                                "data-testid": "stash-apply",
                                disabled: working,
                                title: "Bring these changes back and leave the stash in the list",
                                onclick: {
                                    let oid = stash.oid.clone();
                                    move |_| {
                                        dioxus::core::spawn_forever(state.restore_stash(oid.clone(), true));
                                    }
                                },
                                "Restore and keep"
                            }
                            button {
                                class: "action danger-text",
                                "data-testid": "stash-delete",
                                disabled: working,
                                title: "Delete this stash and the changes in it; asks first",
                                onclick: {
                                    let stash = stash.clone();
                                    move |_| state.ask_drop_stash(&stash)
                                },
                                "Delete…"
                            }
                        }
                    }
                    match diff {
                        Some(diff) if !diff.model.rows.is_empty() => rsx! {
                            // Keyed, so each stash's diff starts at the top.
                            for view in [stash.oid.clone()] {
                                DiffView { key: "{view}", model: diff.model.clone() }
                            }
                        },
                        Some(_) => rsx! {
                            p { class: "empty", "This stash has no text changes to show." }
                        },
                        None => rsx! {
                            p { class: "empty", "Loading…" }
                        },
                    }
                } else {
                    p { class: "empty", "Select a stash to see what is in it." }
                }
            }
        }
    }
}

/// Names and makes a stash of everything that is not committed.
#[component]
fn StashForm() -> Element {
    let mut state = use_context::<AppState>();
    let message = state.stash_message.read().clone();
    let changes = state.status.read().entries.len();
    let working = *state.stashing.read();
    rsx! {
        form {
            class: "stash-form",
            onsubmit: move |e| {
                e.prevent_default();
                dioxus::core::spawn_forever(state.stash());
            },
            input {
                r#type: "text",
                "data-testid": "stash-message",
                aria_label: "Name for the stash, optional",
                placeholder: "Name (optional)",
                value: "{message}",
                oninput: move |e| state.stash_message.set(e.value()),
            }
            button {
                class: "action",
                r#type: "submit",
                "data-testid": "stash-changes",
                disabled: changes == 0 || working,
                title: "Set every uncommitted change aside, staged or not, new files too",
                "Stash changes"
            }
        }
    }
}
