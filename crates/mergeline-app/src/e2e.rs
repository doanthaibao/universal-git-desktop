//! An end-to-end check that drives the real window: it clicks and types
//! through the page, then asks Git whether the repository changed as it
//! should. Run it with `scripts/e2e.sh`, which prepares the repository this
//! expects and sets `MERGELINE_E2E`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use dioxus::prelude::*;
use serde_json::Value;

use crate::state::AppState;

type Step = Result<(), String>;

/// Runs JavaScript in the page and returns what it returns.
/// The mock forge's backdoor address, derived from the API address the
/// harness hands the app.
fn backdoor_url() -> String {
    std::env::var("MERGELINE_GITHUB_API")
        .unwrap_or_default()
        .trim_end_matches("/gh")
        .to_string()
        + "/backdoor/sync"
}

/// The merges the mock forges were asked for, as they were told them.
fn merges_asked() -> String {
    asked_of_the_forges("merges")
}

/// The requests the mock forges were asked to close.
fn closes_asked() -> String {
    asked_of_the_forges("closes")
}

/// Opens the closed merge request again on the mock forge, as its author
/// might on the forge itself.
fn reopen_on_the_forge() {
    let url = backdoor_url().replace("/backdoor/sync", "/backdoor/closes");
    let mut command = std::process::Command::new("curl");
    mergeline_core::programs::quiet(&mut command);
    let _ = command.args(["-s", "-X", "POST", &url]).output();
}

/// One of the mock forges' records of what it was asked to do.
fn asked_of_the_forges(what: &str) -> String {
    let url = backdoor_url().replace("/backdoor/sync", &format!("/backdoor/{what}"));
    let mut command = std::process::Command::new("curl");
    mergeline_core::programs::quiet(&mut command);
    command
        .args(["-s", &url])
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).to_string())
        .unwrap_or_default()
}

/// What the backdoor answers, or nothing when curl or the mock fails.
fn backdoor() -> String {
    let mut command = std::process::Command::new("curl");
    mergeline_core::programs::quiet(&mut command);
    command
        .args(["-s", &backdoor_url()])
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).to_string())
        .unwrap_or_default()
}

/// The payload text the app last pushed, decoded out of the backdoor's
/// answer.
fn backdoor_content() -> Option<String> {
    let answer = backdoor();
    let json: serde_json::Value = serde_json::from_str(&answer).ok()?;
    json.get("content")?.as_str().map(str::to_string)
}

/// Seeds the remote as though another machine wrote `content` to it.
fn seed_backdoor(content: &str) {
    let body = serde_json::json!({ "content": content }).to_string();
    let mut command = std::process::Command::new("curl");
    mergeline_core::programs::quiet(&mut command);
    let _ = command
        .args([
            "-s",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-d",
            &body,
            &backdoor_url(),
        ])
        .output();
}

async fn js(script: &str) -> Result<Value, String> {
    let script = format!("{}{script}", crate::bench::KEEP_CHANNEL);
    document::eval(&script)
        .await
        .map_err(|err| format!("script failed: {err:?}"))
}

