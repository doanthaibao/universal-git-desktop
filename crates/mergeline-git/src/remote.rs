//! Talking to remotes: fetch, pull and push.

use crate::command::{GitError, GitResult, run_with_progress};
use crate::repo::Repo;

impl Repo {
    /// Fetches every remote and drops remote branches that no longer exist.
    pub fn fetch(&self, on_progress: impl FnMut(&str)) -> GitResult<String> {
        run_with_progress(
            self.root(),
            &["fetch", "--all", "--prune", "--progress"],
            on_progress,
        )
    }

    /// Pulls the current branch from its upstream, the way the user's Git
    /// configuration says to combine the two.
    pub fn pull(&self, on_progress: impl FnMut(&str)) -> GitResult<String> {
        run_with_progress(self.root(), &["pull", "--progress"], on_progress)
    }

    /// Pushes the current branch. A branch with no upstream is published to
    /// `origin` (or the only remote) and set to track it.
    pub fn push(&self, on_progress: impl FnMut(&str)) -> GitResult<String> {
        if self.status()?.head.upstream.is_some() {
            return run_with_progress(self.root(), &["push", "--progress"], on_progress);
        }
        let remotes = self.git(&["remote"])?.stdout;
        let remote = remotes
            .lines()
            .find(|name| *name == "origin")
            .or_else(|| remotes.lines().next())
            .ok_or_else(|| GitError::Failed {
                command: "push".to_string(),
                message: "This repository has no remote to push to.".to_string(),
            })?;
        run_with_progress(
            self.root(),
            &["push", "--progress", "-u", remote, "HEAD"],
            on_progress,
        )
    }

    /// Pushes the current branch over its upstream, replacing what is
    /// there: for a branch whose history was rewritten, as when a commit is
    /// amended after it was pushed.
    ///
    /// Git is asked to refuse when that would take away work this clone
    /// never had. `--force-with-lease` holds the push to the upstream as it
    /// was last fetched, and `--force-if-includes` to commits that have been
    /// part of the local branch — so what someone else pushed, even if a
    /// fetch has brought it in since, is not overwritten.
    pub fn force_push(&self, on_progress: impl FnMut(&str)) -> GitResult<String> {
        if self.status()?.head.upstream.is_none() {
            return Err(GitError::Failed {
                command: "push".to_string(),
                message: "This branch is not on a remote yet. An ordinary push publishes it."
                    .to_string(),
            });
        }
        run_with_progress(
            self.root(),
            &[
                "push",
                "--progress",
                "--force-with-lease",
                "--force-if-includes",
            ],
            on_progress,
        )
    }

    /// The upstream's commits that the current branch does not have — what
    /// a force push takes off the upstream. Newest first, each as its short
    /// hash and subject, `limit` at most.
    pub fn upstream_only(&self, limit: usize) -> GitResult<Vec<String>> {
        let count = format!("-n{limit}");
        let listed = self.git(&["log", "--format=%h %s", &count, "HEAD..@{upstream}"])?;
        Ok(listed.stdout.lines().map(str::to_string).collect())
    }
}
