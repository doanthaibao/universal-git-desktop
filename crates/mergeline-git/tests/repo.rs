//! Runs the Git layer against real repositories created in a temporary folder.

use std::fs;
use std::path::Path;
use std::process::Command;

use mergeline_core::diff::{FileStatus, LineKind};
use mergeline_core::repo::{Change, StatusEntry};
use mergeline_git::config::{GitConfig, PullMode};
use mergeline_git::{DiffSide, GitError, Repo, Restored, ignore_rules, supports_hunk_actions};
use tempfile::TempDir;

/// Runs plain `git` for test setup and returns its stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// File text with line endings normalized: Git for Windows checks files
/// out with CRLF, so tests must not assume `\n`.
fn text(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name))
        .unwrap()
        .replace("\r\n", "\n")
}

/// `git` for commands expected to fail, like a merge that conflicts.
fn git_any(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("git runs");
    assert!(!output.status.success(), "git {args:?} should have failed");
}

/// A new repository on branch `main` with a committer identity.
fn init(dir: &Path) -> Repo {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test User"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    Repo::open(dir).expect("opens")
}

fn write(dir: &Path, name: &str, content: &str) {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// What a file Git checked out says. Git for Windows writes its own line
/// endings by default; these tests are about what Git did, not about that.
fn checked_out(path: &Path) -> String {
    fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

/// Twenty numbered lines, so edits far apart land in separate hunks.
fn numbered() -> String {
    (1..=20).map(|n| format!("line {n}\n")).collect()
}

#[test]
fn open_finds_the_root_from_a_subfolder_and_rejects_other_folders() {
    let tmp = TempDir::new().unwrap();
    let repo = init(tmp.path());
    fs::create_dir_all(tmp.path().join("a/b")).unwrap();
    let nested = Repo::open(&tmp.path().join("a/b")).unwrap();
    assert_eq!(nested.root(), repo.root());

    let plain = TempDir::new().unwrap();
    assert!(matches!(
        Repo::open(plain.path()),
        Err(GitError::NotARepository(_))
    ));
    assert!(matches!(
        Repo::open(&plain.path().join("missing")),
        Err(GitError::NotARepository(_))
    ));
}

#[test]
fn status_and_diffs_cover_staged_unstaged_and_untracked() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    assert_eq!(repo.status().unwrap().head.oid, None, "no commits yet");

    write(dir, "kept.txt", "one\ntwo\n");
    write(dir, "staged.txt", "a\n");
    commit_all(dir, "first");

    write(dir, "kept.txt", "one\nTWO\n");
    write(dir, "staged.txt", "a\nb\n");
    git(dir, &["add", "staged.txt"]);
    write(dir, "new file.txt", "hello\n");

    let status = repo.status().unwrap();
    assert_eq!(status.head.branch.as_deref(), Some("main"));
    assert!(status.head.oid.is_some());
    let entry = |path: &str| {
        status
            .entries
            .iter()
            .find(|e| e.path == path)
            .unwrap()
            .clone()
    };

    let kept = entry("kept.txt");
    assert_eq!((kept.index, kept.worktree), (None, Some(Change::Modified)));
    let diff = repo.diff_entry(&kept, DiffSide::Unstaged).unwrap();
    assert_eq!(diff[0].stats(), (1, 1));

    let staged = entry("staged.txt");
    assert_eq!(staged.index, Some(Change::Modified));
    let diff = repo.diff_entry(&staged, DiffSide::Staged).unwrap();
    assert_eq!(diff[0].stats(), (1, 0));

    let untracked = entry("new file.txt");
    assert!(untracked.untracked);
    let diff = repo.diff_entry(&untracked, DiffSide::Unstaged).unwrap();
    assert_eq!(diff[0].status, FileStatus::Added);
    assert_eq!(diff[0].new_path, "new file.txt");
    assert_eq!(diff[0].hunks[0].lines[0].text, "hello");
}

#[test]
fn stage_unstage_and_discard_whole_files() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    write(dir, "doomed.txt", "bye\n");
    commit_all(dir, "first");

    write(dir, "a.txt", "one\ntwo\n");
    write(dir, "fresh.txt", "new\n");
    fs::remove_file(dir.join("doomed.txt")).unwrap();
    let find = |repo: &Repo, path: &str| {
        repo.status()
            .unwrap()
            .entries
            .into_iter()
            .find(|e| e.path == path)
    };

    // Stage an edit, a new file and a deletion.
    for path in ["a.txt", "fresh.txt", "doomed.txt"] {
        repo.stage(&find(&repo, path).unwrap()).unwrap();
    }
    let status = repo.status().unwrap();
    assert_eq!(status.staged().count(), 3);
    assert_eq!(status.unstaged().count(), 0);
    assert_eq!(
        find(&repo, "doomed.txt").unwrap().index,
        Some(Change::Deleted)
    );

    // Unstage one, then all.
    repo.unstage(&find(&repo, "a.txt").unwrap()).unwrap();
    assert_eq!(find(&repo, "a.txt").unwrap().index, None);
    repo.unstage_all().unwrap();
    assert_eq!(repo.status().unwrap().staged().count(), 0);
    repo.stage_all().unwrap();
    assert_eq!(repo.status().unwrap().staged().count(), 3);
    repo.unstage_all().unwrap();

    // Discard: the edit is reverted, the deleted file returns, the new file goes.
    for path in ["a.txt", "doomed.txt", "fresh.txt"] {
        repo.discard(&find(&repo, path).unwrap()).unwrap();
    }
    assert!(repo.status().unwrap().entries.is_empty());
    assert_eq!(checked_out(&dir.join("a.txt")), "one\n");
    assert!(dir.join("doomed.txt").exists());
    assert!(!dir.join("fresh.txt").exists());
}