/// Waits until `condition` (a JavaScript expression) is true.
async fn wait_for(what: &str, condition: &str) -> Step {
    for _ in 0..100 {
        if js(&format!("return !!({condition});")).await? == Value::Bool(true) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(format!("timed out waiting for {what}"))
}

/// Waits until `check` passes; for results that only Git can confirm.
async fn wait_until(what: &str, check: impl Fn() -> bool) -> Step {
    for _ in 0..100 {
        if check() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(format!("timed out waiting for {what}"))
}

/// Runs `action` (JavaScript with the element bound to `el`) on the first
/// element matching `selector`, waiting for it to appear.
async fn on_element(selector: &str, action: &str) -> Step {
    let script = format!(
        "const el = document.querySelector({selector:?}); if (!el) return false; {action}; return true;"
    );
    for _ in 0..100 {
        if js(&script).await? == Value::Bool(true) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(format!("nothing matches {selector}"))
}

async fn click(selector: &str) -> Step {
    on_element(selector, "el.click()").await
}

/// Types `text` into a field the way a user's input event would.
async fn fill(selector: &str, text: &str) -> Step {
    let action = format!(
        "const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
         Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, {text:?});
         el.dispatchEvent(new Event('input', {{ bubbles: true }}))"
    );
    on_element(selector, &action).await
}

async fn press(selector: &str, key: &str) -> Step {
    let action = format!(
        "el.focus();
         el.dispatchEvent(new KeyboardEvent('keydown', {{ key: {key:?}, bubbles: true, cancelable: true }}))"
    );
    on_element(selector, &action).await
}

fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    mergeline_core::programs::quiet(&mut command);
    let output = command.current_dir(dir).args(args).output();
    output.map_or_else(
        |err| format!("<git did not run: {err}>"),
        |out| String::from_utf8_lossy(&out.stdout).trim().to_string(),
    )
}

fn row(path: &str, side: &str) -> String {
    format!("[data-testid=change-row][data-path={path:?}][data-side={side:?}]")
}

fn exists(selector: &str) -> String {
    format!("document.querySelector({selector:?})")
}

fn count(selector: &str, expected: usize) -> String {
    format!("document.querySelectorAll({selector:?}).length === {expected}")
}

async fn steps(repo: PathBuf, report: &mut impl FnMut(&str)) -> Step {
    let staged = |repo: &Path| git(repo, &["diff", "--cached", "--numstat"]);

    wait_for("three changed files", &count("[data-testid=change-row]", 3)).await?;
    wait_for("a diff for the first file", &exists(".diff-window .row"))
        .await
        .map_err(|e| format!("{e} (the first file should be selected and shown by itself)"))?;
    report("opens the repository, lists its changes and shows the first diff");

    click(&row("notes.txt", "unstaged")).await?;
    wait_for(
        "the notes.txt diff",
        "document.querySelector('.pane-head h2')?.textContent === 'notes.txt'",
    )
    .await?;
    wait_for(
        "two hunks with stage and discard buttons",
        &count("[data-testid=hunk-action]", 4),
    )
    .await?;
    wait_for(
        "highlighted or plain lines",
        &exists(".diff-window .row.added"),
    )
    .await?;
    wait_for(
        "the diff to scroll inside the window, not stretch past it",
        "document.getElementById('diff-scroll').clientHeight < window.innerHeight",
    )
    .await?;
    report("selecting a file shows its diff with hunk actions");

    click("[data-testid=hunk-action][data-op=Stage]").await?;
    wait_until("one hunk of notes.txt staged", || {
        staged(&repo) == "1\t1\tnotes.txt"
    })
    .await?;
    wait_for(
        "notes.txt in the staged list",
        &exists(&row("notes.txt", "staged")),
    )
    .await?;
    wait_for(
        "one hunk left unstaged",
        &count("[data-testid=hunk-action]", 2),
    )
    .await?;
    report("staging one hunk stages only that hunk");

    click(&format!(
        "{} [data-testid=toggle-stage]",
        row("new.txt", "unstaged")
    ))
    .await?;
    wait_until("new.txt staged", || staged(&repo).contains("new.txt")).await?;
    report("the Stage button stages a new file");

    click(&format!(
        "{} [data-testid=discard-file]",
        row("keep.txt", "unstaged")
    ))
    .await?;
    wait_for("the confirmation dialog", &exists("[data-testid=confirm]")).await?;
    if std::fs::read_to_string(repo.join("keep.txt"))
        .ok()
        .as_deref()
        != Some("keep\nedited\n")
    {
        return Err("the file changed before the discard was confirmed".to_string());
    }
    click("[data-testid=confirm-cancel]").await?;
    wait_for(
        "the dialog to close",
        &format!("!{}", exists("[data-testid=confirm]")),
    )
    .await?;
    click(&format!(
        "{} [data-testid=discard-file]",
        row("keep.txt", "unstaged")
    ))
    .await?;
    wait_for(
        "the confirmation dialog again",
        &exists("[data-testid=confirm]"),
    )
    .await?;
    click("[data-testid=confirm-yes]").await?;
    wait_until("keep.txt restored", || {
        std::fs::read_to_string(repo.join("keep.txt"))
            .ok()
            .as_deref()
            == Some("keep\n")
    })
    .await?;
    wait_for(
        "keep.txt gone from the list",
        &format!("!{}", exists(&row("keep.txt", "unstaged"))),
    )
    .await?;
    report("discard asks first, Cancel keeps the file, confirming restores it");

    std::fs::create_dir_all(repo.join("cache")).map_err(|e| e.to_string())?;
    std::fs::write(repo.join("cache/junk.tmp"), "junk\n").map_err(|e| e.to_string())?;
    let junk = row("cache/junk.tmp", "unstaged");
    wait_for("the new file in the list", &exists(&junk)).await?;
    click(&format!("{junk} [data-testid=ignore-file]")).await?;
    wait_for(
        "rules for the file, its folder and its type",
        &count("[data-testid=ignore-rule]", 3),
    )
    .await?;
    click("[data-testid=ignore-cancel]").await?;
    wait_for(
        "the ignore options to close",
        &format!("!{}", exists("[data-testid=ignore]")),
    )
    .await?;
    if repo.join(".gitignore").exists() {
        return Err("cancelling still wrote a rule".to_string());
    }
    click(&format!("{junk} [data-testid=ignore-file]")).await?;
    wait_for("the ignore options again", &exists("[data-testid=ignore]")).await?;
    click("[data-testid=ignore-rule][data-pattern=\"/cache/\"]").await?;
    wait_until("the rule in .gitignore", || {
        std::fs::read_to_string(repo.join(".gitignore")).is_ok_and(|text| text == "/cache/\n")
    })
    .await?;
    wait_for(
        "the file gone from the list",
        &format!("!{}", exists(&junk)),
    )
    .await?;
    // The steps after this one count files, so leave none behind.
    std::fs::remove_dir_all(repo.join("cache")).map_err(|e| e.to_string())?;
    std::fs::remove_file(repo.join(".gitignore")).map_err(|e| e.to_string())?;
    wait_for(
        ".gitignore gone from the list",
        &format!("!{}", exists(&row(".gitignore", "unstaged"))),
    )
    .await?;
    report("Ignore offers the file, its folder and its type, and writes the rule picked");

    fill("[data-testid=commit-message]", "E2E commit").await?;
    wait_for(
        "the commit button to enable",
        "!document.querySelector('[data-testid=commit]').disabled",
    )
    .await?;
    click("[data-testid=commit]").await?;
    wait_until("the commit", || {
        git(&repo, &["log", "-1", "--format=%s"]) == "E2E commit"
    })
    .await?;
    wait_for(
        "the commit notice",
        "document.querySelector('[data-testid=notice]').textContent.includes('Committed')",
    )
    .await?;
    wait_for(
        "an empty message box",
        "document.querySelector('[data-testid=commit-message]').value === ''",
    )
    .await?;
    if git(&repo, &["show", "--stat", "--format=", "HEAD"]).contains("keep.txt") {
        return Err("the commit includes a file that was not staged".to_string());
    }
    report("commit records exactly the staged changes and clears the message");

    wait_for(
        "the remaining hunk shown",
        &count("[data-testid=hunk-action]", 2),
    )
    .await?;
    press("#diff-scroll", "ArrowDown").await?;
    press("#diff-scroll", "s").await?;
    wait_until("the hunk staged from the keyboard", || {
        staged(&repo) == "1\t1\tnotes.txt"
    })
    .await?;
    report("the s key stages the hunk under the cursor");

    click("[data-testid=unstage-all]").await?;
    wait_until("nothing staged", || staged(&repo).is_empty()).await?;
    wait_for(
        "notes.txt selected again",
        &exists(&row("notes.txt", "unstaged")),
    )
    .await?;
    press("[data-testid=file-lists]", "Enter").await?;
    wait_until("notes.txt staged with Enter", || {
        staged(&repo) == "1\t1\tnotes.txt"
    })
    .await?;
    report("Unstage all empties the index; Enter stages the selected file");

    click("[data-testid=branch-button]").await?;
    wait_for("the branch menu", &exists("[data-testid=branch-menu]")).await?;
    wait_for(
        "the current branch listed",
        &exists("[data-testid=branch-row][data-branch=main]"),
    )
    .await?;
    fill("[data-testid=branch-filter]", "feature/e2e").await?;
    wait_for("the create row", &exists("[data-testid=branch-create]")).await?;
    press("[data-testid=branch-filter]", "Enter").await?;
    wait_until("the new branch checked out", || {
        git(&repo, &["branch", "--show-current"]) == "feature/e2e"
    })
    .await?;
    wait_for(
        "the menu to close",
        &format!("!{}", exists("[data-testid=branch-menu]")),
    )
    .await?;
    wait_for("the toolbar to show the branch", "document.querySelector('[data-testid=branch-button] .tool-value').textContent === 'feature/e2e'").await?;
    report("the branch menu creates and switches to a new branch");

    click("[data-testid=tab-history]").await?;
    wait_for("two commits", &count("[data-testid=commit-row]", 2)).await?;
    wait_for(
        "the newest commit's details",
        "document.querySelector('.commit-head h2')?.textContent === 'E2E commit'",
    )
    .await?;
    click("[data-testid=commit-row]:nth-child(2)").await?;
    wait_for(
        "the first commit's details",
        "document.querySelector('.commit-head h2')?.textContent === 'first'",
    )
    .await?;
    wait_for(
        "the first commit's diff",
        &exists(".diff-window .row.added"),
    )
    .await?;
    report("history lists commits and shows the selected commit's diff");

    let remote = repo
        .parent()
        .map(|dir| dir.join("origin.git"))
        .unwrap_or_default();
    click("[data-testid=push]").await?;
    wait_for(
        "the push notice",
        "document.querySelector('[data-testid=notice]').textContent.includes('Pushed')",
    )
    .await?;
    let local = git(&repo, &["rev-parse", "HEAD"]);
    if git(&remote, &["rev-parse", "feature/e2e"]) != local {
        return Err("the remote does not have the pushed commit".to_string());
    }
    wait_for(
        "Publish to become Push",
        "document.querySelector('[data-testid=push]').textContent.trim() === 'Push'",
    )
    .await?;
    report("Publish pushes the new branch and sets its upstream");

    // App-wide shortcuts arrive through the window listener.
    let shortcut = |key: &str| {
        format!(
            "window.dispatchEvent(new KeyboardEvent('keydown', {{ key: {key:?}, metaKey: true }})); return true;"
        )
    };
    let selected_tab = |tab: &str| {
        format!(
            "document.querySelector('[data-testid={tab}]').getAttribute('aria-selected') === 'true'"
        )
    };
    js(&shortcut("1")).await?;
    wait_for("Cmd+1 to show Changes", &selected_tab("tab-changes")).await?;
    js(&shortcut("2")).await?;
    wait_for("Cmd+2 to show History", &selected_tab("tab-history")).await?;
    js(&shortcut("1")).await?;
    wait_for("Changes again", &selected_tab("tab-changes")).await?;
    js(&shortcut("b")).await?;
    wait_for(
        "Cmd+B to open the branch menu",
        &exists("[data-testid=branch-menu]"),
    )
    .await?;
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    wait_for(
        "Escape to close the menu",
        &format!("!{}", exists("[data-testid=branch-menu]")),
    )
    .await?;
    report("Cmd+1, Cmd+2, Cmd+B and Escape work from anywhere");

    std::fs::write(repo.join("later.txt"), "made outside the app\n").map_err(|e| e.to_string())?;
    js("window.dispatchEvent(new Event('focus')); return true;").await?;
    wait_for(
        "the file made outside the app",
        &exists(&row("later.txt", "unstaged")),
    )
    .await?;
    report("returning to the window picks up changes made elsewhere");

    // This time nothing is dispatched: the watcher itself sees the file.
    std::fs::write(repo.join("watched.txt"), "appeared on its own\n").map_err(|e| e.to_string())?;
    wait_for(
        "the file the watcher found",
        &exists(&row("watched.txt", "unstaged")),
    )
    .await?;
    report("the app notices changes made while it is open, without being refocused");

    click("[data-testid=amend]").await?;
    wait_for(
        "the last message filled in",
        "document.querySelector('[data-testid=commit-message]').value === 'E2E commit'",
    )
    .await?;
    // The commit was pushed in the Publish step: amending it is said to
    // need a force push afterwards.
    wait_for(
        "the warning that this commit is already on the remote",
        &text_has(
            "[data-testid=amend-pushed]",
            "already on origin/feature/e2e",
        ),
    )
    .await?;
    fill("[data-testid=commit-message]", "E2E commit, amended").await?;
    click("[data-testid=commit]").await?;
    wait_until("the amended commit", || {
        git(&repo, &["log", "-1", "--format=%s"]) == "E2E commit, amended"
    })
    .await?;
    if git(&repo, &["rev-list", "--count", "HEAD"]) != "2" {
        return Err("amending added a commit instead of rewriting the last one".to_string());
    }
    wait_for(
        "the amend box cleared",
        "!document.querySelector('[data-testid=amend]').checked",
    )
    .await?;
    report("amend rewrites the last commit, starting from its message");

    click("[data-testid=push]").await?;
    wait_for(
        "the rejected push explained",
        "(() => { const t = document.querySelector('[data-testid=notice]').textContent; return t.includes('Problem') && t.includes('rejected'); })()",
    )
    .await?;
    report("a push the remote rejects shows Git's reason");

    // The amended commit had been pushed, so the branch and its upstream
    // have parted. The way out is offered with the refusal, and asks first.
    let on_remote = || git(&repo, &["rev-parse", "origin/feature/e2e"]);
    let before = on_remote();
    click("[data-testid=notice-force-push]").await?;
    wait_for(
        "the confirmation naming the commit that would go",
        &format!(
            "{} && {}",
            text_has("[data-testid=confirm]", "Force push feature/e2e?"),
            text_has("[data-testid=confirm]", "origin/feature/e2e has 1 commit")
        ),
    )
    .await?;
    click("[data-testid=confirm-cancel]").await?;
    wait_for(
        "Cancel to close it",
        &format!("!{}", exists("[data-testid=confirm]")),
    )
    .await?;
    if on_remote() != before {
        return Err("a force push went out without being confirmed".to_string());
    }
    click("[data-testid=notice-force-push]").await?;
    click("[data-testid=confirm-yes]").await?;
    wait_for(
        "the force push said",
        "document.querySelector('[data-testid=notice]').textContent.includes('Force-pushed.')",
    )
    .await?;
    wait_until("the remote branch replaced by the amended commit", || {
        on_remote() == git(&repo, &["rev-parse", "HEAD"]) && on_remote() != before
    })
    .await?;
    wait_for(
        "nothing left to push or pull",
        "!document.querySelector('[data-testid=push] .count') && !document.querySelector('[data-testid=pull] .count')",
    )
    .await?;
    report("a refused push offers a force push, which asks first and replaces the amended commit");

    // One more commit that stays local, so that the branch still holds work
    // found nowhere else when it is deleted further on.
    git(
        &repo,
        &["commit", "-q", "--allow-empty", "-m", "Kept local"],
    );

    click("[data-testid=branch-button]").await?;
    wait_for("the branch menu", &exists("[data-testid=branch-menu]")).await?;
    fill("[data-testid=branch-filter]", "bad name").await?;
    press("[data-testid=branch-filter]", "Enter").await?;
    wait_for("the invalid name explained", "document.querySelector('[data-testid=notice]').textContent.includes('not a valid branch name')").await?;
    if git(&repo, &["branch", "--show-current"]) != "feature/e2e" {
        return Err("an invalid branch name changed the branch".to_string());
    }
    fill("[data-testid=branch-filter]", "").await?;
    click("[data-testid=branch-row][data-branch=main]").await?;
    wait_until("main checked out", || {
        git(&repo, &["branch", "--show-current"]) == "main"
    })
    .await?;
    report("an invalid branch name is refused; clicking a branch switches to it");

    click("[data-testid=branch-button]").await?;
    wait_for("the branch menu", &exists("[data-testid=branch-menu]")).await?;
    click("[data-testid=branch-row][data-branch=\"feature/e2e\"] [data-testid=branch-delete]")
        .await?;
    wait_for(
        "a warning about unmerged commits",
        &exists("[data-testid=confirm]"),
    )
    .await?;
    if !git(&repo, &["branch", "--list", "feature/e2e"]).contains("feature/e2e") {
        return Err("the branch was deleted before the warning was confirmed".to_string());
    }
    click("[data-testid=confirm-yes]").await?;
    wait_until("the branch deleted", || {
        git(&repo, &["branch", "--list", "feature/e2e"]).is_empty()
    })
    .await?;
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    report("deleting a branch with unmerged commits warns first");

    click("[data-testid=fetch]").await?;
    wait_for(
        "the fetch notice",
        "document.querySelector('[data-testid=notice]').textContent.includes('Fetched')",
    )
    .await?;
    report("Fetch completes and says so");

    // A merge conflict: either side can be kept from the file's row, and
    // the merge can still be aborted afterwards.
    std::fs::write(repo.join("clash.txt"), "base\n").map_err(|e| e.to_string())?;
    git(&repo, &["add", "clash.txt"]);
    git(&repo, &["commit", "-qm", "base clash"]);
    git(&repo, &["checkout", "-qb", "clash-theirs"]);
    std::fs::write(repo.join("clash.txt"), "theirs\n").map_err(|e| e.to_string())?;
    git(&repo, &["add", "clash.txt"]);
    git(&repo, &["commit", "-qm", "their side"]);
    git(&repo, &["checkout", "-q", "main"]);
    std::fs::write(repo.join("clash.txt"), "ours\n").map_err(|e| e.to_string())?;
    git(&repo, &["add", "clash.txt"]);
    git(&repo, &["commit", "-qm", "our side"]);
    git(&repo, &["merge", "clash-theirs"]);
    wait_for(
        "the conflict offered on the file's row",
        &exists("[data-testid=resolve-ours]"),
    )
    .await?;
    click(&row("clash.txt", "unstaged")).await?;
    wait_for(
        "the hint saying how a conflict is resolved",
        &exists("[data-testid=conflict-hint]"),
    )
    .await?;
    click(&format!(
        "{} [data-testid=resolve-ours]",
        row("clash.txt", "unstaged")
    ))
    .await?;
    wait_for("the confirmation", &exists("[data-testid=confirm]")).await?;
    click("[data-testid=confirm-yes]").await?;
    wait_until("the conflict resolved with our side", || {
        git(&repo, &["diff", "--name-only", "--diff-filter=U"]).is_empty()
            && std::fs::read_to_string(repo.join("clash.txt"))
                .ok()
                .as_deref()
                == Some("ours\n")
    })
    .await?;
    // Ours is this branch's own commit, so the resolved file is simply
    // clean: the conflict row is gone.
    wait_for(
        "the conflict row gone",
        &format!("!{}", exists("[data-testid=resolve-ours]")),
    )
    .await?;
    report("a conflicted file is resolved with ours, after asking first");

    // The merge is still open; aborting brings the conflict back.
    git(&repo, &["merge", "--abort"]);
    wait_until("the merge aborted", || {
        git(&repo, &["status", "--porcelain"])
            .lines()
            .all(|l| !l.starts_with("UU "))
    })
    .await?;
    git(&repo, &["branch", "-qD", "clash-theirs"]);
    report("the merge could still be aborted after resolving");

    stash_steps(&repo, report).await?;

    click("[data-testid=rail-home]").await?;
    wait_for("Home", &exists("[data-testid=welcome]")).await?;
    wait_for(
        "Home marked as where you are",
        "document.querySelector('[data-testid=rail-home]').getAttribute('aria-current') === 'page'",
    )
    .await?;
    wait_for(
        "the open repository marked in the list",
        &exists("[data-testid=recent-open]"),
    )
    .await?;
    click("[data-testid=rail-repo]").await?;
    wait_for(
        "the rail to go back to the repository, still open",
        &exists("[data-testid=branch-button]"),
    )
    .await?;
    click("[data-testid=open-account]").await?;
    wait_for(
        "the account menu",
        &count("[data-testid=account-menu-row]", 2),
    )
    .await?;
    wait_for(
        "who is signed in",
        &text_has("[data-testid=account-menu]", "me"),
    )
    .await?;
    wait_for(
        "settings sync offered in the menu",
        &exists("[data-testid=sync-settings]"),
    )
    .await?;
    click("[data-testid=manage-accounts]").await?;
    wait_for(
        "Manage accounts to open Settings at Accounts",
        &text_is("[data-testid=settings-page] > h2", "Accounts"),
    )
    .await?;
    wait_for(
        "and close the menu",
        &format!("!{}", exists("[data-testid=account-menu]")),
    )
    .await?;
    click("[data-testid=rail-repo]").await?;
    report("the rail moves between Home and the repository; the avatar shows the accounts");

    click("[data-testid=repo-button]").await?;
    wait_for("the welcome screen", &exists("[data-testid=welcome]")).await?;
    wait_for(
        "the repository in the recent list",
        &exists("[data-testid=recent-item]"),
    )
    .await?;
    click("[data-testid=recent-item]").await?;
    wait_for(
        "the repository reopened",
        &exists("[data-testid=branch-button]"),
    )
    .await?;
    report("the repository button shows Home; a recent entry reopens it");
    settings_steps(report).await?;
    tour_steps(&repo, report).await?;
    review_steps(report).await?;
    merge_steps(report).await?;
    close_steps(report).await?;
    clone_steps(report).await?;
    agent_steps(report).await?;
    chat_steps(report).await
}

/// Stashing: made by hand, offered when a switch is refused, restored,
/// and deleted after asking. Leaves the repository as it found it.
async fn stash_steps(repo: &Path, report: &mut impl FnMut(&str)) -> Step {
    let stashes = || git(repo, &["stash", "list", "--format=%gs"]);
    let clash = || std::fs::read_to_string(repo.join("clash.txt")).unwrap_or_default();
    let before = git(repo, &["status", "--porcelain"]);
    if before.is_empty() {
        return Err("the stash steps need uncommitted changes to start from".to_string());
    }

    click("[data-testid=tab-stashes]").await?;
    fill("[data-testid=stash-message]", "half an idea").await?;
    click("[data-testid=stash-changes]").await?;
    wait_until("a stash with its name and a clean tree", || {
        stashes() == "On main: half an idea" && git(repo, &["status", "--porcelain"]).is_empty()
    })
    .await?;
    wait_for(
        "the stash listed",
        &text_has("[data-testid=stash-row]", "half an idea"),
    )
    .await?;
    wait_for("what it holds", &exists(".diff-window .row")).await?;
    click("[data-testid=stash-restore]:not(:disabled)").await?;
    wait_until("the changes back and the stash gone", || {
        stashes().is_empty() && git(repo, &["status", "--porcelain"]) == before
    })
    .await?;
    wait_for(
        "the Changes tab to show them",
        &exists("[data-testid=file-lists]"),
    )
    .await?;
    report("stashing sets every change aside, and restoring brings them back");

    git(repo, &["checkout", "-qb", "stash-other"]);
    std::fs::write(repo.join("clash.txt"), "other\n").map_err(|e| e.to_string())?;
    git(repo, &["commit", "-qam", "other side"]);
    git(repo, &["checkout", "-q", "main"]);
    std::fs::write(repo.join("clash.txt"), "editing\n").map_err(|e| e.to_string())?;
    click("[data-testid=branch-button]").await?;
    click("[data-testid=branch-row][data-branch=\"stash-other\"]").await?;
    wait_for(
        "the offer naming the file in the way",
        &format!(
            "{} && {}",
            text_has("[data-testid=confirm]", "Stash your changes and switch"),
            text_has("[data-testid=confirm]", "clash.txt")
        ),
    )
    .await?;
    if !stashes().is_empty() || clash() != "editing\n" {
        return Err("something was stashed before the offer was taken".to_string());
    }
    click("[data-testid=confirm-yes]").await?;
    wait_until("the other branch, with the changes stashed", || {
        git(repo, &["branch", "--show-current"]) == "stash-other"
            && clash() == "other\n"
            && stashes().starts_with("WIP on main")
    })
    .await?;
    report("a switch blocked by changes offers to stash them, and then switches");

    // Here the file says something else, so restoring conflicts.
    click("[data-testid=tab-stashes]").await?;
    click("[data-testid=stash-restore]:not(:disabled)").await?;
    wait_for(
        "the conflict on the file's row",
        &exists("[data-testid=resolve-ours]"),
    )
    .await?;
    if stashes().is_empty() {
        return Err("the stash was dropped although it met a conflict".to_string());
    }
    report("a stash that conflicts marks the file and is kept");
    git(repo, &["reset", "-q", "--hard"]);
    git(repo, &["clean", "-fdq"]);
    git(repo, &["checkout", "-q", "main"]);
    git(repo, &["branch", "-qD", "stash-other"]);

    click("[data-testid=tab-stashes]").await?;
    click("[data-testid=stash-apply]:not(:disabled)").await?;
    wait_until("the changes back with the stash kept", || {
        clash() == "editing\n" && !stashes().is_empty()
    })
    .await?;
    click("[data-testid=tab-stashes]").await?;
    click("[data-testid=stash-delete]:not(:disabled)").await?;
    wait_for("the confirmation", &exists("[data-testid=confirm]")).await?;
    if stashes().is_empty() {
        return Err("the stash was deleted before it was confirmed".to_string());
    }
    click("[data-testid=confirm-yes]").await?;
    wait_until("the stash deleted", || stashes().is_empty()).await?;
    wait_for("an empty list", &count("[data-testid=stash-row]", 0)).await?;
    git(repo, &["checkout", "--", "clash.txt"]);
    click("[data-testid=tab-changes]").await?;
    report("a stash can be restored and kept, and is deleted only after asking");
    Ok(())
}

/// The agent chat: multi-turn conversation, streaming, tool-call activity,
/// and permission mediation — all against the pretend agent over the real
/// protocol.
async fn chat_steps(report: &mut impl FnMut(&str)) -> Step {
    click("[data-testid=toggle-agent]").await?;
    wait_for(
        "the chat panel docked in the repository",
        &exists("[data-testid=agent-screen]"),
    )
    .await?;
    // The repository stays visible beside it — the point of docking.
    wait_for(
        "the repository still showing beside the panel",
        "document.querySelector('.changes, .history') !== null && document.querySelector('[data-testid=agent-screen]') !== null",
    )
    .await?;
    wait_for("the seed prompts", &exists("[data-testid=agent-seed]")).await?;
    // The header says which repository the agent works in: the clone that
    // is open, among both repositories the picker offers.
    wait_for("the repository picker", &exists("[data-testid=agent-repo]")).await?;
    wait_for(
        "the open clone chosen in it",
        "document.querySelector('[data-testid=agent-repo]').selectedOptions[0]?.textContent === 'app'",
    )
    .await?;
    wait_for(
        "both repositories offered",
        "document.querySelectorAll('[data-testid=agent-repo] option').length === 2",
    )
    .await?;
    report("the chat says which repository it works in and offers the recents");

    // A seed is a real prompt, sent as-is; the answer streams in.
    click("[data-testid=agent-seed]").await?;
    wait_for(
        "the question in the list",
        &exists("[data-testid=chat-user]"),
    )
    .await?;
    wait_for(
        "the streamed answer",
        &text_has(
            "[data-testid=chat-agent]",
            "Fake answer part two part three turn1",
        ),
    )
    .await?;
    report("the chat answers a seeded prompt, streaming");

    // Typing and sending continues the conversation; turns keep their order.
    fill("[data-testid=agent-input]", "tell me more").await?;
    click("[data-testid=agent-send]").await?;
    wait_for(
        "the second answer after the first",
        "document.querySelectorAll('[data-testid=chat-agent]').length === 2",
    )
    .await?;
    wait_for(
        "the second turn numbered",
        "[...document.querySelectorAll('[data-testid=chat-agent]')].some((el) => el.textContent.includes('turn2'))",
    )
    .await?;
    report("the conversation continues over one session");

    // The agent asks permission; the user answers where the question is.
    fill("[data-testid=agent-input]", "PERMISSION_TEST now").await?;
    click("[data-testid=agent-send]").await?;
    wait_for("the tool call line", &exists("[data-testid=chat-tool]")).await?;
    wait_for(
        "the tool call saying what it is",
        &text_has("[data-testid=chat-tool]", "make-believe"),
    )
    .await?;
    wait_for(
        "the permission card",
        &exists("[data-testid=chat-permission]"),
    )
    .await?;
    click("[data-testid=permission-option]").await?;
    wait_for(
        "the card marked answered",
        &exists("[data-testid=permission-answered]"),
    )
    .await?;
    wait_for(
        "the agent completing after the answer",
        "[...document.querySelectorAll('[data-testid=chat-agent]')].some((el) => el.textContent.includes('permission was'))",
    )
    .await?;
    report("permission is asked in the conversation and the answer reaches the agent");

    // Refusing is an answer too.
    fill("[data-testid=agent-input]", "PERMISSION_TEST again").await?;
    click("[data-testid=agent-send]").await?;
    wait_for(
        "a second permission card",
        "document.querySelectorAll('[data-testid=chat-permission]').length === 2",
    )
    .await?;
    click("[data-testid=permission-refuse]").await?;
    wait_for(
        "the refusal reaching the agent",
        "[...document.querySelectorAll('[data-testid=chat-agent]')].some((el) => el.textContent.includes('cancelled'))",
    )
    .await?;
    report("refusing reaches the agent as well");

    // Starting over clears the conversation and ends the agent.
    click("[data-testid=new-conversation]").await?;
    wait_for(
        "the empty conversation again",
        &exists("[data-testid=agent-seed]"),
    )
    .await?;
    report("a new conversation starts clean");

    // Switching the repository starts the conversation over there.
    fill("[data-testid=agent-input]", "before the move").await?;
    click("[data-testid=agent-send]").await?;
    wait_for(
        "an answer before the move",
        &exists("[data-testid=chat-agent]"),
    )
    .await?;
    let picked =
        js("return document.querySelectorAll('[data-testid=agent-repo] option')[1]?.value;")
            .await?;
    let other = picked.as_str().unwrap_or_default().to_string();
    if other.is_empty() {
        return Err("the picker has a second repository".to_string());
    }
    choose("[data-testid=agent-repo]", &other).await?;
    wait_for(
        "the conversation cleared for the move",
        &exists("[data-testid=agent-seed]"),
    )
    .await?;
    wait_for(
        "the other repository now chosen",
        &format!(
            "document.querySelector('[data-testid=agent-repo]').value === {:?}",
            other
        ),
    )
    .await?;
    report("switching repository moves the conversation there and starts over");

    // Escape leaves the chat.
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    wait_for(
        "the chat closed",
        "!document.querySelector('[data-testid=agent-screen]')",
    )
    .await?;
    report("Escape leaves the chat");
    Ok(())
}

/// The AI agent steps run against a pretend agent speaking the real
/// protocol, pointed at by MERGELINE_AGENT_COMMAND: the commit message it
/// streams lands in the box, the commit is really made with it, and the
/// explain dialog streams too.
async fn agent_steps(report: &mut impl FnMut(&str)) -> Step {
    if std::env::var_os("MERGELINE_AGENT_COMMAND").is_none() {
        return Err(
            "MERGELINE_AGENT_COMMAND is not set; the agent steps need the pretend agent"
                .to_string(),
        );
    }
    // The clone of me/app is open from the clone steps. A change on disk,
    // then re-read, gives the agent something to write about.
    let parent =
        std::env::var("MERGELINE_PICK_FOLDER").map_err(|_| "no clone parent".to_string())?;
    let clone = Path::new(&parent).join("app");
    std::fs::write(
        clone.join("notes.txt"),
        "notes
and a new line
",
    )
    .map_err(|e| e.to_string())?;
    click("[data-testid=refresh]").await?;
    wait_for("the change listed", &exists(&row("notes.txt", "unstaged"))).await?;
    click("[data-testid=stage-all]").await?;
    wait_for("the change staged", &exists(&row("notes.txt", "staged"))).await?;

    click("[data-testid=write-with-ai]").await?;
    wait_for(
        "the streamed message in the box",
        "document.querySelector('[data-testid=commit-message]').value === 'Fake answer part two part three turn1'",
    )
    .await?;
    report("Write with AI streams the agent's commit message into the box");

    click("[data-testid=commit]").await?;
    wait_until("the commit really made with the agent's message", || {
        git(&clone, &["log", "-1", "--format=%s"]) == "Fake answer part two part three turn1"
    })
    .await?;
    report("the commit is made with the message the agent wrote");

    // Explaining that commit in History streams into the dialog.
    click("[data-testid=tab-history]").await?;
    wait_for("the commit in history", &exists("[data-testid=commit-row]")).await?;
    click("[data-testid=commit-row]:nth-child(1)").await?;
    click("[data-testid=explain-commit]").await?;
    wait_for(
        "the explanation streaming in",
        &text_has("[data-testid=explanation-text]", "Fake answer"),
    )
    .await?;
    click("[data-testid=explanation-close]").await?;
    report("Explain streams the agent's answer about a commit");

    // And the changes-side explain on a fresh edit.
    std::fs::write(
        clone.join("notes.txt"),
        "notes
and a new line
plus more
",
    )
    .map_err(|e| e.to_string())?;
    click("[data-testid=tab-changes]").await?;
    click("[data-testid=refresh]").await?;
    wait_for(
        "the new change listed",
        &exists(&row("notes.txt", "unstaged")),
    )
    .await?;
    click(&row("notes.txt", "unstaged")).await?;
    click("[data-testid=explain-file]").await?;
    wait_for(
        "the file explanation streaming in",
        &text_has("[data-testid=explanation-text]", "Fake answer"),
    )
    .await?;
    click("[data-testid=explanation-close]").await?;
    // Leave the repository as it was: unstage nothing, the change is unstaged.
    report("Explain answers for a changed file too");

    // Settings lists the agents the machine offers.
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: ',', metaKey: true })); return true;").await?;
    wait_for("Settings open", &exists("[data-testid=settings]")).await?;
    click("[data-testid=settings-nav-agents]").await?;
    wait_for("the agents section", &exists("[data-testid=agent-claude]")).await?;
    wait_for(
        "Claude ready through the override",
        &text_has("[data-testid=agent-claude]", "Ready"),
    )
    .await?;
    report("Settings shows the agents and which are ready");
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    Ok(())
}

