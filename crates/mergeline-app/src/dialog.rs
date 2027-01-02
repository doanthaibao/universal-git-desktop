//! The yes-or-no dialog shown before anything that cannot be undone, or
//! that does more than was clicked.

use dioxus::prelude::*;
use mergeline_git::{IgnoreScope, ignore_rules};

use crate::state::AppState;

#[component]
pub fn ConfirmDialog() -> Element {
    let state = use_context::<AppState>();
    let Some(confirm) = state.confirm.read().clone() else {
        return rsx! {};
    };
    rsx! {
        div { class: "backdrop", onclick: move |_| state.cancel_confirm(),
            div {
                class: "dialog",
                role: "alertdialog",
                aria_modal: "true",
                aria_labelledby: "confirm-title",
                aria_describedby: "confirm-body",
                "data-testid": "confirm",
                onclick: move |e| e.stop_propagation(),
                h2 { id: "confirm-title", "{confirm.title}" }
                p { id: "confirm-body", "{confirm.body}" }
                div { class: "dialog-actions",
                    // Focus starts on the safe choice.
                    button {
                        class: "action",
                        "data-testid": "confirm-cancel",
                        onmounted: move |e| async move {
                            let _ = e.set_focus(true).await;
                        },
                        onclick: move |_| state.cancel_confirm(),
                        "Cancel"
                    }
                    button {
                        class: if confirm.pending.destroys() { "action danger" } else { "action primary" },
                        "data-testid": "confirm-yes",
                        onclick: move |_| async move { state.confirm_yes().await },
                        {confirm.action_label}
                    }
                }
            }
        }
    }
}

/// The ways to ignore one changed file. Each button shows the line it adds.
#[component]
pub fn IgnoreDialog() -> Element {
    let state = use_context::<AppState>();
    let Some(entry) = state.ignoring.read().clone() else {
        return rsx! {};
    };
    let untracked = entry.untracked;
    rsx! {
        div { class: "backdrop", onclick: move |_| state.cancel_ignore(),
            div {
                class: "dialog",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "ignore-title",
                aria_describedby: "ignore-body",
                "data-testid": "ignore",
                onclick: move |e| e.stop_propagation(),
                h2 { id: "ignore-title", "Ignore {entry.path}?" }
                p { id: "ignore-body",
                    if entry.untracked {
                        "Git stops listing what you pick. The rule goes into .gitignore, where you can remove it again. Files Git already tracks are not affected."
                    } else {
                        "Git tracks this file, so ignoring it also stops tracking it. The file stays on your disk, but the next commit removes it from the repository, and from other people's copies when they pull."
                    }
                }
                div { class: "ignore-rules",
                    for (index, rule) in ignore_rules(&entry).into_iter().enumerate() {
                        button {
                            key: "{rule.pattern}",
                            class: "action ignore-rule",
                            "data-testid": "ignore-rule",
                            "data-pattern": "{rule.pattern}",
                            // A rule is easily removed again, so the keyboard starts
                            // on the first; no longer tracking a file is not.
                            onmounted: move |e| async move {
                                if index == 0 && untracked {
                                    let _ = e.set_focus(true).await;
                                }
                            },
                            onclick: {
                                let rule = rule.clone();
                                move |_| {
                                    let rule = rule.clone();
                                    async move { state.ignore(rule).await }
                                }
                            },
                            span {
                                match &rule.scope {
                                    IgnoreScope::File if !entry.untracked => "Stop tracking and ignore".to_string(),
                                    IgnoreScope::File if entry.path.ends_with('/') => "Only this folder".to_string(),
                                    IgnoreScope::File => "Only this file".to_string(),
                                    IgnoreScope::Folder(folder) => format!("Everything in {folder}/"),
                                    IgnoreScope::Extension(extension) => format!("All .{extension} files"),
                                }
                            }
                            code { "{rule.pattern}" }
                        }
                    }
                }
                div { class: "dialog-actions",
                    button {
                        class: "action",
                        "data-testid": "ignore-cancel",
                        onmounted: move |e| async move {
                            if !untracked {
                                let _ = e.set_focus(true).await;
                            }
                        },
                        onclick: move |_| state.cancel_ignore(),
                        "Cancel"
                    }
                }
            }
        }
    }
}

#[component]
pub fn ExplanationDialog() -> Element {
    let agents = use_context::<crate::agent_state::AgentState>();
    let Some((title, text)) = agents.explanation.read().clone() else {
        return rsx! {};
    };
    let busy = agents.busy.read().is_some();
    rsx! {
        div { class: "backdrop", onclick: move |_| agents.close_explanation(),
            div {
                class: "dialog wide",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "explanation-title",
                "data-testid": "explanation",
                onclick: move |e| e.stop_propagation(),
                h2 { id: "explanation-title", "{title}" }
                if text.is_empty() && busy {
                    p { class: "hint", "Thinking…" }
                } else {
                    p { class: "explanation-text", "data-testid": "explanation-text", "{text}" }
                }
                div { class: "dialog-actions",
                    button {
                        class: "action",
                        "data-testid": "explanation-close",
                        onmounted: move |e| async move {
                            let _ = e.set_focus(true).await;
                        },
                        onclick: move |_| agents.close_explanation(),
                        "Close"
                    }
                }
            }
        }
    }
}