#[test]
fn staging_works_before_the_first_commit() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    let entry = repo.status().unwrap().entries.remove(0);
    repo.stage(&entry).unwrap();
    let staged = repo.status().unwrap().entries.remove(0);
    assert_eq!(staged.index, Some(Change::Added));
    repo.unstage(&staged).unwrap();
    assert!(repo.status().unwrap().entries[0].untracked);
    assert!(repo.log(10, 0).unwrap().is_empty());
}

#[test]
fn a_staged_rename_unstages_both_names() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "old.txt", &numbered());
    commit_all(dir, "first");
    git(dir, &["mv", "old.txt", "new.txt"]);

    let entry = repo.status().unwrap().entries.remove(0);
    assert_eq!(entry.index, Some(Change::Renamed));
    assert_eq!(entry.orig_path.as_deref(), Some("old.txt"));
    let diff = repo.diff_entry(&entry, DiffSide::Staged).unwrap();
    assert_eq!(diff.len(), 1);
    assert_eq!(diff[0].status, FileStatus::Renamed);

    repo.unstage(&entry).unwrap();
    assert_eq!(repo.status().unwrap().staged().count(), 0);
}

#[test]
fn hunks_stage_unstage_and_discard_one_at_a_time() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "f.txt", &numbered());
    commit_all(dir, "first");
    let edited = numbered()
        .replace("line 2\n", "line two\n")
        .replace("line 19\n", "line nineteen\n");
    write(dir, "f.txt", &edited);

    let entry = repo.status().unwrap().entries.remove(0);
    let unstaged = repo
        .diff_entry(&entry, DiffSide::Unstaged)
        .unwrap()
        .remove(0);
    assert_eq!(unstaged.hunks.len(), 2);
    assert!(supports_hunk_actions(&unstaged));

    // Stage only the second hunk.
    repo.stage_hunk(&unstaged, &unstaged.hunks[1]).unwrap();
    let entry = repo.status().unwrap().entries.remove(0);
    let staged = repo.diff_entry(&entry, DiffSide::Staged).unwrap().remove(0);
    assert_eq!(staged.hunks.len(), 1);
    let added: Vec<_> = staged.hunks[0]
        .lines
        .iter()
        .filter(|l| l.kind == LineKind::Added)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(added, ["line nineteen"]);
    let left = repo
        .diff_entry(&entry, DiffSide::Unstaged)
        .unwrap()
        .remove(0);
    assert_eq!(left.hunks.len(), 1);

    // Unstage it again.
    repo.unstage_hunk(&staged, &staged.hunks[0]).unwrap();
    let entry = repo.status().unwrap().entries.remove(0);
    assert_eq!(entry.index, None);

    // Discard the first hunk: only the second edit remains in the file.
    let unstaged = repo
        .diff_entry(&entry, DiffSide::Unstaged)
        .unwrap()
        .remove(0);
    repo.discard_hunk(&unstaged, &unstaged.hunks[0]).unwrap();
    let content = checked_out(&dir.join("f.txt"));
    assert!(content.contains("line 2\n") && content.contains("line nineteen\n"));
}

