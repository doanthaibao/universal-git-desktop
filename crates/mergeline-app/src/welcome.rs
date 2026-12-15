//! Home: open a repository, or go back to a recent one.

use dioxus::prelude::*;

use crate::icons::{Glyph, Icon};
use crate::state::AppState;
use crate::toolbar::NoticeBar;

#[component]
pub fn Welcome() -> Element {
    let state = use_context::<AppState>();
    let recent = state.recent.read().clone();
    let current = state
        .repo
        .read()
        .as_ref()
        .map(|repo| repo.root().to_path_buf());
    rsx! {
        header { class: "toolbar",
            h1 { class: "screen-title", "Home" }
        }
        main { class: "welcome", "data-testid": "welcome",
            button {
                class: "home-open",
                "data-testid": "open-folder",
                title: "Open a repository (⌘O)",
                // Opening replaces this screen, so the work runs from the root.
                onclick: move |_| {
                    dioxus::core::spawn_forever(state.choose_and_open());
                },
                Icon { glyph: Glyph::Plus }
                "Open a repository…"
            }
            NoticeBar {}
            CloneEntry {}
            TourOffer {}
            section { class: "recent", aria_label: "Recent repositories",
                h2 { "Recent" }
                if recent.is_empty() {
                    p { class: "hint", "Repositories you open are listed here." }
                }
                for path in recent {
                    button {
                        key: "{path.display()}",
                        class: "recent-item",
                        "data-testid": "recent-item",
                        onclick: {
                            let path = path.clone();
                            move |_| {
                                dioxus::core::spawn_forever(state.open(path.clone()));
                            }
                        },
                        Icon { glyph: Glyph::Folder }
                        span { class: "recent-text",
                            span { class: "recent-name",
                                {path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()}
                                if current.as_ref() == Some(&path) {
                                    span { class: "tag quiet", "data-testid": "recent-open", "Open" }
                                }
                            }
                            span { class: "recent-path", "{path.display()}" }
                        }
                    }
                }
            }
        }
    }
}

/// The row that takes you to the Clone screen.
#[component]
fn CloneEntry() -> Element {
    let mut state = use_context::<AppState>();
    rsx! {
        button {
            class: "home-open clone-entry",
            "data-testid": "open-clone",
            title: "Clone a repository from GitHub, GitLab or Bitbucket",
            onclick: move |_| {
                state.clone_open.set(true);
            },
            Icon { glyph: Glyph::Cloud }
            "Clone from a server…"
        }
    }
}

/// Offered once, the first time Home shows: either answer retires it.
#[component]
fn TourOffer() -> Element {
    let state = use_context::<AppState>();
    let reviews = use_context::<crate::review_state::ReviewState>();
    let tour = use_context::<crate::tour::TourState>();
    let prefs = *state.prefs.read();
    if prefs.tour_offered {
        return rsx! {};
    }
    let answered = move || {
        state.set_prefs(crate::platform::Prefs {
            tour_offered: true,
            ..prefs
        });
    };
    rsx! {
        section { class: "tour-offer", "data-testid": "tour-offer", aria_label: "Tour",
            Icon { glyph: Glyph::Sparkle }
            div { class: "tour-offer-text",
                p { b { "New here?" } }
                p { class: "hint", "A two-minute tour shows where everything is, in a demo repository — nothing of yours is touched." }
            }
            button {
                class: "action primary",
                "data-testid": "tour-offer-start",
                onclick: move |_| {
                    answered();
                    dioxus::core::spawn_forever(tour.start(state, reviews, None));
                },
                "Take the tour"
            }
            button {
                class: "action quiet",
                "data-testid": "tour-offer-dismiss",
                onclick: move |_| answered(),
                "Not now"
            }
        }
    }
}
