//! The user guide. One text serves the Help window and `docs/GUIDE.md`; a
//! test keeps the file in step with it.

use dioxus::prelude::*;

use crate::icons::{Glyph, Icon};
use crate::state::AppState;

/// A piece of a guide section.
pub enum Part {
    Text(&'static str),
    /// Things to do, in order.
    Steps(&'static [&'static str]),
    /// Things to know, in no order.
    Points(&'static [&'static str]),
}

pub struct Section {
    pub title: &'static str,
    pub parts: &'static [Part],
}

pub const GUIDE: &[Section] = &[
    Section {
        title: "Getting started",
        parts: &[
            Part::Text(
                "Universal Git Desktop does two jobs in one window: everyday Git work in a repository on your Mac, and reviewing pull and merge requests on GitHub, GitLab and Bitbucket.",
            ),
            Part::Steps(&[
                "Choose File > Open Repository (⌘O) and pick a folder that holds a Git repository. Any folder inside the repository works.",
                "The Changes tab lists what you have edited. Select a file to see its changes.",
                "To review requests, choose View > Reviews (⌘3). The first time, set up your accounts as described in the next section.",
            ]),
            Part::Text(
                "The app remembers the repositories you open and reopens the last one when it starts.",
            ),
            Part::Text(
                "For a guided look around, choose Help > Take the Tour, or press \"Take the tour\" at the top of Help. The app walks itself through its screens with a spotlight on each button and a few words about it, in a demo repository made for the purpose: nothing of yours is touched, and the tour never presses anything. Next and Back, or the arrow keys, move through it; Play walks on by itself; Esc ends it and puts you back where you were. Each chapter of this guide has a \"Show me\" button that plays just its part.",
            ),
            Part::Text("The strip down the left edge takes you everywhere:"),
            Part::Points(&[
                "Home lists the repositories you opened recently and opens another.",
                "Repository shows the one that is open: its changes and history.",
                "Requests lists your pull and merge requests. A number on it counts new requests for your review.",
                "At the bottom: Help, Settings (a dot means an update is available), and your accounts.",
            ]),
            Part::Text(
                "Home can also bring a repository to your Mac in the first place. Once you are signed in to a forge, \"Clone from a server…\" opens a screen that knows the repositories you own or belong to:",
            ),
            Part::Steps(&[
                "The screen lists your repositories as soon as it opens. Type part of a name and the list narrows as you type; the combobox beside the box narrows it to one forge.",
                "Move through the list with the arrow keys or the mouse. The bar at the bottom says what will be cloned; press Enter or Clone and choose where it should live. It is copied into a folder with the repository's name inside the one you choose.",
                "The app opens the clone when it finishes. Your sign-in travels with the copy only for the cloning itself; nothing of it is written into the repository.",
            ]),
        ],
    },
    Section {
        title: "Connecting GitHub, GitLab and Bitbucket",
        parts: &[
            Part::Text(
                "GitHub and GitLab sign in through each forge's own command-line tool: gh for GitHub, glab for GitLab. Your password and token stay with that tool; the app only asks it for permission to act for you. Bitbucket has no such tool, so its token is pasted into the app and kept in the Mac's credential store.",
            ),
            Part::Steps(&[
                "Open Settings (⌘,) and look at Accounts.",
                "If a tool is missing, press \"Install gh with Homebrew\" or \"Install glab with Homebrew\". Without Homebrew, the button opens the tool's install page instead.",
                "Press \"Sign in…\". A Terminal window opens and the tool asks a few questions, then opens your browser to finish.",
                "Back in the app, press \"Check accounts\". The row should read \"Signed in as\" followed by your name.",
            ]),
            Part::Points(&[
                "You only need the forges you use. One of the three is enough.",
                "For Bitbucket: press \"Paste an API token…\" on its row, then \"Make a token\" to open the token page. Choose Bitbucket as the app and give the token read access to user data, workspaces and repositories, and read and write access to pull requests. Paste it with your Bitbucket user name or Atlassian email and press Save.",
                "For a company's own GitLab or a GitHub Enterprise server, type its address under \"Add a server\" and press Add, then \"Sign in…\" on the row that appears.",
                "To sign out of GitHub or GitLab or switch account, run gh auth logout or glab auth logout in Terminal, then sign in again.",
            ]),
        ],
    },
    Section {
        title: "Changes: staging and committing",
        parts: &[
            Part::Text(
                "The left side lists Staged files (what the next commit will contain) and Changes (edits not staged yet). The right side shows the selected file's diff.",
            ),
            Part::Points(&[
                "Stage or unstage a file with its button, or select it and press Enter. \"Stage all\" and \"Unstage all\" do the whole list.",
                "Stage part of a file with \"Stage hunk\" above a block of changes, or put the cursor in the block and press s.",
                "Write a message and press \"Commit\" (⌘↩ in the message box). Tick \"Amend the last commit\" to change the previous commit instead; if that commit is already on the remote, the app says the next push will have to be a force push. \"Write with AI\" has the agent draft the message from the staged changes — the AI agents chapter.",
                "\"Discard\" throws a file's or a block's changes away. This cannot be undone, so the app always asks first.",
                "\"Ignore\" (or i in the file list) adds a rule to .gitignore: for only this file, a folder it is in, or every file of its type. A file Git already tracks also stops being tracked. It stays on your disk, and the next commit removes it from the repository.",
                "A file in a merge conflict shows \"Ours\" and \"Theirs\" beside its name; each asks before it resolves the file, and says the merge can still be aborted. Editing the file and staging it marks it resolved too.",
            ]),
            Part::Text(
                "Single blocks can be staged only in modified text files. A new or deleted file is one block — the whole file — by definition, and a binary file cannot be split.",
            ),
        ],
    },
    Section {
        title: "AI agents",
        parts: &[
            Part::Text(
                "The app can ask an AI agent to write commit messages and to explain changes. It speaks the Agent Client Protocol, the open standard editors such as Zed and IntelliJ use, so it works with Claude Code, Codex, Gemini CLI, opencode and Grok.",
            ),
            Part::Points(&[
                "Each agent signs in with its own command-line tool. The app never sees a password or token: if the tool is signed in, the agent answers.",
                "Claude Code and Codex run through a small adapter. When Node.js is installed the app runs it for you; nothing needs to be installed by hand.",
                "Choose the agent in Settings under \"AI agents\", which also shows what is installed.",
                "With changes staged, \"Write with AI\" in the commit box writes the message for them; you read it and press Commit yourself.",
                "\"Explain\" above a file's diff or next to a commit in History answers what the change does, in a sentence or two.",
                "The \"Agent\" button in the toolbar opens the chat beside your changes, the way editors do it: ask anything about the repository while the diff stays in view, and the answer streams in. When the agent wants to run a command or change a file, it asks right there in the conversation and you allow or refuse.",
                "The header shows which repository the agent works in; the combobox there moves the chat to another of your recent repositories, starting over since the agent's memory cannot move.",
                "\"New conversation\" ends the chat and the agent; nothing carries over.",
                "In Reviews, \"Summarize\" on an open request asks the agent to read it — title, description, commits and diff — and say what it does, what is risky and what deserves the closest look. The panel opens beside the review so the diff stays in view.",
                "\"Draft\" beside a request's comment box writes a review comment into the box. Read it, change it, and press Send or Request changes yourself: a draft never posts itself.",
            ]),
            Part::Text(
                "What you send — the diff — goes to the model the agent is signed into. Nothing is committed, pushed or posted on its own: the app asks, you decide.",
            ),
        ],
    },
    Section {
        title: "Branches",
        parts: &[
            Part::Text("Press the branch name in the toolbar (⌘B) to open the branch menu."),
            Part::Points(&[
                "Type to filter, then press Enter or click to switch to a branch.",
                "Type a name that does not exist yet and press Enter to create a branch from the current commit and switch to it.",
                "If your uncommitted changes are in the way, the app names the files and offers \"Stash and switch\": the changes are set aside first, and wait in the Stashes tab.",
                "\"Delete\" removes a local branch. If it holds commits that are on no other branch, the app warns before deleting.",
            ]),
        ],
    },
    Section {
        title: "History",
        parts: &[Part::Text(
            "The History tab (⌘2) lists the commits of the current branch, newest first. Select one to see its message and what it changed. \"Load older commits\" at the bottom fetches the next page.",
        )],
    },
    Section {
        title: "Stashes",
        parts: &[
            Part::Text(
                "A stash sets your uncommitted changes aside and leaves the files as the last commit has them, so you can work on something else. The Stashes tab (⌘4) lists them, newest first, and shows what each one holds.",
            ),
            Part::Points(&[
                "\"Stash changes\" takes everything that is not committed: staged, unstaged and new files. Ignored files stay where they are. A name is optional. Repository > Stash Changes does the same from any tab.",
                "\"Restore\" brings the changes back, on whichever branch you are, and removes the stash. What was staged is staged again when that still fits.",
                "\"Restore and keep\" brings them back and leaves the stash in the list.",
                "If the changes collide with newer commits, the files are marked as conflicted and the stash is kept. Resolve them in the Changes tab, then delete the stash.",
                "\"Delete…\" throws a stash away. It asks first, since the changes are in no commit.",
            ]),
            Part::Text(
                "While a merge is in progress the app does not stash, because Git would forget the merge. Commit or abort it first.",
            ),
        ],
    },
    Section {
        title: "Fetch, pull and push",
        parts: &[
            Part::Points(&[
                "Fetch downloads what is new on the remote without changing your files.",
                "Pull brings the remote's commits into your branch. The number beside it counts commits you do not have yet.",
                "Push sends your commits. The number counts commits the remote does not have. On a branch the remote has never seen, the button reads Publish.",
                "Force push replaces the branch on the remote with yours. It is for a branch whose history you rewrote, most often by amending a commit you had already pushed: Push is refused then, and \"Force push…\" appears beside the refusal. It is also in the Repository menu. The app first lists the commits that would go from the remote and asks. Git is told to refuse if the remote holds commits that were never part of your branch, so someone else's work is not overwritten; pull first in that case.",
            ]),
            Part::Text(
                "Git cannot ask for a password inside the app. If a remote needs one, set up an SSH key with an agent, or a credential helper, in Terminal first.",
            ),
        ],
    },
    Section {
        title: "Reviews: the inbox",
        parts: &[
            Part::Text(
                "Reviews (⌘3) lists the open pull and merge requests that involve you: ones you wrote, are assigned to, were asked to review, or have reviewed.",
            ),
            Part::Points(&[
                "Review state narrows the list to requests you have reviewed or approved, or to those you have not.",
                "Author narrows it to requests created by you, or by others.",
                "Together, \"Not reviewed by me yet\" and \"Created by others\" show what is waiting for you.",
                "A blue Approved mark (GitLab) or Reviewed mark (GitHub) shows the requests you have already dealt with.",
            ]),
        ],
    },
    Section {
        title: "Reviewing a request",
        parts: &[
            Part::Text(
                "Select a request to open it. Nothing is downloaded to your Mac: the diff comes from the forge.",
            ),
            Part::Points(&[
                "Conversation shows the description, commits, checks and comments, with a box to add a comment.",
                "\"Summarize\" has the agent read the request and say what it does and what deserves the closest look, in the chat panel beside the review. \"Draft\" beside the comment box writes a review comment into it for you to edit — it never posts itself. Both are in the AI agents chapter.",
                "Files shows the diff. Click a line or move to it with the arrow keys; the panel below shows that line's comments and a box to add one. Press c to jump to the box.",
                "\"Approve\" approves the request; the button then reads \"Revoke my approval\". GitHub does not let you approve your own pull request.",
                "On GitHub, \"Request changes\" beside Send turns what you typed into a review that asks for changes. It is not offered on your own pull request, or on GitLab.",
                "\"Resolve thread\" on a line comment marks it settled; \"Reopen thread\" undoes that.",
                "Descriptions and comments are shown formatted. Links open in your browser. An image appears as a link; clicking it loads the picture — that tells its server who is reading, which is why it waits for you.",
                "\"Merge…\" merges the request, if you may merge in that repository. It first asks how — merge, squash or rebase, whichever the repository allows — and points out failing checks or a missing approval; nothing is sent until you confirm. While the forge says the request cannot be merged (conflicts, a draft, a required review), the button waits and the reason is shown under it. A merge is for everyone and cannot be undone from the app. If the request gained commits after you opened it, the forge refuses, so that nothing you have not seen is merged.",
                "\"Close…\" ends a request you wrote without merging it; on Bitbucket it is \"Decline…\". It asks first. Nothing is deleted — the branch, its commits and the conversation stay — and on GitHub and GitLab the request can be opened again there; a declined Bitbucket pull request cannot. On someone else's request the button is greyed.",
                "\"Delete…\" removes a merge request for good, with its description, comments and reviews; the branch and its commits stay. It cannot be undone, and the app asks first. Only GitLab has such a thing, and only for a project's owners, so the button appears only there, and like Close it works only on a request you wrote. GitHub and Bitbucket cannot delete a pull request at all.",
                "\"Open on GitHub\" — or GitLab, or Bitbucket — shows the request in your browser for anything the app does not do, such as editing a comment.",
            ]),
            Part::Text(
                "Approvals and comments are sent to the forge straight away and are visible to everyone who can see the request.",
            ),
        ],
    },
    Section {
        title: "Comparing with an earlier version",
        parts: &[
            Part::Text(
                "After a request is updated, you usually want to see only what is new. In Files, the Showing menu narrows the diff to what changed since an earlier point: a stored version on GitLab (one per push), or an earlier commit on GitHub and Bitbucket.",
            ),
            Part::Text(
                "While comparing, comments on the request's head still mark their lines and open read-only in the side panel — replying works, but a new comment would carry the comparison's line numbers to the forge, so the comment box waits for \"All changes\". Viewed marks belong to the whole diff and are hidden while comparing too.",
            ),
        ],
    },
    Section {
        title: "Marking files as viewed",
        parts: &[
            Part::Text(
                "In a request's Files, tick the box beside a file, or press v with the cursor in that file, once you have read it. The count at the top shows how far you are.",
            ),
            Part::Text(
                "If the file changes later, its mark clears by itself, so you know to look again. Marks are kept on this computer only.",
            ),
        ],
    },
    Section {
        title: "Notifications",
        parts: &[
            Part::Text(
                "While the app is running it looks, every few minutes, for pull and merge requests that newly name you as reviewer. When it finds one it shows a notification and puts a count on the Reviews button. Click the notification and the app comes forward with that request open.",
            ),
            Part::Points(&[
                "The first look only takes note of the requests already waiting for you; you are told about the ones that arrive after it.",
                "Requests you wrote yourself are never announced.",
                "Settings > Notifications turns this off, sets how often to look, and sends a test notification.",
                "On macOS the notifications come under the app's own name. The first one makes macOS ask whether to allow them; if none appear, allow them for Universal Git Desktop in System Settings > Notifications.",
                "On Windows the notification is listed under Windows PowerShell, and a click on it works for about a minute after it appears. On Linux a click works where the desktop's notify-send can report it (libnotify 0.7.10 or later).",
            ]),
        ],
    },
    Section {
        title: "Settings",
        parts: &[
            Part::Text(
                "Settings (⌘,) is a page with its sections listed on the left. Every setting takes effect as soon as you change it; there is nothing to save.",
            ),
            Part::Points(&[
                "Type in the search box above the list to find a setting by name, then click a result to go to its section. Enter goes to the first result.",
                "Appearance holds the theme, text sizes and compact rows. Syntax holds colouring, tab width and hiding whitespace-only changes.",
                "Git edits your name, email and a few defaults in Git's own configuration, so Git on the command line sees the same values.",
                "Accounts holds the sign-ins, and Sync keeps the settings themselves the same across your Macs — the next chapter.",
                "External editor and Terminal choose the apps behind Editor (⇧⌘E) and Terminal (⇧⌘T) in the toolbar. \"Open in editor\" above a file's diff opens that file.",
            ]),
        ],
    },
    Section {
        title: "Syncing settings",
        parts: &[
            Part::Text(
                "Sync keeps this app's settings the same on every Mac you use. They live in a private repository on your own GitHub — only you can see it — called universal-git-desktop-settings. Inside is one file, settings.json, written as plain JSON; you can open the repository on GitHub and read it.",
            ),
            Part::Steps(&[
                "Open Settings (⌘,) and look at Sync, then press \"Turn sync on\". The repository is created for you when it is not there yet.",
                "That is all. A change pushes itself a moment after you make it, and the app pulls when it starts; \"Sync now\" does the round trip at once.",
            ]),
            Part::Points(&[
                "Settings, recent repositories and company forge servers are synced. Tokens and passwords never are — sign-in stays in each machine's own credential store, and you sign in on each Mac once.",
                "When two machines disagree, the newer change wins.",
                "Sync uses the GitHub sign-in you already have. \"Turn sync off\" stops it on that Mac; nothing is removed anywhere.",
            ]),
        ],
    },
    Section {
        title: "Updating the app",
        parts: &[
            Part::Text(
                "When the app starts it asks GitHub whether a newer version has been released. If one has, an Update mark appears on the Settings button.",
            ),
            Part::Steps(&[
                "Open Settings (⌘,) and look at Updates. It names the new version and shows what changed.",
                "Press \"Update to version…\". The app downloads the disk image itself and puts the new version in place of this one.",
                "Press \"Restart now\", or do nothing: the update applies when you next quit and open the app.",
            ]),
            Part::Text(
                "If the automatic way cannot go through, the manual links underneath still offer the download.",
            ),
            Part::Text(
                "\"Check for updates\" looks again at any time, and you can turn off the check at start. The check sends nothing about you or your repositories: it only reads the public list of releases.",
            ),
        ],
    },
    Section {
        title: "If something goes wrong",
        parts: &[Part::Points(&[
            "\"Not signed in\" in Reviews: open Settings (⌘,) and follow the Accounts steps.",
            "A request you expected is not listed: the inbox shows only requests you wrote, are assigned to, review or approved. If it lives on a company server, add that server in Settings > Accounts. Check the two filters as well.",
            "A message starting with \"Problem:\" quotes the reason the forge or Git gave. The same action in a browser or Terminal usually fails the same way.",
            "The app looks at your repository again when its window comes to the front. Press ⌘R to make it look now.",
            "On first launch, macOS says it cannot verify the app, because it is not notarised by Apple yet. Open System Settings > Privacy & Security, scroll to Security, press \"Open Anyway\" next to Universal Git Desktop and confirm with your password. That is needed once; updates install themselves and are not stopped again. On macOS 14 and earlier, right-click the app and choose Open instead.",
            "Bitbucket missing after an update: macOS asks permission before a rebuilt app reads a saved token, and the app never asks on its own. Open Settings > Accounts and press \"Use the saved token\" on the Bitbucket row; choose Always Allow to be asked no more.",
        ])],
    },
];

