//! The menu bar. Each item that the app handles has an id; the ids are
//! the same words the keyboard listener sends, so both end in one place.

use dioxus::desktop::muda::accelerator::Accelerator;
use dioxus::desktop::muda::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

use crate::platform::APP_NAME;

/// Where the project lives, for the Help menu.
pub const PROJECT_URL: &str = "https://github.com/doanthaibao/universal-git-desktop";

/// The app's own menu items: id, title, and shortcut.
pub const ITEMS: &[(&str, &str, Option<&str>)] = &[
    (",", "Settings…", Some("CmdOrCtrl+,")),
    ("update", "Check for Updates…", None),
    ("o", "Open Repository…", Some("CmdOrCtrl+O")),
    ("close-repository", "Close Repository", None),
    ("1", "Changes", Some("CmdOrCtrl+1")),
    ("2", "History", Some("CmdOrCtrl+2")),
    ("3", "Reviews", Some("CmdOrCtrl+3")),
    ("4", "Stashes", Some("CmdOrCtrl+4")),
    ("r", "Refresh", Some("CmdOrCtrl+R")),
    ("b", "Branches…", Some("CmdOrCtrl+B")),
    ("editor", "Open in Editor", Some("CmdOrCtrl+Shift+E")),
    ("terminal", "Open in Terminal", Some("CmdOrCtrl+Shift+T")),
    ("fetch", "Fetch", None),
    ("pull", "Pull", None),
    ("push", "Push", None),
    ("force-push", "Force Push…", None),
    ("stash", "Stash Changes", None),
    ("guide", "User Guide", Some("CmdOrCtrl+/")),
    ("tour", "Take the Tour", None),
    ("shortcuts", "Keyboard Shortcuts", None),
    ("project", "Project on GitHub", None),
    ("issue", "Report a Problem…", None),
    ("about", "About Universal Git Desktop", None),
];

fn item(id: &str) -> MenuItem {
    let (_, title, shortcut) = ITEMS
        .iter()
        .find(|(known, _, _)| *known == id)
        .unwrap_or_else(|| panic!("no menu item with id {id}"));
    let accelerator = shortcut.and_then(|keys| keys.parse::<Accelerator>().ok());
    MenuItem::with_id(id, title, true, accelerator)
}

/// Builds the menu bar. Standard items (copy, paste, quit and the like) are
/// the system's own, so they behave as in every other app there. macOS
/// gives an app a menu under its own name, where Settings, updates and Quit
/// live; Windows and Linux have none, so those go under File and Help.
pub fn build() -> Menu {
    let menu = Menu::new();
    let separator = PredefinedMenuItem::separator;
    let on_mac = cfg!(target_os = "macos");
    // macOS draws its own About panel; elsewhere the system's About does
    // nothing (Windows) or shows a bare dialog (Linux), so the item opens
    // the app's own About section instead.
    let about = || -> Box<dyn IsMenuItem> {
        if on_mac {
            Box::new(PredefinedMenuItem::about(
                Some(&format!("About {APP_NAME}")),
                None,
            ))
        } else {
            Box::new(item("about"))
        }
    };
    let app = on_mac.then(|| {
        Submenu::with_items(
            APP_NAME,
            true,
            &[
                about().as_ref(),
                &separator(),
                &item("update"),
                &separator(),
                &item(","),
                &separator(),
                &PredefinedMenuItem::services(None),
                &separator(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &separator(),
                &PredefinedMenuItem::quit(None),
            ],
        )
    });
    let file = Submenu::with_items(
        "File",
        true,
        &[
            &item("o"),
            &item("close-repository"),
            &separator(),
            &PredefinedMenuItem::close_window(None),
        ],
    );
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
        ],
    );
    let view = Submenu::with_items(
        "View",
        true,
        &[
            &item("1"),
            &item("2"),
            &item("3"),
            &item("4"),
            &separator(),
            &item("r"),
        ],
    );
    let repository = Submenu::with_items(
        "Repository",
        true,
        &[
            &item("b"),
            &separator(),
            &item("editor"),
            &item("terminal"),
            &separator(),
            &item("fetch"),
            &item("pull"),
            &item("push"),
            &item("force-push"),
            &separator(),
            &item("stash"),
        ],
    );
    let window = Submenu::with_items(
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(None),
        ],
    );
    let help = Submenu::with_items(
        "Help",
        true,
        &[
            &item("guide"),
            &item("tour"),
            &item("shortcuts"),
            &separator(),
            &item("project"),
            &item("issue"),
        ],
    );
    // Full screen and Bring All to Front exist only on macOS; elsewhere the
    // system menu would show them and do nothing.
    if on_mac {
        if let Ok(view) = &view {
            let _ = view.append_items(&[&separator(), &PredefinedMenuItem::fullscreen(None)]);
        }
        if let Ok(window) = &window {
            let _ =
                window.append_items(&[&separator(), &PredefinedMenuItem::bring_all_to_front(None)]);
        }
    } else {
        if let Ok(file) = &file {
            let _ = file.append_items(&[
                &separator(),
                &item(","),
                &separator(),
                &PredefinedMenuItem::quit(None),
            ]);
        }
        if let Ok(help) = &help {
            let _ = help.append_items(&[
                &separator(),
                &item("update"),
                &separator(),
                about().as_ref(),
            ]);
        }
    }
    for submenu in app
        .into_iter()
        .chain([file, edit, view, repository, window, help])
        .flatten()
    {
        let _ = menu.append(&submenu);
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_has_a_distinct_id_and_a_shortcut_that_parses() {
        let mut ids: Vec<&str> = ITEMS.iter().map(|(id, _, _)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ITEMS.len());
        for (id, _, shortcut) in ITEMS {
            if let Some(keys) = shortcut {
                assert!(keys.parse::<Accelerator>().is_ok(), "{id}: {keys}");
            }
        }
    }
}