/// The Clone screen: search as you type, filter by forge, pick one, clone it.
async fn clone_steps(report: &mut impl FnMut(&str)) -> Step {
    click("[data-testid=rail-home]").await?;
    wait_for("Home", &exists("[data-testid=welcome]")).await?;
    click("[data-testid=open-clone]").await?;
    wait_for("the clone screen", &exists("[data-testid=clone-screen]")).await?;
    // Opening the screen already searched with an empty box: everything.
    if let Err(why) = wait_for(
        "repositories from all three forges",
        &count("[data-testid=clone-row]", 4),
    )
    .await
    {
        let seen = js("return (document.querySelector('.clone-screen') || { innerText: '<no clone screen>' }).innerText;").await?;
        return Err(format!("{why}; the clone screen shows: {seen}"));
    }
    let names = "[...document.querySelectorAll('[data-testid=clone-row]')].map((el) => el.textContent).join(' ')";
    for name in ["me/app", "me/blog", "group/app", "team/mobile"] {
        wait_for(
            "the repository named in the list",
            &format!("{names}.includes('{name}')"),
        )
        .await?;
    }
    report("the Clone screen opens on the repositories of every signed-in forge");

    choose("[data-testid=clone-filter]", "github.com").await?;
    wait_for(
        "only GitHub's two repositories once filtered",
        &count("[data-testid=clone-row]", 2),
    )
    .await?;
    choose("[data-testid=clone-filter]", "").await?;
    wait_for(
        "and all four again with the filter back at every forge",
        &count("[data-testid=clone-row]", 4),
    )
    .await?;
    report("the forge combobox narrows the list and widens it again");

    fill("[data-testid=clone-search-input]", "app").await?;
    wait_for(
        "typing to search after a pause",
        &count("[data-testid=clone-row]", 3),
    )
    .await?;
    wait_for(
        "me/blog filtered out for not matching",
        &format!("!{names}.includes('me/blog')"),
    )
    .await?;
    report("searching as you type narrows the list without a button");

    // The first row is picked with the keyboard, then the footer offers the clone.
    press("[data-testid=clone-search-input]", "ArrowDown").await?;
    wait_for(
        "the arrow key to select a row",
        "document.querySelector('[data-testid=clone-row]').getAttribute('aria-current') === 'true'",
    )
    .await?;
    wait_for(
        "the clone bar naming the selection",
        &text_has("[data-testid=clone-action]", "me/app"),
    )
    .await?;
    report("arrow keys pick a repository and the clone bar says what will happen");

    click("[data-testid=clone-button]").await?;
    wait_for(
        "the clone to finish and open",
        &exists("[data-testid=branch-button]"),
    )
    .await?;
    let parent =
        std::env::var("MERGELINE_PICK_FOLDER").map_err(|_| "no clone parent".to_string())?;
    let clone = Path::new(&parent).join("app");
    wait_until("the clone on disk", || clone.join(".git").is_dir()).await?;
    let log = git(&clone, &["log", "--oneline"]);
    if !log.contains("first") {
        return Err(format!("the clone has the source's history, got: {log}"));
    }
    if std::fs::read_to_string(clone.join("notes.txt")).is_err() {
        return Err("the clone checked out the files".to_string());
    }
    let config = std::fs::read_to_string(clone.join(".git/config")).unwrap_or_default();
    if config.contains("mock-token") || config.contains("extraHeader") {
        return Err(format!("the token must never land in the clone: {config}"));
    }
    report("cloning a repository from a forge opens it, with no token left behind");
    Ok(())
}