#[test]
fn hunks_apply_to_crlf_files_and_files_without_a_final_newline() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    git(dir, &["config", "core.autocrlf", "false"]);
    write(dir, "crlf.txt", "one\r\ntwo\r\nthree\r\n");
    write(dir, "tail.txt", "one\ntwo");
    commit_all(dir, "first");
    write(dir, "crlf.txt", "one\r\nTWO\r\nthree\r\n");
    write(dir, "tail.txt", "one\nTWO");

    for path in ["crlf.txt", "tail.txt"] {
        let status = repo.status().unwrap();
        let entry = status.entries.iter().find(|e| e.path == path).unwrap();
        let diff = repo
            .diff_entry(entry, DiffSide::Unstaged)
            .unwrap()
            .remove(0);
        repo.stage_hunk(&diff, &diff.hunks[0]).unwrap();
        let status = repo.status().unwrap();
        let entry = status.entries.iter().find(|e| e.path == path).unwrap();
        assert_eq!(
            (entry.index, entry.worktree),
            (Some(Change::Modified), None),
            "{path}"
        );
    }
}

#[test]
fn hunk_actions_are_refused_for_new_files() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "seed.txt", "x\n");
    commit_all(dir, "first");
    write(dir, "new.txt", "hello\n");
    let entry = repo.status().unwrap().entries.remove(0);
    let diff = repo
        .diff_entry(&entry, DiffSide::Unstaged)
        .unwrap()
        .remove(0);
    assert!(!supports_hunk_actions(&diff));
    assert!(repo.stage_hunk(&diff, &diff.hunks[0]).is_err());
}

#[test]
fn commit_amend_and_log() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    repo.stage_all().unwrap();

    assert!(
        repo.commit("   ", false).is_err(),
        "an empty message is refused"
    );
    let first = repo.commit("First commit\n\nWith a body.", false).unwrap();
    assert_eq!(first.len(), 40);
    assert_eq!(
        repo.last_commit_message().unwrap(),
        "First commit\n\nWith a body."
    );
    assert!(repo.commit("Nothing staged", false).is_err());

    write(dir, "a.txt", "one\ntwo\n");
    repo.stage_all().unwrap();
    let amended = repo.commit("First commit, amended", true).unwrap();
    assert_ne!(amended, first);

    write(dir, "b.txt", "bee\n");
    repo.stage_all().unwrap();
    let second = repo.commit("Second commit", false).unwrap();

    let log = repo.log(10, 0).unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].oid, second);
    assert_eq!(log[0].subject, "Second commit");
    assert_eq!(log[0].author, "Test User");
    assert_eq!(log[0].parents, std::slice::from_ref(&amended));
    assert!(log[0].refs.iter().any(|r| r == "HEAD -> main"));
    assert_eq!(log[1].subject, "First commit, amended");
    assert_eq!(
        repo.log(10, 1).unwrap().len(),
        1,
        "skip pages through history"
    );

    let diff = repo.commit_diff(&second).unwrap();
    assert_eq!(diff.len(), 1);
    assert_eq!(diff[0].new_path, "b.txt");
    let root_diff = repo.commit_diff(&amended).unwrap();
    assert_eq!(
        root_diff[0].stats(),
        (2, 0),
        "the first commit shows its whole content"
    );
    assert_eq!(
        repo.commit_message(&amended).unwrap(),
        "First commit, amended"
    );
}

#[test]
fn branches_create_switch_and_delete() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    commit_all(dir, "first");

    repo.create_branch("feature/one").unwrap();
    assert_eq!(
        repo.status().unwrap().head.branch.as_deref(),
        Some("feature/one")
    );
    assert!(repo.create_branch("bad name").is_err());

    write(dir, "a.txt", "one\ntwo\n");
    commit_all(dir, "on the feature");

    let branches = repo.branches().unwrap();
    let names: Vec<_> = branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["feature/one", "main"], "newest first");
    assert!(branches[0].current);
    assert_eq!(branches[0].subject, "on the feature");

    let main = branches.iter().find(|b| b.name == "main").unwrap();
    repo.switch_branch(main).unwrap();
    assert_eq!(repo.status().unwrap().head.branch.as_deref(), Some("main"));

    assert!(
        repo.delete_branch("feature/one", false).is_err(),
        "unmerged work is protected"
    );
    repo.delete_branch("feature/one", true).unwrap();
    assert_eq!(repo.branches().unwrap().len(), 1);
    assert!(
        repo.delete_branch("main", true).is_err(),
        "the current branch stays"
    );
}

