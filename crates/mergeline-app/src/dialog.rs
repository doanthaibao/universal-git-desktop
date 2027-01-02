//! The yes-or-no dialog shown before anything that cannot be undone, or
//! that does more than was clicked.

use dioxus::prelude::*;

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