fn notified() -> String {
    std::env::var_os("MERGELINE_NOTIFY_LOG")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default()
}

/// The Settings dialog and the theme it switches.
async fn settings_steps(report: &mut impl FnMut(&str)) -> Step {
    let background =
        |rgb: &str| format!("getComputedStyle(document.body).backgroundColor === {rgb:?}");
    let saved = || {
        std::env::var_os("MERGELINE_CONFIG_DIR")
            .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join("settings.json")).ok())
            .unwrap_or_default()
    };
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: ',', metaKey: true })); return true;").await?;
    wait_for(
        "Settings to open with Cmd+comma",
        &exists("[data-testid=settings]"),
    )
    .await?;
    click("[data-testid=settings-nav-appearance]").await?;
    choose("[data-testid=theme]", "dark").await?;
    wait_for("the dark background", &background("rgb(25, 25, 25)")).await?;
    wait_until("the choice saved", || saved().contains("\"dark\"")).await?;
    choose("[data-testid=theme]", "light").await?;
    wait_for("the light background", &background("rgb(248, 248, 248)")).await?;
    choose("[data-testid=theme]", "").await?;
    wait_for(
        "the forced theme removed",
        "!('theme' in document.documentElement.dataset)",
    )
    .await?;
    wait_until("the system choice saved", || saved().contains("\"system\"")).await?;
    click("[data-testid=settings-nav-keyboard]").await?;
    wait_for(
        "the shortcut list",
        "document.querySelectorAll('[data-testid=settings] .keys tr').length >= 15",
    )
    .await?;
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    wait_for(
        "Escape to close Settings",
        &format!("!{}", exists("[data-testid=settings]")),
    )
    .await?;
    report("Settings switches between dark, light and system themes and saves the choice");

    click("[data-testid=open-settings]").await?;
    let account =
        |kind: &str| format!("[data-testid=account-row][data-kind={kind}][data-state=signed-in]");
    click("[data-testid=settings-nav-accounts]").await?;
    wait_for(
        "GitHub shown as signed in",
        &text_has(&account("GitHub"), "Signed in as me"),
    )
    .await?;
    wait_for(
        "GitLab shown as signed in",
        &text_has(&account("GitLab"), "Signed in as me"),
    )
    .await?;
    // Bitbucket has no command-line tool: paste a token instead.
    let bb = "[data-testid=account-row][data-kind=Bitbucket]";
    wait_for(
        "Bitbucket waiting for a pasted token",
        &exists("[data-testid=account-row][data-kind=Bitbucket][data-state=signed-out]"),
    )
    .await?;
    click(&format!("{bb} [data-testid=paste-open]")).await?;
    fill(&format!("{bb} [data-testid=paste-user]"), "me").await?;
    fill(&format!("{bb} [data-testid=paste-token]"), "mock-token").await?;
    click(&format!("{bb} [data-testid=paste-save]")).await?;
    wait_for(
        "Bitbucket signed in",
        &text_has(&account("Bitbucket"), "Signed in as me"),
    )
    .await?;
    let secret = || {
        std::env::var_os("MERGELINE_CONFIG_DIR")
            .and_then(|dir| {
                std::fs::read_to_string(
                    Path::new(&dir)
                        .join("secrets")
                        .join("bitbucket:bitbucket.org"),
                )
                .ok()
            })
            .unwrap_or_default()
    };
    wait_until("the token kept in the credential store", || {
        secret().contains("mock-token")
    })
    .await?;
    report("a pasted API token signs Bitbucket in and is kept in the credential store");
    let hosts_file = || {
        std::env::var_os("MERGELINE_CONFIG_DIR")
            .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join("hosts.json")).ok())
            .unwrap_or_default()
    };
    fill("[data-testid=host-name]", "not a host").await?;
    click("[data-testid=host-add]").await?;
    wait_for(
        "a bad address refused",
        &text_has(
            "[data-testid=host-problem]",
            "does not look like a host name",
        ),
    )
    .await?;
    fill(
        "[data-testid=host-name]",
        "https://GitLab.Example.test/group/",
    )
    .await?;
    click("[data-testid=host-add]").await?;
    let added = "[data-testid=account-row][data-host=\"gitlab.example.test\"]";
    wait_for("the server listed by its bare name", &exists(added)).await?;
    wait_until("and saved", || hosts_file().contains("gitlab.example.test")).await?;
    wait_for(
        "the app signed in to it",
        &text_has(added, "Signed in as me"),
    )
    .await?;
    fill("[data-testid=host-name]", "gitlab.example.test").await?;
    click("[data-testid=host-add]").await?;
    wait_for(
        "the same server refused a second time",
        &text_has("[data-testid=host-problem]", "already in the list"),
    )
    .await?;
    click(&format!("{added} [data-testid=remove-host]")).await?;
    wait_for("the server removed", &count("[data-testid=account-row]", 3)).await?;
    wait_until("and gone from disk", || {
        !hosts_file().contains("gitlab.example.test")
    })
    .await?;
    click("[data-testid=rail-repo]").await?;
    report("Settings shows each account, and a company server can be added and removed");

    wait_for(
        "the newer version noticed at launch",
        &exists("[data-testid=update-tag]"),
    )
    .await?;
    click("[data-testid=open-settings]").await?;
    click("[data-testid=settings-nav-updates]").await?;
    wait_for(
        "the newer version named",
        &text_has(
            "[data-testid=update-status]",
            "Version 99.0.0 is available. You have ",
        ),
    )
    .await?;
    wait_for(
        "its release notes",
        &text_is(
            "[data-testid=release-notes]",
            "- A newer version, for the test.",
        ),
    )
    .await?;
    wait_for(
        "the one-click update offered",
        &text_is("[data-testid=install-update]", "Update to version 99.0.0"),
    )
    .await?;
    wait_for(
        "the manual route still underneath",
        &text_is("[data-testid=download-update]", "Download it myself"),
    )
    .await?;

    // The self-update, end to end: a real disk image comes down from the
    // mock, the dummy inside it replaces the dummy in the target folder,
    // and the restart button appears — untouched, since clicking it would
    // end the very process running this test.
    click("[data-testid=install-update]").await?;
    wait_for(
        "the restart offered once the install finished",
        &text_is("[data-testid=restart-update]", "Restart now"),
    )
    .await?;
    let target = std::env::var("MERGELINE_UPDATE_TARGET")
        .map_err(|_| "MERGELINE_UPDATE_TARGET is not set".to_string())?;
    let written = std::fs::read_to_string(Path::new(&target).join("Contents/MacOS/test-app"))
        .map_err(|err| format!("the updated bundle cannot be read: {err}"))?;
    if written.trim() != "e2e-new-version" {
        return Err(format!(
            "the target holds {written:?}, not the version from the image"
        ));
    }
    let parent = Path::new(&target).parent().unwrap().to_path_buf();
    if parent.join(".mergeline-new.app").exists() || parent.join(".mergeline-old.app").exists() {
        return Err("staging or retired bundles were left behind".to_string());
    }
    report("the update downloads, installs over the old copy and offers the restart");
    click("[data-testid=check-update]").await?;
    wait_for(
        "a second check to agree",
        &text_has("[data-testid=update-status]", "Version 99.0.0 is available"),
    )
    .await?;
    click("[data-testid=auto-update]").await?;
    wait_until("the automatic check turned off and saved", || {
        saved().contains("\"check_updates\": false")
    })
    .await?;
    click("[data-testid=auto-update]").await?;
    wait_until("and turned back on", || {
        saved().contains("\"check_updates\": true")
    })
    .await?;
    click("[data-testid=rail-repo]").await?;
    report("Settings finds a newer release and shows its notes");

    click("[data-testid=open-settings]").await?;
    wait_for(
        "all thirteen sections in the left panel",
        &count("[role=tab][data-testid^=settings-nav-]", 13),
    )
    .await?;
    press("[data-testid=settings-nav-updates]", "ArrowDown").await?;
    wait_for(
        "the arrow key to move to About",
        &text_is("[data-testid=settings-page] > h2", "About"),
    )
    .await?;
    click("[data-testid=settings-nav-keyboard]").await?;
    fill("[data-testid=keys-filter]", "hunk").await?;
    wait_for(
        "the list narrowed to hunk shortcuts",
        &count("[data-testid=settings] .keys tr", 2),
    )
    .await?;
    click("[data-testid=settings-nav-general]").await?;
    choose("[data-testid=launch]", "welcome").await?;
    wait_until("the launch choice saved", || {
        saved().contains("\"launch\": \"welcome\"")
    })
    .await?;
    choose("[data-testid=launch]", "last").await?;
    click("[data-testid=settings-nav-appearance]").await?;
    choose("[data-testid=text-size]", "15").await?;
    wait_for(
        "larger interface text",
        "getComputedStyle(document.body).fontSize === '15px'",
    )
    .await?;
    choose("[data-testid=text-size]", "13").await?;
    click("[data-testid=compact]").await?;
    wait_for(
        "compact rows",
        "document.documentElement.dataset.density === 'compact'",
    )
    .await?;
    click("[data-testid=compact]").await?;
    wait_for(
        "comfortable rows again",
        "document.documentElement.dataset.density === 'comfortable'",
    )
    .await?;
    click("[data-testid=settings-nav-syntax]").await?;
    choose("[data-testid=tab-width]", "8").await?;
    wait_for(
        "wider tabs",
        "document.documentElement.style.getPropertyValue('--tab') === '8'",
    )
    .await?;
    wait_until("the tab width saved", || {
        saved().contains("\"tab_width\": 8")
    })
    .await?;
    choose("[data-testid=tab-width]", "4").await?;
    click("[data-testid=highlight]").await?;
    wait_until("highlighting turned off and saved", || {
        saved().contains("\"highlight\": false")
    })
    .await?;
    click("[data-testid=highlight]").await?;
    wait_until("and on again", || saved().contains("\"highlight\": true")).await?;

    let git_config = || {
        std::env::var_os("GIT_CONFIG_GLOBAL")
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default()
    };
    click("[data-testid=settings-nav-git]").await?;
    wait_for(
        "the installed Git named",
        &text_has("[data-testid=git-version]", "Git 2"),
    )
    .await?;
    let typed =
        "el.value = 'Ada Lovelace'; el.dispatchEvent(new Event('change', { bubbles: true }))";
    on_element("[data-testid=git-name]", typed).await?;
    wait_until("the name written to Git's configuration", || {
        git_config().contains("name = Ada Lovelace")
    })
    .await?;
    choose("[data-testid=git-pull]", "rebase").await?;
    wait_until("the pull choice written", || {
        git_config().contains("rebase = true")
    })
    .await?;
    wait_for(
        "the page to show what Git now holds",
        "document.querySelector('[data-testid=git-pull]').value === 'rebase'",
    )
    .await?;
    choose("[data-testid=git-pull]", "").await?;
    wait_until("and cleared again", || {
        !git_config().contains("rebase = true")
    })
    .await?;
    click("[data-testid=settings-nav-editor]").await?;
    choose("[data-testid=editor-choice]", "Zed").await?;
    wait_until("the editor choice saved", || {
        saved().contains("\"editor\": \"Zed\"")
    })
    .await?;
    click("[data-testid=settings-nav-terminal]").await?;
    choose("[data-testid=terminal-choice]", "iTerm").await?;
    wait_until("the terminal choice saved", || {
        saved().contains("\"terminal\": \"iTerm\"")
    })
    .await?;
    click("[data-testid=settings-nav-notifications]").await?;
    choose("[data-testid=notify-minutes]", "15").await?;
    wait_until("the interval saved", || {
        saved().contains("\"notify_minutes\": 15")
    })
    .await?;
    click("[data-testid=notify-test]").await?;
    wait_until("the test notification sent", || {
        notified().contains("Notifications are working.")
    })
    .await?;
    // --- Sync: turn it on, watch a change push itself, pull another
    // machine's change, turn it off. The mock's backdoor stands in for the
    // repository on the user's GitHub.
    click("[data-testid=settings-nav-sync]").await?;
    wait_for(
        "sync explained before it is on",
        &text_has("[data-testid=sync-status]", "private repository"),
    )
    .await?;
    click("[data-testid=sync-enable]").await?;
    wait_for(
        "the first push to land",
        &text_has("[data-testid=sync-status]", "Pushed"),
    )
    .await?;
    wait_until("the repository created on GitHub", || {
        backdoor().contains("\"created\":true") || backdoor().contains("\"created\": true")
    })
    .await?;
    report("Settings sync turns on and pushes to the private repository");

    // A settings change pushes itself a moment later, no click needed.
    click("[data-testid=settings-nav-appearance]").await?;
    choose("[data-testid=theme]", "dark").await?;
    wait_until("the dark choice saved", || saved().contains("\"dark\"")).await?;
    wait_until("and pushed by itself", || backdoor().contains("dark")).await?;
    report("a settings change pushes itself a moment after it is made");

    // The other machine writes: the same payload back, only light, stamped
    // far in the future so it is plainly newer.
    let payload = backdoor_content().expect("the pushed payload is there to read back");
    let mut seeded: serde_json::Value =
        serde_json::from_str(&payload).expect("the payload is JSON");
    seeded["updated"] = serde_json::json!(4_000_000_000i64);
    seeded["machine"] = serde_json::json!("the other Mac");
    seeded["files"]["settings.json"]["theme"] = serde_json::json!("light");
    seed_backdoor(&seeded.to_string());
    click("[data-testid=settings-nav-sync]").await?;
    click("[data-testid=sync-now]").await?;
    wait_for(
        "the pull named as pulled",
        &text_has("[data-testid=sync-status]", "Pulled"),
    )
    .await?;
    wait_for(
        "the other machine's theme applied",
        "getComputedStyle(document.body).backgroundColor === 'rgb(248, 248, 248)'",
    )
    .await?;
    // Back to system, so nothing that follows is thrown by the light theme.
    click("[data-testid=settings-nav-appearance]").await?;
    choose("[data-testid=theme]", "").await?;
    wait_for(
        "the forced theme removed again",
        "!('theme' in document.documentElement.dataset)",
    )
    .await?;
    report("sync now pulls the other machine's settings and applies them");

    click("[data-testid=settings-nav-sync]").await?;
    click("[data-testid=sync-disable]").await?;
    wait_for("sync off again", &exists("[data-testid=sync-enable]")).await?;
    report("sync turns off");

    click("[data-testid=rail-repo]").await?;
    wait_for(
        "Back to leave Settings",
        &format!("!{}", exists("[data-testid=settings]")),
    )
    .await?;
    report(
        "Settings is a page with a left panel of thirteen sections, moved through by click or arrow keys",
    );

    let opened = || {
        std::env::var_os("MERGELINE_OPEN_LOG")
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default()
    };
    click("[data-testid=open-editor]").await?;
    wait_until("the repository sent to the chosen editor", || {
        opened()
            .lines()
            .any(|l| l.starts_with("Zed\t") && l.ends_with("/repo"))
    })
    .await?;
    click("[data-testid=open-terminal]").await?;
    wait_until("the repository sent to the chosen terminal", || {
        opened()
            .lines()
            .any(|l| l.starts_with("iTerm\t") && l.ends_with("/repo"))
    })
    .await?;
    click("[data-testid=change-row]").await?;
    click("[data-testid=open-file]").await?;
    wait_until("the selected file sent to the editor", || {
        opened()
            .lines()
            .any(|l| l.starts_with("Zed\t") && l.contains("/repo/"))
    })
    .await?;
    report("Editor and Terminal open the repository, and a file opens in the chosen editor");

    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: '/', metaKey: true })); return true;").await?;
    wait_for(
        "Help to open with Cmd+slash",
        &exists("[data-testid=guide]"),
    )
    .await?;
    wait_for(
        "its sections in the left panel",
        "document.querySelectorAll('[data-testid^=guide-nav-]').length >= 10",
    )
    .await?;
    wait_for(
        "the first section shown",
        &text_is("[data-testid=guide-page] > h2", "Getting started"),
    )
    .await?;
    click("[data-testid=guide-nav-1]").await?;
    wait_for(
        "the account setup steps",
        &text_has("[data-testid=guide-page]", "Install gh with Homebrew"),
    )
    .await?;
    press("[data-testid=guide-nav-1]", "ArrowDown").await?;
    wait_for(
        "the arrow key to move to the next section",
        &text_is(
            "[data-testid=guide-page] > h2",
            "Changes: staging and committing",
        ),
    )
    .await?;
    fill("[data-testid=guide-search]", "homebrew").await?;
    wait_for(
        "the search to keep only the section that mentions it",
        &count("[data-testid^=guide-nav-]", 1),
    )
    .await?;
    wait_for(
        "and show it",
        &text_is(
            "[data-testid=guide-page] > h2",
            "Connecting GitHub, GitLab and Bitbucket",
        ),
    )
    .await?;
    fill("[data-testid=guide-search]", "").await?;
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    wait_for(
        "Escape to leave Help",
        &format!("!{}", exists("[data-testid=guide]")),
    )
    .await?;
    click("[data-testid=open-guide]").await?;
    wait_for("the Help button to open it", &exists("[data-testid=guide]")).await?;
    click("[data-testid=rail-repo]").await?;
    wait_for(
        "Back to leave Help",
        &format!("!{}", exists("[data-testid=guide]")),
    )
    .await?;
    report("Help is a page with a left panel, arrow keys and a search");

    click("[data-testid=open-settings]").await?;
    fill("[data-testid=settings-search]", "rebase").await?;
    wait_for(
        "one setting found",
        &count("[data-testid=settings-result]", 1),
    )
    .await?;
    wait_for(
        "it names the setting and its section",
        &text_has("[data-testid=settings-result]", "How Pull combines changes"),
    )
    .await?;
    wait_for(
        "the panel lists only the section that holds it",
        &count("[role=tab][data-testid^=settings-nav-]", 1),
    )
    .await?;
    click("[data-testid=settings-result]").await?;
    wait_for(
        "the result opens its section",
        &text_is("[data-testid=settings-page] > h2", "Git"),
    )
    .await?;
    wait_for(
        "the search cleared and all sections back",
        &count("[role=tab][data-testid^=settings-nav-]", 13),
    )
    .await?;
    fill("[data-testid=settings-search]", "dark").await?;
    press("[data-testid=settings-search]", "Enter").await?;
    wait_for(
        "Enter opens the first result",
        &text_is("[data-testid=settings-page] > h2", "Appearance"),
    )
    .await?;
    fill("[data-testid=settings-search]", "zzzz").await?;
    wait_for(
        "nothing found says so",
        &text_has("[data-testid=settings-results]", "No setting matches"),
    )
    .await?;
    fill("[data-testid=settings-search]", "").await?;
    click("[data-testid=rail-repo]").await?;
    report("Settings can be searched; a result opens its section");
    Ok(())
}