#[test]
fn fetch_pull_and_push_against_a_local_remote() {
    let tmp = TempDir::new().unwrap();
    let origin = tmp.path().join("origin.git");
    let ours = tmp.path().join("ours");
    let theirs = tmp.path().join("theirs");
    fs::create_dir_all(&ours).unwrap();
    git(
        tmp.path(),
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );

    let repo = init(&ours);
    write(&ours, "a.txt", "one\n");
    commit_all(&ours, "first");
    assert!(repo.push(|_| {}).is_err(), "no remote yet");
    git(
        &ours,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );

    // The first push publishes the branch and sets its upstream.
    repo.push(|_| {}).unwrap();
    let head = repo.status().unwrap().head;
    assert_eq!(head.upstream.as_deref(), Some("origin/main"));
    assert_eq!((head.ahead, head.behind), (0, 0));

    // Someone else pushes a commit.
    git(
        tmp.path(),
        &["clone", "-q", origin.to_str().unwrap(), "theirs"],
    );
    git(&theirs, &["config", "user.name", "Other"]);
    git(&theirs, &["config", "user.email", "other@example.com"]);
    write(&theirs, "b.txt", "theirs\n");
    commit_all(&theirs, "from them");
    git(&theirs, &["push", "-q"]);

    repo.fetch(|_| {}).unwrap();
    assert_eq!(repo.status().unwrap().head.behind, 1);
    let remote_branch = repo
        .branches()
        .unwrap()
        .into_iter()
        .find(|b| b.remote)
        .unwrap();
    assert_eq!(remote_branch.name, "origin/main");

    repo.pull(|_| {}).unwrap();
    assert!(ours.join("b.txt").exists());
    assert_eq!(repo.status().unwrap().head.behind, 0);

    // A second push goes to the upstream that is now set.
    write(&ours, "c.txt", "ours\n");
    commit_all(&ours, "from us");
    assert_eq!(repo.status().unwrap().head.ahead, 1);
    repo.push(|_| {}).unwrap();
    assert_eq!(repo.status().unwrap().head.ahead, 0);

    // A push the remote rejects reports Git's reason.
    git(&theirs, &["commit", "-q", "--allow-empty", "-m", "diverge"]);
    git(&theirs, &["push", "-q", "--force"]);
    write(&ours, "d.txt", "more\n");
    commit_all(&ours, "will be rejected");
    let err = repo.push(|_| {}).unwrap_err().to_string();
    assert!(err.contains("rejected"), "{err}");
}