/// The guide as Markdown, for `docs/GUIDE.md`.
#[cfg(test)]
fn markdown() -> String {
    let mut out = String::from(
        "# Universal Git Desktop: user guide\n\nThis is the guide the app shows under Help > User Guide. \
         The keyboard shortcuts are listed in the app under Settings, and in the README.\n",
    );
    for section in GUIDE {
        out.push_str(&format!("\n## {}\n", section.title));
        for part in section.parts {
            out.push('\n');
            match part {
                Part::Text(text) => out.push_str(&format!("{text}\n")),
                Part::Steps(steps) => {
                    for (number, step) in steps.iter().enumerate() {
                        out.push_str(&format!("{}. {step}\n", number + 1));
                    }
                }
                Part::Points(points) => {
                    for point in *points {
                        out.push_str(&format!("- {point}\n"));
                    }
                }
            }
        }
    }
    out
}

/// Every piece of text in a section, for searching.
fn texts(section: &Section) -> impl Iterator<Item = &'static str> + '_ {
    std::iter::once(section.title).chain(
        section
            .parts
            .iter()
            .flat_map(|part| match part {
                Part::Text(text) => std::slice::from_ref(text),
                Part::Steps(items) | Part::Points(items) => items,
            })
            .copied(),
    )
}

/// The sections that mention `query`, by position in [`GUIDE`]. An empty
/// query matches them all.
pub fn matching(query: &str) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    (0..GUIDE.len())
        .filter(|index| {
            needle.is_empty()
                || texts(&GUIDE[*index]).any(|text| text.to_lowercase().contains(&needle))
        })
        .collect()
}

