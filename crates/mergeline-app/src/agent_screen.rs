//! The agent chat: a conversation with the AI agent in the open repository.
//! Answers stream in as markdown, tool calls show as quiet activity lines,
//! and when the agent wants to do something the user answers right where
//! the question appears.

use dioxus::prelude::*;

use crate::agent_state::{AgentState, ChatItem};
use crate::state::AppState;

#[component]
pub fn AgentScreen() -> Element {
    let state = use_context::<AppState>();
    let agents = use_context::<AgentState>();
    let items = agents.items.read().clone();
    let streaming = *agents.streaming.read();
    let ready = agents.any_ready();
    let setups = agents.setups.read().clone();
    let chosen = state.prefs.read().agent as usize;
    let agent_name = setups
        .get(chosen)
        .filter(|setup| setup.command.is_some())
        .or_else(|| setups.iter().find(|setup| setup.command.is_some()))
        .map(|setup| setup.kind.name())
        .unwrap_or("the agent");

    rsx! {
        div { class: "agent-screen", "data-testid": "agent-screen",
            header { class: "agent-head",
                div { class: "agent-title",
                    h1 { "Agent" }
                    span { class: "agent-with", "with {agent_name}" }
                    div { class: "spacer" }
                    button {
                        class: "mini",
                        "data-testid": "new-conversation",
                        disabled: items.is_empty(),
                        title: "End this conversation and start over",
                        onclick: move |_| agents.new_conversation(),
                        "New conversation"
                    }
                }
                RepoPicker {}
            }
            if items.is_empty() {
                div { class: "agent-empty",
                    if ready {
                        p { class: "agent-lead", "Ask {agent_name} anything about this repository." }
                        p { class: "hint",
                            "Answers stream in here. When the agent wants to run a command or change a file, it asks first and you decide."
                        }
                        div { class: "agent-seeds",
                            for (seed, prompt) in SEEDS {
                                button {
                                    class: "action",
                                    "data-testid": "agent-seed",
                                    onclick: {
                                        let prompt = prompt.to_string();
                                        move |_| agents.ask(state, prompt.clone())
                                    },
                                    "{seed}"
                                }
                            }
                        }
                    } else {
                        p { class: "agent-lead", "No AI agent is set up yet." }
                        p { class: "hint",
                            "Settings, under AI agents, shows what your machine offers and how to get one."
                        }
                    }
                }
            } else {
                div { class: "agent-items", "data-testid": "agent-items",
                    for (index, item) in items.iter().enumerate() {
                        ChatRow { key: "{index}", item: item.clone() }
                    }
                    if streaming {
                        p { class: "agent-thinking", "…" }
                    }
                }
            }
            footer { class: "agent-input",
                AgentInput { streaming }
            }
        }
    }
}

/// The seeds an empty conversation offers: real prompts, sent as-is.
const SEEDS: &[(&str, &str)] = &[
    (
        "Summarize my changes",
        "Look at the uncommitted changes in this repository with git and summarize them in a few sentences.",
    ),
    (
        "Suggest a commit message",
        "Look at the staged changes in this repository with git and suggest a commit message for them.",
    ),
];

#[component]
fn AgentInput(streaming: bool) -> Element {
    let state = use_context::<AppState>();
    let agents = use_context::<AgentState>();
    let mut draft = use_signal(String::new);
    let mut send = move || {
        let text = draft.peek().clone();
        if !text.trim().is_empty() {
            draft.set(String::new());
            agents.ask(state, text);
        }
    };
    rsx! {
        textarea {
            rows: "2",
            "data-testid": "agent-input",
            placeholder: "Ask the agent…",
            value: "{draft}",
            oninput: move |e| draft.set(e.value()),
            onkeydown: move |e| {
                if e.key() == Key::Enter && !e.modifiers().shift() {
                    e.prevent_default();
                    send();
                }
            },
        }
        button {
            class: "action primary",
            "data-testid": "agent-send",
            disabled: draft.read().trim().is_empty(),
            onclick: move |_| send(),
            if streaming { "Queue" } else { "Send" }
        }
    }
}

#[component]
fn ChatRow(item: ChatItem) -> Element {
    let agents = use_context::<AgentState>();
    match item {
        ChatItem::User(text) => rsx! {
            div { class: "chat-row user", "data-testid": "chat-user", "{text}" }
        },
        ChatItem::Agent(text) => {
            let html = use_memo(use_reactive!(|text| mergeline_view::markdown::to_html(
                &text
            )));
            rsx! {
                div { class: "chat-row agent", "data-testid": "chat-agent",
                    div { class: "prose md", dangerous_inner_html: "{html}" }
                }
            }
        }
        ChatItem::Tool { title, status, .. } => rsx! {
            div { class: "chat-row tool", "data-testid": "chat-tool",
                span { class: "tool-status {status}" }
                span { class: "tool-title", "{title}" }
                if !status.is_empty() {
                    span { class: "tool-state", "{status}" }
                }
            }
        },
        ChatItem::Permission {
            id,
            title,
            options,
            answered,
        } => rsx! {
            div { class: "chat-row permission", "data-testid": "chat-permission",
                p { class: "permission-title", "The agent asks: {title}" }
                if let Some(choice) = answered {
                    p { class: "permission-answered", "data-testid": "permission-answered", "{choice}" }
                } else {
                    div { class: "permission-actions",
                        for (index, name) in options.clone().into_iter().enumerate() {
                            button {
                                class: "action",
                                "data-testid": "permission-option",
                                onclick: move |_| {
                                    agents.answer_permission(id, Some((index, name.clone())));
                                },
                                "{name}"
                            }
                        }
                        button {
                            class: "action",
                            "data-testid": "permission-refuse",
                            onclick: move |_| agents.answer_permission(id, None),
                            "Refuse"
                        }
                    }
                }
            }
        },
        ChatItem::Error(text) => rsx! {
            div { class: "chat-row error", "data-testid": "chat-error", "{text}" }
        },
    }
}

/// Where the conversation works: the open repository and the recent ones,
/// as a combobox. Changing it starts the conversation over in the new
/// place — the agent's memory cannot move with it.
#[component]
fn RepoPicker() -> Element {
    let state = use_context::<AppState>();
    let agents = use_context::<AgentState>();
    // The open repository first, then the recents it is not among.
    let mut repos: Vec<std::path::PathBuf> = Vec::new();
    if let Some(repo) = state.repo.read().as_ref() {
        repos.push(repo.root().to_path_buf());
    }
    for recent in state.recent.read().iter() {
        if !repos.contains(recent) {
            repos.push(recent.clone());
        }
    }
    if repos.is_empty() {
        return rsx! {};
    }
    let current = agents.chat_dir(state).unwrap_or_else(|| repos[0].clone());
    let label_of = |path: &std::path::PathBuf| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string())
    };
    rsx! {
        label { class: "agent-repo",
            "in"
            select {
                "data-testid": "agent-repo",
                title: "The repository the agent works in. Changing it starts the conversation over.",
                onchange: move |e| {
                    let path = std::path::PathBuf::from(e.value());
                    if path != current {
                        agents.move_to_repo(path);
                    }
                },
                for path in repos {
                    option {
                        value: "{path.display()}",
                        selected: path == current,
                        title: "{path.display()}",
                        "{label_of(&path)}"
                    }
                }
            }
        }
    }
}