#[test]
fn a_force_push_replaces_an_amended_commit_but_not_someone_elses_work() {
    let tmp = TempDir::new().unwrap();
    let origin = tmp.path().join("origin.git");
    let ours = tmp.path().join("ours");
    let theirs = tmp.path().join("theirs");
    fs::create_dir_all(&ours).unwrap();
    git(
        tmp.path(),
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let on_origin = || git(&origin, &["rev-parse", "main"]);
    let repo = init(&ours);
    write(&ours, "a.txt", "one\n");
    commit_all(&ours, "first");
    assert!(
        repo.force_push(|_| {}).is_err(),
        "nothing to force before the branch is published"
    );
    git(
        &ours,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    repo.push(|_| {}).unwrap();

    // A commit is pushed, then amended: the branch and its upstream part.
    write(&ours, "b.txt", "two\n");
    commit_all(&ours, "second, with a typo");
    repo.push(|_| {}).unwrap();
    git(&ours, &["commit", "-q", "--amend", "-m", "second"]);
    let head = repo.status().unwrap().head;
    assert_eq!((head.ahead, head.behind), (1, 1));
    assert!(repo.push(|_| {}).is_err(), "an ordinary push is rejected");
    let replaced = repo.upstream_only(5).unwrap();
    assert_eq!(replaced.len(), 1);
    assert!(
        replaced[0].ends_with(" second, with a typo"),
        "what the force push takes off the upstream: {replaced:?}"
    );

    repo.force_push(|_| {}).unwrap();
    assert_eq!(on_origin(), git(&ours, &["rev-parse", "HEAD"]));
    let head = repo.status().unwrap().head;
    assert_eq!((head.ahead, head.behind), (0, 0));
    assert!(repo.upstream_only(5).unwrap().is_empty());

    // Someone else pushes; we fetch it but never merge it, then rewrite our
    // own last commit. Forcing now would throw their commit away — refused.
    git(
        tmp.path(),
        &["clone", "-q", origin.to_str().unwrap(), "theirs"],
    );
    git(&theirs, &["config", "user.name", "Other"]);
    git(&theirs, &["config", "user.email", "other@example.com"]);
    write(&theirs, "c.txt", "theirs\n");
    commit_all(&theirs, "from them");
    git(&theirs, &["push", "-q"]);
    let theirs_on_origin = on_origin();
    repo.fetch(|_| {}).unwrap();
    git(
        &ours,
        &["commit", "-q", "--amend", "-m", "second, reworded"],
    );
    assert!(
        repo.upstream_only(5)
            .unwrap()
            .iter()
            .any(|line| line.ends_with(" from them")),
        "their commit is among what would go"
    );
    assert!(
        repo.force_push(|_| {}).is_err(),
        "their commit was never part of this branch"
    );
    assert_eq!(on_origin(), theirs_on_origin, "the upstream is untouched");
}

#[test]
fn a_conflict_is_resolved_with_either_side() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "f.txt", "base\n");
    commit_all(dir, "base");
    git(dir, &["checkout", "-qb", "theirs"]);
    write(dir, "f.txt", "theirs\n");
    commit_all(dir, "their side");
    git(dir, &["checkout", "-q", "-"]);
    write(dir, "f.txt", "ours\n");
    commit_all(dir, "our side");
    git_any(dir, &["merge", "theirs"]);

    let status = repo.status().unwrap();
    let entry = status
        .entries
        .iter()
        .find(|entry| entry.conflicted)
        .expect("the merge left a conflict")
        .clone();
    assert_eq!(entry.path, "f.txt");
    assert!(
        std::fs::read_to_string(dir.join("f.txt"))
            .unwrap()
            .replace("\r\n", "\n")
            .contains("<<<<<<<"),
        "the markers are in the file until it is resolved"
    );

    // Ours keeps this branch's side and marks the file resolved.
    repo.resolve_conflict(&entry, true).unwrap();
    assert_eq!(text(dir, "f.txt"), "ours\n");
    // Ours is this branch's own commit, so once resolved the file is
    // simply clean; theirs leaves a staged change against it.
    let status = repo.status().unwrap();
    assert!(!status.entries.iter().any(|entry| entry.conflicted));
    assert!(!status.entries.iter().any(|entry| entry.path == "f.txt"));

    // The merge can still be aborted; then theirs is tried the same way.
    // The hard reset makes sure no stat-dirty file is in the way — on
    // Windows a just-aborted tree can look modified to the next merge.
    git(dir, &["merge", "--abort"]);
    git(dir, &["reset", "--hard", "-q", "HEAD"]);
    git_any(dir, &["merge", "theirs"]);
    let entry = repo
        .status()
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.conflicted)
        .unwrap();
    repo.resolve_conflict(&entry, false).unwrap();
    assert_eq!(text(dir, "f.txt"), "theirs\n");
}

#[test]
fn whitespace_only_changes_can_be_left_out_of_a_diff() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\ntwo\nthree\n");
    commit_all(dir, "first");
    write(dir, "a.txt", "one\n    two\nTHREE\n");
    let entry = repo.status().unwrap().entries.remove(0);
    let all = repo
        .diff_entry(&entry, DiffSide::Unstaged)
        .unwrap()
        .remove(0);
    assert_eq!(all.stats(), (2, 2));
    let quiet = repo
        .diff_entry_with(&entry, DiffSide::Unstaged, true)
        .unwrap()
        .remove(0);
    assert_eq!(
        quiet.stats(),
        (1, 1),
        "the re-indented line is not a change"
    );
    commit_all(dir, "second");
    let head = repo.log(1, 0).unwrap().remove(0).oid;
    assert_eq!(
        repo.commit_diff_with(&head, true).unwrap()[0].stats(),
        (1, 1)
    );
}