/// The Help page: the guide's sections in a panel on the left, the chosen
/// section on the right.
#[component]
pub fn GuideScreen() -> Element {
    let mut state = use_context::<AppState>();
    let mut query = use_signal(String::new);
    let shown = matching(&query.read());
    let chosen = *state.guide_section.read();
    // While searching, a section that does not match gives way to the first that does.
    let current = if shown.contains(&chosen) {
        Some(chosen)
    } else {
        shown.first().copied()
    };
    let for_keys = shown.clone();

    let reviews = use_context::<crate::review_state::ReviewState>();
    let tour = use_context::<crate::tour::TourState>();
    rsx! {
        header { class: "toolbar",
            h1 { class: "screen-title", "Help" }
            span { class: "spacer" }
            button {
                class: "action",
                "data-testid": "tour-start",
                // The tour moves between screens, so it runs from the root.
                onclick: move |_| {
                    dioxus::core::spawn_forever(tour.start(state, reviews, None));
                },
                Icon { glyph: Glyph::Sparkle }
                "Take the tour"
            }
        }
        div { class: "settings", "data-testid": "guide",
            div { class: "settings-side",
                input {
                    class: "menu-filter settings-search",
                    r#type: "search",
                    "data-testid": "guide-search",
                    placeholder: "Search the guide",
                    aria_label: "Search the guide",
                    value: "{query}",
                    oninput: move |e| query.set(e.value()),
                }
                nav {
                    class: "settings-nav",
                    role: "tablist",
                    aria_label: "Guide sections",
                    aria_orientation: "vertical",
                    onkeydown: move |e| {
                        let step: isize = match e.key() {
                            Key::ArrowDown => 1,
                            Key::ArrowUp => -1,
                            _ => return,
                        };
                        e.prevent_default();
                        let position = current.and_then(|index| for_keys.iter().position(|other| *other == index));
                        let next = match position {
                            Some(at) => at.checked_add_signed(step).and_then(|at| for_keys.get(at)),
                            None => for_keys.first(),
                        };
                        if let Some(next) = next {
                            state.guide_section.set(*next);
                            document::eval(&format!(
                                "document.querySelector('[data-testid=guide-nav-{next}]')?.focus();"
                            ));
                        }
                    },
                    if shown.is_empty() {
                        p { class: "hint", "Nothing in the guide mentions that." }
                    }
                    for index in shown {
                        button {
                            key: "{index}",
                            class: "settings-nav-item",
                            role: "tab",
                            "data-testid": "guide-nav-{index}",
                            aria_selected: "{current == Some(index)}",
                            tabindex: if current == Some(index) { "0" } else { "-1" },
                            onclick: move |_| state.guide_section.set(index),
                            "{GUIDE[index].title}"
                        }
                    }
                }
            }
            section { class: "settings-page", role: "tabpanel", "data-testid": "guide-page",
                if let Some(index) = current {
                    if crate::tour::has_stops(GUIDE[index].title) {
                        button {
                            class: "action quiet guide-show",
                            "data-testid": "tour-chapter",
                            title: "Play the part of the tour about this",
                            onclick: move |_| {
                                dioxus::core::spawn_forever(tour.start(state, reviews, Some(GUIDE[index].title)));
                            },
                            "Show me"
                        }
                    }
                    h2 { "{GUIDE[index].title}" }
                    for (number, part) in GUIDE[index].parts.iter().enumerate() {
                        match part {
                            Part::Text(text) => rsx! {
                                p { key: "{number}", class: "guide-text", {crate::os::shortcut(text)} }
                            },
                            Part::Steps(steps) => rsx! {
                                ol { key: "{number}", class: "guide-list",
                                    for step in steps.iter() {
                                        li { {crate::os::shortcut(step)} }
                                    }
                                }
                            },
                            Part::Points(points) => rsx! {
                                ul { key: "{number}", class: "guide-list",
                                    for point in points.iter() {
                                        li { {crate::os::shortcut(point)} }
                                    }
                                }
                            },
                        }
                    }
                } else {
                    p { class: "empty", "Try another word." }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with `MERGELINE_WRITE_GUIDE=1` to rewrite the file from the text above.
    #[test]
    fn the_guide_file_matches_the_guide_in_the_app() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/GUIDE.md");
        if std::env::var_os("MERGELINE_WRITE_GUIDE").is_some() {
            std::fs::write(path, markdown()).unwrap();
        }
        // Git on Windows may check the file out with its own line endings.
        let on_disk = std::fs::read_to_string(path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(
            on_disk == markdown(),
            "docs/GUIDE.md is out of date; run this test with MERGELINE_WRITE_GUIDE=1"
        );
    }

    #[test]
    fn search_finds_sections_by_title_and_by_body() {
        assert_eq!(matching("").len(), GUIDE.len());
        assert_eq!(matching("  "), matching(""));
        let titles = |query: &str| -> Vec<&str> {
            matching(query)
                .into_iter()
                .map(|i| GUIDE[i].title)
                .collect()
        };
        assert_eq!(
            titles("HOMEBREW"),
            ["Connecting GitHub, GitLab and Bitbucket"],
            "found in the body, whatever the case"
        );
        assert!(titles("branches").contains(&"Branches"));
        assert!(matching("no such word zz").is_empty());
    }

    #[test]
    fn every_section_has_a_title_and_something_to_say() {
        assert!(GUIDE.len() >= 8);
        for section in GUIDE {
            assert!(
                !section.title.is_empty() && !section.parts.is_empty(),
                "{}",
                section.title
            );
        }
    }
}