/// Picks an option of a `<select>` the way a user's change event would.
async fn choose(selector: &str, value: &str) -> Step {
    let action =
        format!("el.value = {value:?}; el.dispatchEvent(new Event('change', {{ bubbles: true }}))");
    on_element(selector, &action).await
}

fn text_is(selector: &str, expected: &str) -> String {
    format!("document.querySelector({selector:?})?.textContent.trim() === {expected:?}")
}

fn text_has(selector: &str, part: &str) -> String {
    format!("(document.querySelector({selector:?})?.textContent ?? '').includes({part:?})")
}

/// The review screen, against the stand-in forge that `scripts/e2e.sh` starts.
async fn review_steps(report: &mut impl FnMut(&str)) -> Step {
    let request = |label: &str| format!("[data-testid=request-row][data-id={label:?}]");
    let rows = "[data-testid=request-row]";
    let panel_threads = "[data-testid=line-panel] [data-testid=thread]";

    click("[data-testid=open-reviews]").await?;
    if let Err(why) = wait_for("five open requests from three forges", &count(rows, 5)).await {
        let seen = js("return document.querySelector('.app').innerText.slice(0, 600);").await?;
        return Err(format!("{why}; the screen shows: {seen}"));
    }
    wait_for(
        "all three accounts signed in",
        &count("[data-testid=account]", 3),
    )
    .await?;
    wait_for(
        "the GitLab approval shown in the list",
        &text_is(
            &format!("{} [data-testid=reviewed-tag]", request("group/app!2")),
            "Approved",
        ),
    )
    .await?;
    wait_for(
        "the approval drawn in the approved colour, not the accent",
        "(() => { const tag = document.querySelector('[data-testid=reviewed-tag]'); \
         const want = getComputedStyle(document.documentElement).getPropertyValue('--approved').trim(); \
         const probe = document.createElement('span'); probe.style.color = want; document.body.append(probe); \
         const same = getComputedStyle(tag).color === getComputedStyle(probe).color; probe.remove(); return same; })()",
    )
    .await?;
    report("the inbox lists open requests from GitHub, GitLab and Bitbucket");

    choose("[data-testid=filter-review]", "waiting").await?;
    wait_for("four requests not reviewed", &count(rows, 4)).await?;
    choose("[data-testid=filter-author]", "others").await?;
    wait_for("the two requests waiting on me", &count(rows, 2)).await?;
    wait_for("it to be the pull request", &exists(&request("acme/app#7"))).await?;
    choose("[data-testid=filter-review]", "reviewed").await?;
    wait_for("the one I approved", &exists(&request("group/app!2"))).await?;
    choose("[data-testid=filter-author]", "mine").await?;
    wait_for("nothing of mine that I reviewed", &count(rows, 0)).await?;
    choose("[data-testid=filter-review]", "any").await?;
    wait_for("my two requests", &count(rows, 2)).await?;
    choose("[data-testid=filter-author]", "any").await?;
    wait_for("all five again", &count(rows, 5)).await?;
    report("the review-state and author filters narrow the list and combine");

    click(&request("acme/app#7")).await?;
    wait_for(
        "the pull request's title",
        &text_is("[data-testid=request-title]", "Add search"),
    )
    .await?;
    wait_for(
        "its checks",
        &text_is("[data-testid=checks]", "Checks: 1 passed, 1 failed"),
    )
    .await?;
    wait_for(
        "its two threads",
        &count("[data-testid=conversation] [data-testid=thread]", 2),
    )
    .await?;
    wait_for(
        "the description's Markdown rendered",
        &text_is("[data-testid=prose] strong", "search"),
    )
    .await?;
    wait_for("a web link kept", "document.querySelector('[data-testid=prose] a')?.getAttribute('href') === 'https://example.test/docs'").await?;
    wait_for(
        "only that one link",
        &count(
            "[data-testid=conversation] .card:first-child [data-testid=prose] a:not(.md-image)",
            1,
        ),
    )
    .await?;
    wait_for("raw HTML shown as text, not as an element", "!document.querySelector('[data-testid=prose] img') && document.querySelector('[data-testid=prose]').textContent.includes('<img src=x')").await?;
    if js("return document.title;").await? == Value::String("pwned".to_string()) {
        return Err("HTML from a description ran in the page".to_string());
    }
    report("opening a pull request shows its details, checks and conversation");

    // The image is a marked link until it is clicked; the click fetches it
    // and swaps the picture in.
    wait_for(
        "the image as a marked link, not yet loaded",
        &exists("[data-testid=prose] a.md-image[data-src^='http://127.0.0.1']"),
    )
    .await?;
    if js("return !!document.querySelector('[data-testid=prose] img')").await? == Value::Bool(true)
    {
        return Err("an image loaded without being clicked".to_string());
    }
    click("[data-testid=prose] a.md-image").await?;
    wait_for(
        "the clicked image swapped in",
        &exists("[data-testid=prose] img.md-image-loaded"),
    )
    .await?;
    wait_for(
        "the picture itself",
        "document.querySelector('[data-testid=prose] img.md-image-loaded')?.src.startsWith('data:image/png;base64,')",
    )
    .await?;
    report("an image in a description loads only when clicked");

    wait_for(
        "an Approve button",
        &text_is("[data-testid=approve]", "Approve"),
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "the approval to show",
        &text_is("[data-testid=approve]", "Revoke my approval"),
    )
    .await?;
    wait_for(
        "my name among the approvers",
        &text_is("[data-testid=approvers]", "Approved by me"),
    )
    .await?;
    wait_for(
        "the list to mark it reviewed",
        &exists(&format!(
            "{} [data-testid=reviewed-tag]",
            request("acme/app#7")
        )),
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "the approval revoked",
        &text_is("[data-testid=approve]", "Approve"),
    )
    .await?;
    wait_for(
        "no approvers",
        &text_is("[data-testid=approvers]", "No approvals yet"),
    )
    .await?;
    report("approve and revoke on GitHub update the request and the list");

    fill("[data-testid=comment-box]", "Looks good to me.").await?;
    click("[data-testid=comment-send]").await?;
    wait_for(
        "the new comment in the conversation",
        &count("[data-testid=conversation] [data-testid=thread]", 3),
    )
    .await?;
    wait_for(
        "the comment box cleared",
        "document.querySelector('[data-testid=comment-box]').value === ''",
    )
    .await?;
    wait_for(
        "the comment's text",
        &text_has("[data-testid=conversation]", "Looks good to me."),
    )
    .await?;
    report("a comment on the request is posted and appears");

    fill("[data-testid=comment-box]", "refuse this").await?;
    click("[data-testid=comment-send]").await?;
    wait_for(
        "the refusal explained in plain words",
        &text_is(
            "[data-testid=review-notice] .notice",
            "Problem: The comment was not added. Body is too long.",
        ),
    )
    .await?;
    wait_for(
        "the text kept for another try",
        "document.querySelector('[data-testid=comment-box]').value === 'refuse this'",
    )
    .await?;
    fill("[data-testid=comment-box]", "").await?;
    report("a refused comment says what failed and why, and keeps the text");

    fill("[data-testid=comment-box]", "Please rename this first.").await?;
    click("[data-testid=comment-changes]").await?;
    wait_for(
        "the review sent",
        &text_has("[data-testid=review-notice]", "Changes requested."),
    )
    .await?;
    wait_for(
        "the request to say who asked for changes",
        &text_is("[data-testid=changes-requested]", "Changes requested by me"),
    )
    .await?;
    wait_for(
        "the review's text in the conversation",
        &text_has("[data-testid=conversation]", "Please rename this first."),
    )
    .await?;
    report("a review asking for changes is sent from the comment box on GitHub");

    // Phase 3: the agent beside the review. Summarize opens the chat panel
    // and streams there; Draft streams into the comment box but never sends
    // itself — the thread count must not move until the user presses Send.
    click("[data-testid=summarize-ai]").await?;
    wait_for(
        "the chat open beside the review",
        "document.querySelector('[data-testid=agent-screen]') !== null && document.querySelector('.reviews') !== null",
    )
    .await?;
    wait_for(
        "the short question in the conversation",
        &text_has(
            "[data-testid=chat-user]",
            "Summarize acme/app#7: Add search",
        ),
    )
    .await?;
    wait_for(
        "the summary streaming in",
        &text_has("[data-testid=chat-agent]", "Fake answer"),
    )
    .await?;
    report("Summarize opens the chat beside the review and streams the request's summary");

    let threads_before = js(
        "return document.querySelectorAll('[data-testid=conversation] [data-testid=thread]').length;",
    )
    .await?;
    click("[data-testid=draft-ai]").await?;
    wait_for(
        "the draft streaming into the comment box",
        "document.querySelector('[data-testid=comment-box]').value.includes('Fake answer')",
    )
    .await?;
    wait_for(
        "the drafting to finish",
        &text_is("[data-testid=draft-ai]", "Draft"),
    )
    .await?;
    let threads_after = js(
        "return document.querySelectorAll('[data-testid=conversation] [data-testid=thread]').length;",
    )
    .await?;
    if threads_before != threads_after {
        return Err("the draft posted itself: the thread count moved without Send".to_string());
    }
    report("Draft streams a review comment into the box and never posts it itself");

    // Leave nothing behind: the box emptied, the conversation reset so the
    // agent steps still count from the first turn, the panel closed.
    fill("[data-testid=comment-box]", "").await?;
    click("[data-testid=new-conversation]").await?;
    click("[data-testid=toggle-agent]").await?;
    wait_for(
        "the chat closed",
        &format!("!{}", exists("[data-testid=agent-screen]")),
    )
    .await?;

    click("[data-testid=pane-files]").await?;
    wait_for("the request's diff", &exists(".diff-window .row.added")).await?;
    wait_for(
        "a mark on the commented line",
        &text_is(".diff-window .row.added [data-testid=thread-mark]", "1"),
    )
    .await?;
    click(".diff-window .row.added").await?;
    wait_for(
        "the line named in the panel",
        &text_is("[data-testid=line-place]", "src/a.rs:2"),
    )
    .await?;
    wait_for("the line's thread in the panel", &count(panel_threads, 1)).await?;
    fill("[data-testid=reply-box]", "Renamed.").await?;
    click("[data-testid=reply-send]").await?;
    wait_for(
        "the reply in the thread",
        &text_has(panel_threads, "Renamed."),
    )
    .await?;
    wait_for(
        "the mark to count the reply",
        &text_is(".diff-window .row.added [data-testid=thread-mark]", "2"),
    )
    .await?;
    fill("[data-testid=line-comment-box]", "One more thought.").await?;
    click("[data-testid=line-comment-send]").await?;
    wait_for("a second thread on the line", &count(panel_threads, 2)).await?;
    wait_for(
        "the mark to count it",
        &text_is(".diff-window .row.added [data-testid=thread-mark]", "3"),
    )
    .await?;
    let toggle = "[data-testid=line-panel] [data-testid=resolve-thread]";
    wait_for(
        "a resolve button on the thread GitHub can resolve",
        &text_is(toggle, "Resolve thread"),
    )
    .await?;
    wait_for("and none on the thread it did not list", &count(toggle, 1)).await?;
    click(toggle).await?;
    wait_for(
        "the thread marked resolved",
        &exists("[data-testid=line-panel] [data-testid=resolved-tag]"),
    )
    .await?;
    wait_for(
        "the button now reopens it",
        &text_is(toggle, "Reopen thread"),
    )
    .await?;
    click(toggle).await?;
    wait_for("the thread reopened", &text_is(toggle, "Resolve thread")).await?;
    report("line comments show on their line; replying, commenting and resolving a thread work");

    let viewed_file = || {
        std::env::var_os("MERGELINE_CONFIG_DIR")
            .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join("viewed.json")).ok())
            .unwrap_or_default()
    };
    let viewed_count = |text: &str| text_is("[data-testid=viewed-count]", text);
    wait_for("nothing viewed yet", &viewed_count("0 / 1 files viewed")).await?;
    click("[data-testid=viewed-box]").await?;
    wait_for(
        "the file counted as viewed",
        &viewed_count("1 / 1 files viewed"),
    )
    .await?;
    wait_for(
        "the mark on the file's header",
        &exists(".diff-window [data-testid=viewed-tag]"),
    )
    .await?;
    wait_until("the mark saved", || viewed_file().contains("src/a.rs")).await?;
    press("#diff-scroll", "v").await?;
    wait_for("v to clear the mark", &viewed_count("0 / 1 files viewed")).await?;
    press("#diff-scroll", "v").await?;
    wait_for("v to set it again", &viewed_count("1 / 1 files viewed")).await?;
    report("a file can be marked viewed by its box or the v key, and the mark is saved");

    let earlier = "1".repeat(40);
    wait_for(
        "an earlier point to compare with",
        &count("[data-testid=showing] option", 2),
    )
    .await?;
    choose("[data-testid=showing]", &earlier).await?;
    wait_for(
        "the smaller diff since that commit",
        &text_has(".diff-window .row.removed .code", "search(\"x\")"),
    )
    .await?;
    wait_for(
        "the comments still on their lines while comparing",
        &text_is(".diff-window .row.added [data-testid=thread-mark]", "3"),
    )
    .await?;
    click(".diff-window .row.added").await?;
    wait_for("the line's threads readable", &count(panel_threads, 2)).await?;
    if js("return !!document.querySelector('[data-testid=line-comment-box]');").await?
        == Value::Bool(true)
    {
        return Err("a comment box while comparing: its numbers are not the forge's".to_string());
    }
    wait_for(
        "the reason shown",
        &text_has(
            "[data-testid=viewed-count]",
            "Comparing with an earlier version",
        ),
    )
    .await?;
    choose("[data-testid=showing]", "").await?;
    wait_for(
        "all changes again, with their comments",
        &exists(".diff-window [data-testid=thread-mark]"),
    )
    .await?;
    wait_for("the viewed mark kept", &viewed_count("1 / 1 files viewed")).await?;
    report("the diff can be narrowed to what changed since an earlier commit, and back");

    click(&request("group/app!2")).await?;
    wait_for(
        "the merge request's title",
        &text_is("[data-testid=request-title]", "Fix the log line"),
    )
    .await?;
    wait_for(
        "its standing approval",
        &text_is("[data-testid=approve]", "Revoke my approval"),
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "the approval revoked",
        &text_is("[data-testid=approve]", "Approve"),
    )
    .await?;
    wait_for(
        "the list to drop the mark",
        &format!(
            "!{}",
            exists(&format!(
                "{} [data-testid=reviewed-tag]",
                request("group/app!2")
            ))
        ),
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "approved again",
        &text_is("[data-testid=approve]", "Revoke my approval"),
    )
    .await?;
    report("approve and revoke on GitLab update the request and the list");

    wait_for(
        "the merge request's diff",
        &exists(".diff-window .row.removed"),
    )
    .await?;
    click(".diff-window .row.removed").await?;
    wait_for(
        "the removed line named, on the old side",
        &text_is("[data-testid=line-place]", "main.go:2 (old side)"),
    )
    .await?;
    fill("[data-testid=line-comment-box]", "Why drop this?").await?;
    click("[data-testid=line-comment-send]").await?;
    wait_for("the thread on the removed line", &count(panel_threads, 1)).await?;
    wait_for(
        "its mark",
        &text_is(".diff-window .row.removed [data-testid=thread-mark]", "1"),
    )
    .await?;
    let toggle = "[data-testid=line-panel] [data-testid=resolve-thread]";
    click(toggle).await?;
    wait_for(
        "the merge request's thread marked resolved",
        &exists("[data-testid=line-panel] [data-testid=resolved-tag]"),
    )
    .await?;
    click(toggle).await?;
    wait_for(
        "and reopened",
        &format!(
            "!{}",
            exists("[data-testid=line-panel] [data-testid=resolved-tag]")
        ),
    )
    .await?;
    click("[data-testid=pane-conversation]").await?;
    wait_for(
        "the merge request's comment box",
        &exists("[data-testid=comment-send]"),
    )
    .await?;
    if js("return !!document.querySelector('[data-testid=comment-changes]');").await?
        == Value::Bool(true)
    {
        return Err("Request changes is offered on GitLab, where it is not supported".to_string());
    }
    click("[data-testid=pane-files]").await?;
    wait_for("the diff again", &exists(".diff-window .row.removed")).await?;
    report(
        "a comment on a removed line lands on the old side of a merge request, and its thread resolves",
    );

    let old_head = "d".repeat(40);
    wait_for(
        "the merge request's stored version",
        &text_has("[data-testid=showing]", "Version 1"),
    )
    .await?;
    choose("[data-testid=showing]", &old_head).await?;
    wait_for(
        "what changed since that push",
        &text_has(".diff-window .row.removed .code", "newer log"),
    )
    .await?;
    wait_for(
        "the old-side comment kept off the comparison",
        &format!("!{}", exists(".diff-window [data-testid=thread-mark]")),
    )
    .await?;
    choose("[data-testid=showing]", "").await?;
    wait_for(
        "the whole merge request again",
        &text_has(".diff-window .row.removed .code", "old log"),
    )
    .await?;
    report("a merge request can be compared with a version GitLab stored at an earlier push");

    click(&request("team/mobile#3")).await?;
    click("[data-testid=pane-conversation]").await?;
    wait_for(
        "the Bitbucket pull request's title",
        &text_is("[data-testid=request-title]", "Dark mode"),
    )
    .await?;
    wait_for(
        "its checks, pending ones running",
        &text_is("[data-testid=checks]", "Checks: 1 passed, 1 running"),
    )
    .await?;
    wait_for(
        "its two threads",
        &count("[data-testid=conversation] [data-testid=thread]", 2),
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "the approval shown",
        &text_is("[data-testid=approve]", "Revoke my approval"),
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "the approval revoked",
        &text_is("[data-testid=approve]", "Approve"),
    )
    .await?;
    report("approve and revoke on Bitbucket update the request");

    fill("[data-testid=comment-box]", "Please fix the palette first.").await?;
    click("[data-testid=comment-changes]").await?;
    wait_for(
        "the review sent",
        &text_has("[data-testid=review-notice]", "Changes requested."),
    )
    .await?;
    wait_for(
        "the request to say who asked",
        &text_is("[data-testid=changes-requested]", "Changes requested by me"),
    )
    .await?;
    wait_for(
        "the review's words in the conversation",
        &text_has(
            "[data-testid=conversation]",
            "Please fix the palette first.",
        ),
    )
    .await?;
    report("a review asking for changes is sent from the comment box on Bitbucket");

    click("[data-testid=pane-files]").await?;
    wait_for(
        "the Bitbucket pull request's diff",
        &exists(".diff-window .row.added"),
    )
    .await?;
    wait_for(
        "a mark on the commented line",
        &text_is(".diff-window .row.added [data-testid=thread-mark]", "1"),
    )
    .await?;
    click(".diff-window .row.added").await?;
    wait_for(
        "the line named in the panel",
        &text_is("[data-testid=line-place]", "src/style.rs:2"),
    )
    .await?;
    fill("[data-testid=reply-box]", "Will do.").await?;
    click("[data-testid=reply-send]").await?;
    wait_for(
        "the reply in the thread",
        &text_has(panel_threads, "Will do."),
    )
    .await?;
    let toggle = "[data-testid=line-panel] [data-testid=resolve-thread]";
    click(toggle).await?;
    wait_for(
        "the thread marked resolved",
        &exists("[data-testid=line-panel] [data-testid=resolved-tag]"),
    )
    .await?;
    click(toggle).await?;
    wait_for("the thread reopened", &text_is(toggle, "Resolve thread")).await?;
    report("line comments on Bitbucket reply and resolve like the other forges");

    let first_push = "d".repeat(12);
    wait_for(
        "an earlier commit to compare with",
        &count("[data-testid=showing] option", 2),
    )
    .await?;
    choose("[data-testid=showing]", &first_push).await?;
    wait_for(
        "what changed since that commit",
        &text_has(".diff-window .row.removed .code", "dark = false"),
    )
    .await?;
    wait_for(
        "the comment still on its line, reply counted",
        &text_is(".diff-window .row.added [data-testid=thread-mark]", "2"),
    )
    .await?;
    choose("[data-testid=showing]", "").await?;
    wait_for(
        "the whole pull request again",
        &exists(".diff-window .row.added"),
    )
    .await?;
    report("a Bitbucket pull request can be compared with an earlier commit");

    click("[data-testid=rail-repo]").await?;
    wait_for(
        "the repository screen",
        &exists("[data-testid=branch-button]"),
    )
    .await?;
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: '3', metaKey: true })); return true;").await?;
    wait_for(
        "Cmd+3 to reopen the reviews",
        &exists("[data-testid=inbox]"),
    )
    .await?;
    wait_for(
        "the open request kept",
        &text_is("[data-testid=request-title]", "Dark mode"),
    )
    .await?;
    report("Back returns to the repository; Cmd+3 reopens the reviews where they were");

    let noted = || {
        std::env::var_os("MERGELINE_CONFIG_DIR")
            .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join("notified.json")).ok())
            .unwrap_or_default()
    };
    click("[data-testid=rail-repo]").await?;
    wait_until("the first look to take note of what is waiting", || {
        noted().contains("github.com/acme/app#7")
    })
    .await?;
    if notified().contains("Review requested") {
        return Err("a request that was already waiting was announced".to_string());
    }
    let trigger =
        std::env::var_os("MERGELINE_E2E_TRIGGER").ok_or("MERGELINE_E2E_TRIGGER is not set")?;
    std::fs::write(trigger, "").map_err(|e| e.to_string())?;
    wait_until("a notification for the new request", || {
        notified().contains("Review requested\tacme/app#11 · cy\tNeeds your eyes")
    })
    .await?;
    wait_for(
        "a count on the Reviews button",
        &text_is("[data-testid=review-badge]", "1"),
    )
    .await?;
    tokio::time::sleep(Duration::from_secs(3)).await;
    if notified().matches("Needs your eyes").count() != 1 {
        return Err("the same request was announced more than once".to_string());
    }
    click("[data-testid=open-reviews]").await?;
    wait_for(
        "the new request in the inbox",
        &exists(&request("acme/app#11")),
    )
    .await?;
    click("[data-testid=rail-repo]").await?;
    wait_for(
        "the count cleared once Reviews was opened",
        &format!("!{}", exists("[data-testid=review-badge]")),
    )
    .await?;
    report(
        "a new request naming me as reviewer is announced once and counted on the Reviews button",
    );

    // The notification carries which request it is about, and a click on it
    // leaves that word where the app looks: the app then opens the request.
    if !notified().contains("Needs your eyes\tgithub.com/acme/app#11") {
        return Err(format!(
            "the notification does not say which request it is about: {}",
            notified()
        ));
    }
    let word = std::env::var_os("MERGELINE_CONFIG_DIR")
        .map(|dir| Path::new(&dir).join("notification-click"))
        .ok_or("MERGELINE_CONFIG_DIR is not set")?;
    std::fs::write(&word, "github.com/acme/app#7").map_err(|e| e.to_string())?;
    wait_for(
        "the reviews, with the request the notification was about",
        &format!(
            "{} && {}",
            exists("[data-testid=inbox]"),
            text_is("[data-testid=request-title]", "Add search")
        ),
    )
    .await?;
    wait_until("the click acted on once, its word taken away", || {
        !word.exists()
    })
    .await?;
    // One for a request that is gone says so, and opens nothing else.
    std::fs::write(&word, "github.com/acme/app#404").map_err(|e| e.to_string())?;
    wait_for(
        "word that the request is no longer open",
        &text_has("[data-testid=review-notice]", "no longer open"),
    )
    .await?;
    click("[data-testid=rail-repo]").await?;
    report("a clicked notification opens the request it was about");
    Ok(())
}