#[test]
fn git_configuration_reads_writes_and_clears() {
    let tmp = TempDir::new().unwrap();
    let config = GitConfig::file(tmp.path().join("gitconfig"));
    assert_eq!(config.get("user.name"), None);
    config.set("user.name", "  Ada Lovelace ").unwrap();
    assert_eq!(config.get("user.name").as_deref(), Some("Ada Lovelace"));
    config.set("user.name", "").unwrap();
    assert_eq!(config.get("user.name"), None);
    config.set("user.name", "").unwrap();

    assert_eq!(config.pull_mode(), PullMode::NotSet);
    for mode in [
        PullMode::Rebase,
        PullMode::FastForwardOnly,
        PullMode::Merge,
        PullMode::NotSet,
    ] {
        config.set_pull_mode(mode).unwrap();
        assert_eq!(config.pull_mode(), mode);
        assert_eq!(PullMode::from_id(mode.id()), mode);
    }
    assert!(
        mergeline_git::config::version()
            .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    );
}

// ---- clone ----------------------------------------------------------------

#[test]
fn clone_makes_a_working_repository_without_leaking_the_token() {
    use mergeline_git::clone_repository;
    let tmp = TempDir::new().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    init(&source);
    write(&source, "a.txt", "hello\n");
    commit_all(&source, "First");

    let dest = tmp.path().join("copy");
    let mut progress = Vec::new();
    // The header is offered even for a file clone; nothing may be written
    // into the new repository because of it.
    clone_repository(
        source.to_str().unwrap(),
        &dest,
        Some("Basic c2VjcmV0"),
        |line| progress.push(line.to_string()),
    )
    .unwrap();
    assert!(!progress.is_empty(), "progress reaches the caller");

    let repo = Repo::open(&dest).unwrap();
    assert_eq!(checked_out(&dest.join("a.txt")), "hello\n");
    assert!(repo.status().is_ok(), "the clone is a working repository");
    let config = fs::read_to_string(dest.join(".git/config")).unwrap();
    assert!(
        !config.contains("c2VjcmV0") && !config.contains("extraHeader"),
        "the authorization never lands in the repository: {config}"
    );
}

#[test]
fn clone_reports_failure_in_plain_words() {
    use mergeline_git::clone_repository;
    let tmp = TempDir::new().unwrap();
    let err = clone_repository(
        "https://example.test/no/such-repo.git",
        &tmp.path().join("nowhere"),
        None,
        |_| {},
    )
    .unwrap_err();
    let message = err.to_string();
    assert!(
        !message.is_empty() && !message.starts_with("fatal:"),
        "the message is cleaned: {message}"
    );

    // A destination whose parent does not exist is refused before Git runs.
    let err = clone_repository(
        "https://example.test/x.git",
        &tmp.path().join("missing-parent/child"),
        None,
        |_| {},
    )
    .unwrap_err();
    assert!(err.to_string().contains("does not exist"));
}

#[test]
fn staged_patch_holds_the_staged_change() {
    let dir = TempDir::new().unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.name", "T"]);
    git(dir.path(), &["config", "user.email", "t@t"]);
    fs::write(dir.path().join("a.txt"), "one\n").unwrap();
    git(dir.path(), &["add", "a.txt"]);
    git(dir.path(), &["commit", "-q", "-m", "first"]);
    fs::write(dir.path().join("a.txt"), "one\ntwo\n").unwrap();
    git(dir.path(), &["add", "a.txt"]);
    fs::write(dir.path().join("a.txt"), "one\ntwo\nthree\n").unwrap();

    let repo = Repo::open(dir.path()).unwrap();
    let patch = repo.staged_patch().unwrap();
    assert!(patch.contains("+two"), "the staged line is in: {patch}");
    assert!(
        !patch.contains("+three"),
        "the unstaged line is not: {patch}"
    );

    let shown = repo.commit_patch("HEAD").unwrap();
    assert!(shown.contains("first"), "the subject is in: {shown}");
    assert!(shown.contains("+one"), "the added line is in: {shown}");
}

/// The status entry of `path`, if it is listed.
fn listed(repo: &Repo, path: &str) -> Option<StatusEntry> {
    let entries = repo.status().unwrap().entries;
    entries.into_iter().find(|e| e.path == path)
}

/// Ignores `path` with the rule at `index` of those offered.
fn ignore(repo: &Repo, path: &str, index: usize) -> Result<(), GitError> {
    let entry = listed(repo, path).expect("the file is listed");
    repo.ignore(&entry, &ignore_rules(&entry)[index])
}

#[test]
fn ignoring_covers_the_file_its_folder_or_its_type() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, ".gitignore", "*.bak");
    commit_all(dir, "first");
    for name in [
        "a[1].txt",
        "a1.txt",
        "#x y",
        "out/deep/a.o",
        "out/b.o",
        "c.o",
    ] {
        write(dir, name, "x\n");
    }

    ignore(&repo, "a[1].txt", 0).unwrap();
    ignore(&repo, "#x y", 0).unwrap();
    assert!(listed(&repo, "a[1].txt").is_none());
    assert!(listed(&repo, "#x y").is_none());
    assert!(listed(&repo, "a1.txt").is_some(), "only the named file");

    ignore(&repo, "out/deep/a.o", 1).unwrap();
    assert!(listed(&repo, "out/deep/a.o").is_none());
    assert!(listed(&repo, "out/b.o").is_some());
    ignore(&repo, "out/b.o", 2).unwrap();
    assert!(listed(&repo, "out/b.o").is_none());
    assert!(listed(&repo, "c.o").is_none());

    assert_eq!(
        text(dir, ".gitignore"),
        "*.bak\n/a\\[1].txt\n/#x y\n/out/deep/\n*.o\n"
    );
}

#[test]
fn ignoring_a_tracked_file_stops_tracking_it_and_keeps_it_on_disk() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a[b].txt", "one\n");
    write(dir, "ab.txt", "one\n");
    commit_all(dir, "first");
    write(dir, "a[b].txt", "two\n");

    ignore(&repo, "a[b].txt", 0).unwrap();
    let entry = listed(&repo, "a[b].txt").unwrap();
    assert_eq!((entry.index, entry.worktree), (Some(Change::Deleted), None));
    assert!(
        listed(&repo, "ab.txt").is_none(),
        "other files stay tracked"
    );
    assert_eq!(text(dir, "a[b].txt"), "two\n");
}

#[test]
fn an_ignore_that_cannot_work_changes_nothing() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "sub/.gitignore", "!keep.txt\n!tracked.txt\n");
    write(dir, "sub/tracked.txt", "one\n");
    write(dir, "half.txt", "one\n");
    commit_all(dir, "first");

    // A rule in the file's own folder outranks the one at the top.
    write(dir, "sub/keep.txt", "x\n");
    write(dir, "sub/tracked.txt", "two\n");
    for path in ["sub/keep.txt", "sub/tracked.txt"] {
        let before = listed(&repo, path);
        assert!(ignore(&repo, path, 0).is_err());
        assert_eq!(listed(&repo, path), before);
    }

    // What is staged would be lost if the file stopped being tracked.
    write(dir, "half.txt", "two\n");
    git(dir, &["add", "half.txt"]);
    write(dir, "half.txt", "three\n");
    let before = listed(&repo, "half.txt");
    assert!(ignore(&repo, "half.txt", 0).is_err());
    assert_eq!(listed(&repo, "half.txt"), before);
    assert!(!dir.join(".gitignore").exists());
}

#[test]
fn a_stash_takes_everything_and_gives_it_back_as_it_was() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "staged.txt", "one\n");
    write(dir, "edited.txt", "one\n");
    commit_all(dir, "first");
    assert_eq!(repo.stash("").unwrap(), None, "nothing to stash");

    write(dir, "staged.txt", "two\n");
    git(dir, &["add", "staged.txt"]);
    write(dir, "edited.txt", "two\n");
    write(dir, "new file.txt", "new\n");
    let before = repo.status().unwrap();
    let oid = repo.stash("  half an idea ").unwrap().expect("stashed");

    let clean = repo.status().unwrap();
    assert!(clean.entries.is_empty(), "{:?}", clean.entries);
    assert!(!dir.join("new file.txt").exists());
    let listed = repo.stashes().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].oid, oid);
    assert_eq!(listed[0].title(), "half an idea");
    assert_eq!(listed[0].branch.as_deref(), Some("main"));
    let mut names: Vec<String> = repo
        .stash_diff(&oid, false)
        .unwrap()
        .iter()
        .map(|file| file.display_path().to_string())
        .collect();
    names.sort();
    assert_eq!(names, ["edited.txt", "new file.txt", "staged.txt"]);

    assert_eq!(repo.restore_stash(&oid, true).unwrap(), Restored::Cleanly);
    assert_eq!(repo.status().unwrap().entries, before.entries);
    assert_eq!(repo.stashes().unwrap().len(), 1, "kept when asked to");

    git(dir, &["reset", "-q", "--hard"]);
    fs::remove_file(dir.join("new file.txt")).unwrap();
    assert_eq!(repo.restore_stash(&oid, false).unwrap(), Restored::Cleanly);
    assert_eq!(repo.status().unwrap().entries, before.entries);
    assert!(repo.stashes().unwrap().is_empty());
    assert!(repo.drop_stash(&oid).is_err(), "already gone");
}