/// Runs the check against the repository that is open, prints one line per
/// step, and exits with 0 only if every step passed.
pub async fn run(state: AppState) {
    let Some(repo) = state
        .repo
        .peek()
        .as_ref()
        .map(|repo| repo.root().to_path_buf())
    else {
        println!("FAILED - no repository is open");
        std::process::exit(1);
    };
    let mut passed = 0;
    let outcome = steps(repo, &mut |what| {
        passed += 1;
        println!("ok {passed} - {what}");
    })
    .await;
    match outcome {
        Ok(()) => {
            println!("all {passed} steps passed");
            std::process::exit(0);
        }
        Err(why) => {
            println!("FAILED at step {} - {why}", passed + 1);
            std::process::exit(1);
        }
    }
}

/// A read-only look at the Reviews screen with the machine's real sign-ins:
/// opens it, waits for the inbox, and prints the accounts and the requests
/// the page shows. Run with `MERGELINE_PROBE=reviews`. Posts nothing.
pub async fn probe_reviews() {
    let shown = async {
        click("[data-testid=open-reviews]").await?;
        for _ in 0..600 {
            let done = js("return !!document.querySelector('[data-testid=account]') \
                && document.querySelector('[data-testid=review-refresh]').textContent.trim() === 'Refresh';")
            .await?;
            if done == Value::Bool(true) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        js("return { \
            accounts: [...document.querySelectorAll('[data-testid=account]')].map((el) => el.textContent.trim()), \
            requests: [...document.querySelectorAll('[data-testid=request-row]')].map((el) => el.dataset.id + ' | ' + el.querySelector('.request-tags').textContent.trim()), \
            notice: document.querySelector('[data-testid=review-notice]').textContent.trim(), \
        };")
        .await
    }
    .await;
    match shown {
        Ok(value) => println!(
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_default()
        ),
        Err(why) => println!("probe failed: {why}"),
    }
    std::process::exit(0);
}

/// Opens Settings and prints each account row's state and the button it
/// offers. Run with `MERGELINE_PROBE=accounts`; changes nothing.
pub async fn probe_accounts() {
    let shown = async {
        click("[data-testid=open-settings]").await?;
        click("[data-testid=settings-nav-accounts]").await?;
        wait_for(
            "every account to be checked",
            "[...document.querySelectorAll('[data-testid=account-row]')].length === 3 \
             && [...document.querySelectorAll('[data-testid=account-row]')].every((row) => row.dataset.state !== 'unknown')",
        )
        .await?;
        js("return [...document.querySelectorAll('[data-testid=account-row]')].map((row) => \
            `${row.dataset.kind}: ${row.dataset.state} | ${row.querySelector('button')?.textContent.trim() ?? 'no button'}`);")
        .await
    }
    .await;
    match shown {
        Ok(Value::Array(rows)) => rows
            .iter()
            .for_each(|row| println!("{}", row.as_str().unwrap_or_default())),
        Ok(other) => println!("{other}"),
        Err(why) => println!("probe failed: {why}"),
    }
    std::process::exit(0);
}

/// Shows one notification through the real path, for checking what the
/// system does with it. Run with `MERGELINE_PROBE=notify`.
pub async fn probe_notify() {
    let result = crate::platform::notify(
        "Universal Git Desktop",
        "Review requested",
        "octocat asked you to review a request.",
        // With a request named, a click on it should open that request.
        std::env::var("MERGELINE_PROBE_REQUEST").ok().as_deref(),
    );
    println!("notify probe: {result:?}");
    std::process::exit(0);
}

/// Opens the sign-in script in a terminal window, for checking that it
/// opens and asks its questions. Run with `MERGELINE_PROBE=signin`.
pub async fn probe_signin() {
    let result = mergeline_forge::setup::find_tool("gh").map_or_else(
        || {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "gh is not installed",
            ))
        },
        |gh| {
            crate::platform::run_in_terminal(
                "probe-signin",
                &mergeline_forge::setup::sign_in_script(
                    mergeline_core::review::ForgeKind::GitHub,
                    &gh,
                    "github.com",
                ),
            )
        },
    );
    println!("signin probe: {result:?}");
    std::process::exit(0);
}

/// Opens the repository in the chosen editor and terminal, for checking
/// the launches by hand. Run with `MERGELINE_PROBE=open`.
pub async fn probe_open() {
    let prefs = crate::platform::prefs();
    let editor = crate::platform::chosen_app(crate::platform::EDITORS, &prefs.editor);
    let terminal = crate::platform::chosen_app(crate::platform::TERMINALS, &prefs.terminal);
    println!("editor: {editor:?} terminal: {terminal:?}");
    let here = std::env::current_dir().unwrap_or_default();
    for app in [editor, terminal].into_iter().flatten() {
        println!("{app}: {:?}", crate::platform::open_in_app(app, &here));
    }
    std::process::exit(0);
}

/// Prints what the Sync section shows after turning sync on, for diagnosing
/// the round trip by hand.
pub async fn probe_sync() {
    click("[data-testid=open-settings]").await.ok();
    click("[data-testid=settings-nav-sync]").await.ok();
    click("[data-testid=sync-enable]").await.ok();
    tokio::time::sleep(std::time::Duration::from_secs(8)).await;
    let shown = js(
        "return document.querySelector('[data-testid=sync-status]')?.textContent ?? 'no status';",
    )
    .await;
    println!("sync probe: {shown:?}");
    std::process::exit(0);
}

/// The spotlight is placed on the element with `testid`: it covers it, with
/// no more than a few pixels of room around it. Where it is told to be is
/// what is compared, not where its glide has got to: a window that is
/// covered or on another desktop does not advance animations, and the check
/// must not depend on being watched.
fn spotlit(testid: &str) -> String {
    format!(
        "(() => {{ const spot = document.querySelector('[data-testid=tour-spot]'); \
         const r = [...document.querySelectorAll('[data-testid={testid}]')].find((e) => e.getBoundingClientRect().width > 0)?.getBoundingClientRect(); \
         if (!spot || !r || !spot.style.width) return false; \
         const s = {{ left: parseFloat(spot.style.left), top: parseFloat(spot.style.top), \
           width: parseFloat(spot.style.width), height: parseFloat(spot.style.height) }}; \
         return s.left <= r.left + 3 && s.top <= r.top + 3 \
           && s.left + s.width >= r.right - 3 && s.top + s.height >= r.bottom - 3 \
           && s.width - r.width <= 14 && s.height - r.height <= 14; }})()"
    )
}

/// The guided tour: it runs in a demo repository, moves between screens on
/// its own, and leaves everything of the user's as it was.
async fn tour_steps(repo: &Path, report: &mut impl FnMut(&str)) -> Step {
    let before = git(repo, &["status", "--porcelain"]);
    let recent = || {
        std::env::var_os("MERGELINE_CONFIG_DIR")
            .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join("recent.json")).ok())
            .unwrap_or_default()
    };
    click("[data-testid=open-guide]").await?;
    click("[data-testid=tour-start]").await?;
    wait_for("the tour's card", &exists("[data-testid=tour-card]")).await?;
    wait_for(
        "the first stop",
        &text_is("[data-testid=tour-title]", "Everything starts on the left"),
    )
    .await?;
    if let Err(why) = wait_for("the spotlight on the rail", &spotlit("rail")).await {
        // What the page says of itself, so a failure here explains itself.
        let seen = js("const t = document.querySelector('.tour'); const s = t?.querySelector('.tour-spot'); \
            const r = s?.getBoundingClientRect(); const rail = document.querySelector('[data-testid=rail]')?.getBoundingClientRect(); \
            return JSON.stringify({ visibility: document.visibilityState, focus: document.hasFocus(), \
              found: t?.dataset.found, seen: t?.dataset.seen, step: t?.dataset.step, \
              style: s ? [s.style.left, s.style.top, s.style.width, s.style.height] : null, \
              spot: r ? [r.left, r.top, r.width, r.height] : null, \
              rail: rail ? [rail.left, rail.top, rail.width, rail.height] : null });")
        .await?;
        return Err(format!("{why}; the page says: {seen}"));
    }
    wait_for("the count", &text_has("[data-testid=tour-count]", "1 of ")).await?;
    report("the tour starts from Help with the spotlight on the rail");

    for _ in 0..3 {
        click("[data-testid=tour-next]").await?;
    }
    wait_for(
        "the stop about changes",
        &text_is("[data-testid=tour-title]", "What you changed"),
    )
    .await?;
    wait_for(
        "the demo repository opened by the tour",
        &text_has("[data-testid=repo-button]", "book-store"),
    )
    .await?;
    wait_for("the spotlight on the file lists", &spotlit("file-lists")).await?;
    wait_until("the demo kept out of the recent list", || {
        !recent().contains("universal-git-desktop-tour")
    })
    .await?;
    report("Next moves the tour on, into a demo repository that is not remembered");

    press("[data-testid=tour-next]", "ArrowRight").await?;
    wait_for(
        "the arrow key to move on",
        &text_is("[data-testid=tour-title]", "Stage just part of a file"),
    )
    .await?;
    press("[data-testid=tour-next]", "ArrowLeft").await?;
    wait_for(
        "and back",
        &text_is("[data-testid=tour-title]", "What you changed"),
    )
    .await?;
    // Play walks on by itself; any move of the user's pauses it.
    click("[data-testid=tour-play]").await?;
    wait_for(
        "auto-play to reach the next stop",
        &text_is("[data-testid=tour-title]", "Stage just part of a file"),
    )
    .await?;
    click("[data-testid=tour-back]").await?;
    wait_for(
        "Back to pause it",
        &text_is("[data-testid=tour-play]", "Play"),
    )
    .await?;
    wait_for(
        "and step back",
        &text_is("[data-testid=tour-title]", "What you changed"),
    )
    .await?;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    wait_for(
        "paused, it stays",
        &text_is("[data-testid=tour-title]", "What you changed"),
    )
    .await?;
    report("Play walks through the tour by itself until the user moves");

    // A click on the dimmed screen presses nothing underneath.
    click("[data-testid=tour]").await?;
    wait_for("the tour still showing", &exists("[data-testid=tour-card]")).await?;
    report("arrow keys move through the tour; a click on the screen presses nothing");

    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    wait_for(
        "Escape to end the tour",
        &format!("!{}", exists("[data-testid=tour]")),
    )
    .await?;
    wait_for(
        "Help back, where the tour began",
        &exists("[data-testid=guide]"),
    )
    .await?;
    click("[data-testid=rail-repo]").await?;
    wait_for(
        "the user's own repository back",
        &format!(
            "{} && !{}",
            text_has("[data-testid=repo-button]", "repo"),
            text_has("[data-testid=repo-button]", "book-store")
        ),
    )
    .await?;
    let after = git(repo, &["status", "--porcelain"]);
    if before != after {
        return Err(format!(
            "the tour changed the repository: {before:?} became {after:?}"
        ));
    }
    wait_until("the demo removed", || {
        !std::env::temp_dir()
            .join("universal-git-desktop-tour")
            .exists()
    })
    .await?;
    report("ending the tour puts everything back and leaves the repository untouched");

    // One chapter's part of the tour, from its Show me button.
    click("[data-testid=open-guide]").await?;
    on_element(
        "[data-testid=guide]",
        "[...document.querySelectorAll('[data-testid^=guide-nav-]')].find((b) => b.textContent === 'Syncing settings').click()",
    )
    .await?;
    click("[data-testid=tour-chapter]").await?;
    wait_for(
        "just the chapter's stop",
        &format!(
            "{} && {}",
            text_is("[data-testid=tour-count]", "1 of 1"),
            text_is("[data-testid=tour-title]", "The same settings on every Mac")
        ),
    )
    .await?;
    wait_for(
        "Settings at Sync behind it",
        &text_is("[data-testid=settings-page] > h2", "Sync"),
    )
    .await?;
    wait_for("the spotlight on the Sync section", &spotlit("sync")).await?;
    wait_for(
        "Finish on the last stop",
        &text_is("[data-testid=tour-next]", "Finish"),
    )
    .await?;
    click("[data-testid=tour-next]").await?;
    wait_for(
        "Finish to end it, back in Help",
        &format!(
            "!{} && {}",
            exists("[data-testid=tour]"),
            exists("[data-testid=guide]")
        ),
    )
    .await?;
    report("a Help chapter's Show me plays just its part of the tour");

    // A stop whose button is not on the screen says so in the middle.
    on_element(
        "[data-testid=guide]",
        "[...document.querySelectorAll('[data-testid^=guide-nav-]')].find((b) => b.textContent === 'Reviewing a request').click()",
    )
    .await?;
    click("[data-testid=tour-chapter]").await?;
    wait_for(
        "the stop told it has nothing to point at",
        "document.querySelector('[data-testid=tour]')?.dataset.found === 'false'",
    )
    .await?;
    wait_for(
        "and saying what to do instead",
        "getComputedStyle(document.querySelector('[data-testid=tour-missing]')).display !== 'none'",
    )
    .await?;
    click("[data-testid=tour-end]").await?;
    wait_for(
        "End tour to end it",
        &format!("!{}", exists("[data-testid=tour]")),
    )
    .await?;
    report("a stop whose button is not showing explains instead of stalling");

    // Home offers the tour once; either answer retires the offer.
    click("[data-testid=rail-home]").await?;
    wait_for("the offer on Home", &exists("[data-testid=tour-offer]")).await?;
    click("[data-testid=tour-offer-dismiss]").await?;
    wait_for(
        "Not now to retire it",
        &format!("!{}", exists("[data-testid=tour-offer]")),
    )
    .await?;
    let saved = std::env::var_os("MERGELINE_CONFIG_DIR")
        .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join("settings.json")).ok())
        .unwrap_or_default();
    if !saved.contains("\"tour_offered\": true") {
        return Err("the answered offer was not saved".to_string());
    }
    click("[data-testid=rail-repo]").await?;
    report("Home offers the tour once, and remembers the answer");
    Ok(())
}