#[test]
fn a_stash_is_dropped_by_identity_not_position() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    commit_all(dir, "first");
    write(dir, "a.txt", "two\n");
    let older = repo.stash("older").unwrap().unwrap();
    write(dir, "a.txt", "three\n");
    // Made elsewhere, after the app read its list: the older one moves down.
    git(dir, &["stash", "push", "-q", "-m", "newer"]);
    repo.drop_stash(&older).unwrap();
    let left: Vec<String> = repo.stashes().unwrap().iter().map(|s| s.title()).collect();
    assert_eq!(left, ["newer"]);
}

#[test]
fn restoring_a_stash_reports_conflicts_and_keeps_it() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    commit_all(dir, "first");
    write(dir, "a.txt", "stashed\n");
    git(dir, &["add", "a.txt"]);
    let oid = repo.stash("").unwrap().unwrap();
    assert_eq!(repo.stashes().unwrap()[0].title(), "Changes on main");

    // An uncommitted edit in the way is a refusal that changes nothing.
    write(dir, "a.txt", "editing\n");
    assert!(repo.restore_stash(&oid, false).is_err());
    assert_eq!(text(dir, "a.txt"), "editing\n");

    write(dir, "a.txt", "committed\n");
    commit_all(dir, "second");
    assert_eq!(
        repo.restore_stash(&oid, false).unwrap(),
        Restored::WithConflicts
    );
    assert!(repo.status().unwrap().entries[0].conflicted);
    assert!(!repo.merging().unwrap());
    assert_eq!(repo.stashes().unwrap().len(), 1, "kept after a conflict");
    assert!(repo.restore_stash(&oid, false).is_err(), "resolve first");
}

#[test]
fn a_new_file_in_the_way_stops_a_restore_before_it_starts() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    commit_all(dir, "first");
    write(dir, "a.txt", "two\n");
    write(dir, "new.txt", "stashed\n");
    let oid = repo.stash("").unwrap().unwrap();
    write(dir, "new.txt", "here already\n");
    let err = repo.restore_stash(&oid, false).unwrap_err().to_string();
    assert!(err.contains("new.txt"), "{err}");
    assert_eq!(text(dir, "a.txt"), "one\n", "nothing half restored");
    assert_eq!(text(dir, "new.txt"), "here already\n");
}

#[test]
fn stashing_is_refused_in_the_middle_of_a_merge() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    commit_all(dir, "first");
    git(dir, &["switch", "-q", "-c", "other"]);
    write(dir, "b.txt", "b\n");
    commit_all(dir, "other side");
    git(dir, &["switch", "-q", "main"]);
    git(dir, &["merge", "-q", "--no-ff", "--no-commit", "other"]);
    assert!(repo.stash("").is_err());
    assert!(repo.merging().unwrap(), "the merge is still going on");
}

#[test]
fn stash_and_switch_gets_past_changes_in_the_way() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    let repo = init(dir);
    write(dir, "a.txt", "one\n");
    commit_all(dir, "first");
    git(dir, &["switch", "-q", "-c", "other"]);
    write(dir, "a.txt", "other\n");
    commit_all(dir, "other side");
    git(dir, &["switch", "-q", "main"]);
    write(dir, "a.txt", "editing\n");
    let branches = repo.branches().unwrap();
    let other = branches.iter().find(|b| b.name == "other").unwrap();

    let refused = repo.switch_branch(other).unwrap_err();
    assert!(refused.blocked_by_changes(), "{refused}");
    assert_eq!(refused.named_files(), ["a.txt"]);
    repo.stash_and_switch(other).unwrap();
    assert_eq!(text(dir, "a.txt"), "other\n");
    assert_eq!(repo.stashes().unwrap()[0].title(), "Changes on main");

    // A switch that fails anyway gives the changes back.
    write(dir, "a.txt", "more\n");
    let mut missing = other.clone();
    missing.name = "no-such-branch".to_string();
    assert!(repo.stash_and_switch(&missing).is_err());
    assert_eq!(text(dir, "a.txt"), "more\n");
    assert_eq!(repo.stashes().unwrap().len(), 1, "only the first is left");
}