/// Says whether the window came up and drew the app: the rail is there, and
/// either Home or the repository named on the command line. This is what
/// continuous integration runs on each system, where no one is watching.
pub async fn probe_window() {
    let shown = async {
        wait_for("the rail", &exists("[data-testid=rail]")).await?;
        wait_for(
            "Home or the repository",
            "document.querySelector('[data-testid=welcome], [data-testid=branch-button]')",
        )
        .await?;
        js("const branch = document.querySelector('[data-testid=branch-button] .tool-value');             return `${branch ? 'repository on ' + branch.textContent.trim() : 'home'} | ${navigator.userAgent}`;")
        .await
    }
    .await;
    match shown {
        Ok(Value::String(what)) => println!("window ok: {what}"),
        Ok(other) => println!("window ok: {other}"),
        Err(why) => {
            println!("window failed: {why}");
            std::process::exit(1);
        }
    }
    std::process::exit(0);
}

/// Merging from the review screen: asked about first, refused with the
/// forge's reason, held back while the forge says it cannot be merged, and
/// done by the method chosen — on each forge. Runs last among the review
/// steps, since a merged request is gone.
async fn merge_steps(report: &mut impl FnMut(&str)) -> Step {
    let request = |label: &str| format!("[data-testid=request-row][data-id={label:?}]");
    let merge_enabled = "document.querySelector('[data-testid=merge]')?.disabled === false";
    let method = |id: &str| format!("[data-testid=merge-method][data-method={id}]");
    let closed = format!("!{}", exists("[data-testid=request-title]"));

    click("[data-testid=open-reviews]").await?;
    click(&request("acme/app#7")).await?;
    wait_for(
        "the pull request",
        &text_is("[data-testid=request-title]", "Add search"),
    )
    .await?;
    wait_for("Merge offered", merge_enabled).await?;
    // Closing is for the author alone: this one is ada's.
    wait_for(
        "Close greyed on someone else's request, saying whose it is",
        "(() => { const b = document.querySelector('[data-testid=close-request]'); \
          return !!b && b.disabled && b.title.includes('ada'); })()",
    )
    .await?;
    // GitHub has no way to delete a pull request, so none is offered.
    wait_for(
        "no Delete on GitHub",
        &format!("!{}", exists("[data-testid=delete-request]")),
    )
    .await?;
    click("[data-testid=merge]").await?;
    wait_for("the merge dialog", &exists("[data-testid=merge-dialog]")).await?;
    wait_for(
        "the three ways this repository allows",
        &count("[data-testid=merge-method]", 3),
    )
    .await?;
    wait_for(
        "the first way chosen",
        &format!(
            "document.querySelector({:?}).checked && {}",
            method("merge"),
            text_is("[data-testid=merge-confirm]", "Merge")
        ),
    )
    .await?;
    wait_for(
        "what a careful person checks, said",
        &text_has("[data-testid=merge-dialog]", "Nobody has approved it yet."),
    )
    .await?;
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    wait_for(
        "Escape to close the dialog",
        &format!("!{}", exists("[data-testid=merge-dialog]")),
    )
    .await?;
    wait_for(
        "the request still open",
        &text_is("[data-testid=request-title]", "Add search"),
    )
    .await?;
    if merges_asked().trim() != "[]" {
        return Err(format!(
            "a merge was sent without being confirmed: {}",
            merges_asked()
        ));
    }
    report("Merge asks how first and says what it means; Escape merges nothing");

    click("[data-testid=merge]").await?;
    click(&method("rebase")).await?;
    wait_for(
        "the button to name the way chosen",
        &text_is("[data-testid=merge-confirm]", "Rebase and merge"),
    )
    .await?;
    click("[data-testid=merge-confirm]").await?;
    wait_for(
        "the forge's refusal, in its words",
        &format!(
            "{} && {}",
            text_has("[data-testid=review-notice]", "The request was not merged."),
            text_has(
                "[data-testid=review-notice]",
                "Rebase merges are not allowed"
            )
        ),
    )
    .await?;
    wait_for(
        "the request still open and listed",
        &format!(
            "{} && {}",
            text_is("[data-testid=request-title]", "Add search"),
            exists(&request("acme/app#7"))
        ),
    )
    .await?;
    report("a merge the forge refuses says why and leaves the request open");

    wait_for("Merge offered again", merge_enabled).await?;
    click("[data-testid=merge]").await?;
    click(&method("squash")).await?;
    click("[data-testid=merge-confirm]").await?;
    wait_for(
        "the merge said",
        &text_has(
            "[data-testid=review-notice]",
            "Merged acme/app#7 into main.",
        ),
    )
    .await?;
    wait_for(
        "the request gone from the list and the screen",
        &format!("!{} && {closed}", exists(&request("acme/app#7"))),
    )
    .await?;
    wait_until("GitHub told to squash the commit that was shown", || {
        let asked = merges_asked();
        asked.contains("\"forge\": \"github\"")
            && asked.contains("\"method\": \"squash\"")
            && asked.contains(&"a".repeat(40))
    })
    .await?;
    report("merging a pull request on GitHub, by the way chosen, takes it off the list");

    // GitLab: this project wants an approval before a merge.
    click(&request("group/app!2")).await?;
    wait_for(
        "the merge request, approved",
        &text_is("[data-testid=approve]", "Revoke my approval"),
    )
    .await?;
    wait_for(
        "Delete there for the project's owner, greyed on bob's request",
        "(() => { const b = document.querySelector('[data-testid=delete-request]'); \
          return !!b && b.disabled && b.title.includes('bob'); })()",
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "without the approval, Merge held back with the reason",
        &format!(
            "document.querySelector('[data-testid=merge]')?.disabled === true && {}",
            text_has("[data-testid=merge-note]", "approvals")
        ),
    )
    .await?;
    click("[data-testid=approve]").await?;
    wait_for(
        "approved again, Merge offered and the reason gone",
        &format!("{merge_enabled} && !{}", exists("[data-testid=merge-note]")),
    )
    .await?;
    click("[data-testid=merge]").await?;
    wait_for("GitLab's two ways", &count("[data-testid=merge-method]", 2)).await?;
    click("[data-testid=merge-confirm]").await?;
    wait_for(
        "the merge said",
        &text_has(
            "[data-testid=review-notice]",
            "Merged group/app!2 into main.",
        ),
    )
    .await?;
    wait_for(
        "the merge request gone",
        &format!("!{} && {closed}", exists(&request("group/app!2"))),
    )
    .await?;
    wait_until("GitLab told to merge without squashing", || {
        let asked = merges_asked();
        asked.contains("\"forge\": \"gitlab\"") && asked.contains("\"squash\": false")
    })
    .await?;
    report("a merge request that lacks an approval says so, and merges once it has one");

    // Bitbucket: the repository's default way comes first.
    click(&request("team/mobile#3")).await?;
    wait_for(
        "the Bitbucket pull request",
        &text_is("[data-testid=request-title]", "Dark mode"),
    )
    .await?;
    wait_for("Merge offered", merge_enabled).await?;
    click("[data-testid=merge]").await?;
    wait_for(
        "the repository's two ways, its default chosen",
        &format!(
            "{} && {}",
            count("[data-testid=merge-method]", 2),
            text_is("[data-testid=merge-confirm]", "Squash and merge")
        ),
    )
    .await?;
    click("[data-testid=merge-confirm]").await?;
    wait_for(
        "the merge said",
        &text_has(
            "[data-testid=review-notice]",
            "Merged team/mobile#3 into main.",
        ),
    )
    .await?;
    wait_for(
        "the pull request gone",
        &format!("!{} && {closed}", exists(&request("team/mobile#3"))),
    )
    .await?;
    wait_until("Bitbucket told its own name for a squash", || {
        merges_asked().contains("\"strategy\": \"squash\"")
    })
    .await?;
    click("[data-testid=rail-repo]").await?;
    report("a Bitbucket pull request merges by the repository's default way");
    Ok(())
}

/// Closing a request without merging it: only the author's own, asked
/// about first, and said in the forge's own terms. No forge lets an author
/// delete a request; closing is what there is.
async fn close_steps(report: &mut impl FnMut(&str)) -> Step {
    let mine = "[data-testid=request-row][data-id=\"group/app!3\"]";
    click("[data-testid=open-reviews]").await?;
    click(mine).await?;
    wait_for(
        "my own merge request",
        &text_is("[data-testid=request-title]", "My change"),
    )
    .await?;
    wait_for(
        "Close offered on a request I wrote",
        "document.querySelector('[data-testid=close-request]')?.disabled === false",
    )
    .await?;
    click("[data-testid=close-request]").await?;
    wait_for(
        "the dialog saying what closing does and does not do",
        &format!(
            "{} && {} && {}",
            text_has("[data-testid=close-dialog]", "Close group/app!3?"),
            text_has("[data-testid=close-dialog]", "Nothing is deleted"),
            text_has("[data-testid=close-dialog]", "opened again on GitLab")
        ),
    )
    .await?;
    js("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;")
        .await?;
    wait_for(
        "Escape to close the dialog",
        &format!("!{}", exists("[data-testid=close-dialog]")),
    )
    .await?;
    wait_for(
        "the request still open",
        &text_is("[data-testid=request-title]", "My change"),
    )
    .await?;
    if closes_asked().trim() != "[]" {
        return Err(format!(
            "a request was closed without being confirmed: {}",
            closes_asked()
        ));
    }
    report("Close is offered only on my own requests, and asks first");

    // Deleting is for good, and says so. Cancel sends nothing.
    click("[data-testid=delete-request]").await?;
    wait_for(
        "the dialog saying it cannot be undone, and that Close is gentler",
        &format!(
            "{} && {} && {}",
            text_has(
                "[data-testid=delete-dialog]",
                "Delete group/app!3 for good?"
            ),
            text_has("[data-testid=delete-dialog]", "This cannot be undone."),
            text_has("[data-testid=delete-dialog]", "can be opened again")
        ),
    )
    .await?;
    click("[data-testid=delete-cancel]").await?;
    wait_for(
        "Cancel to close the dialog",
        &format!("!{}", exists("[data-testid=delete-dialog]")),
    )
    .await?;
    if closes_asked().trim() != "[]" {
        return Err(format!(
            "a request was deleted without being confirmed: {}",
            closes_asked()
        ));
    }
    report("Delete, where the forge has it, says it is for good and asks first");

    click("[data-testid=close-request]").await?;
    wait_for(
        "the button to say what it does",
        &text_is("[data-testid=close-confirm]", "Close merge request"),
    )
    .await?;
    click("[data-testid=close-confirm]").await?;
    wait_for(
        "the closing said",
        &text_has("[data-testid=review-notice]", "Closed group/app!3."),
    )
    .await?;
    wait_for(
        "the request gone from the list and the screen",
        &format!(
            "!{} && !{}",
            exists(mine),
            exists("[data-testid=request-title]")
        ),
    )
    .await?;
    wait_until("GitLab asked to close it, not to delete it", || {
        let asked = closes_asked();
        asked.contains("group/app!3") && !asked.contains("deleted")
    })
    .await?;
    report("closing my merge request takes it off the list");

    // Opened again on GitLab, it comes back; this time it is deleted.
    reopen_on_the_forge();
    click("[data-testid=review-refresh]").await?;
    click(mine).await?;
    wait_for(
        "my merge request, open again",
        &text_is("[data-testid=request-title]", "My change"),
    )
    .await?;
    click("[data-testid=delete-request]").await?;
    wait_for(
        "the button to say what it does",
        &text_is("[data-testid=delete-confirm]", "Delete merge request"),
    )
    .await?;
    click("[data-testid=delete-confirm]").await?;
    wait_for(
        "the deletion said",
        &text_has("[data-testid=review-notice]", "Deleted group/app!3."),
    )
    .await?;
    wait_for(
        "the request gone from the list and the screen",
        &format!(
            "!{} && !{}",
            exists(mine),
            exists("[data-testid=request-title]")
        ),
    )
    .await?;
    wait_until("GitLab asked to delete it", || {
        closes_asked().contains("\"deleted\": true")
    })
    .await?;
    click("[data-testid=rail-repo]").await?;
    report("deleting my merge request on GitLab removes it for good");
    Ok(())
}
