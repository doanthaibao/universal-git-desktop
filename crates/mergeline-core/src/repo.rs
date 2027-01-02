//! The state of a repository: working tree status, branches and commits.

/// What happened to a path, on one side (index or working tree) of the status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
}

impl Change {
    /// A one-letter label, as Git prints it.
    pub fn letter(self) -> char {
        match self {
            Change::Modified => 'M',
            Change::Added => 'A',
            Change::Deleted => 'D',
            Change::Renamed => 'R',
            Change::Copied => 'C',
            Change::TypeChanged => 'T',
        }
    }

    /// A word for screen readers and tooltips.
    pub fn word(self) -> &'static str {
        match self {
            Change::Modified => "Modified",
            Change::Added => "Added",
            Change::Deleted => "Deleted",
            Change::Renamed => "Renamed",
            Change::Copied => "Copied",
            Change::TypeChanged => "Type changed",
        }
    }
}

/// One path in the working tree status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    pub path: String,
    /// The path before a staged rename or copy.
    pub orig_path: Option<String>,
    /// The change staged in the index, if any.
    pub index: Option<Change>,
    /// The change in the working tree that is not staged, if any.
    pub worktree: Option<Change>,
    /// Git does not track this file yet.
    pub untracked: bool,
    /// The path is in a merge conflict.
    pub conflicted: bool,
}

/// Where `HEAD` points and how it relates to its upstream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    /// The checked-out branch; `None` when `HEAD` is detached.
    pub branch: Option<String>,
    /// The commit `HEAD` points at; `None` in a repository with no commits.
    pub oid: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// The result of `git status`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub head: Head,
    pub entries: Vec<StatusEntry>,
    /// How many stashes there are, where Git says so (2.35 and later); zero
    /// before that. It lets a poll of the status notice a new stash.
    pub stashes: u32,
}

/// Uncommitted changes that were set aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stash {
    /// The commit Git keeps the changes in. Unlike the position in the list,
    /// it stays the same when other stashes come and go.
    pub oid: String,
    /// When it was made, in seconds since the Unix epoch.
    pub time: i64,
    /// The branch it was made on; `None` when `HEAD` was detached.
    pub branch: Option<String>,
    /// What the user called it, if anything.
    pub message: Option<String>,
}

impl Stash {
    /// What to call it in the interface.
    pub fn title(&self) -> String {
        match (&self.message, &self.branch) {
            (Some(message), _) => message.clone(),
            (None, Some(branch)) => format!("Changes on {branch}"),
            (None, None) => "Changes on no branch".to_string(),
        }
    }
}

impl Status {
    /// Entries with a staged change.
    pub fn staged(&self) -> impl Iterator<Item = &StatusEntry> {
        self.entries.iter().filter(|e| e.index.is_some())
    }

    /// Entries with an unstaged change, untracked and conflicted files included.
    pub fn unstaged(&self) -> impl Iterator<Item = &StatusEntry> {
        self.entries.iter().filter(|e| e.worktree.is_some())
    }
}

/// A local or remote-tracking branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// The short name: `main`, or `origin/main` for a remote-tracking branch.
    pub name: String,
    pub remote: bool,
    pub oid: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// The upstream is configured but no longer exists on the remote.
    pub upstream_gone: bool,
    /// This is the checked-out branch.
    pub current: bool,
    /// Committer time of the tip, in seconds since the Unix epoch.
    pub updated: i64,
    pub subject: String,
}

/// One commit in the history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub oid: String,
    pub short_oid: String,
    pub author: String,
    pub email: String,
    /// Author time, in seconds since the Unix epoch.
    pub time: i64,
    pub parents: Vec<String>,
    pub subject: String,
    /// Branch and tag names pointing at this commit, as Git decorates them.
    pub refs: Vec<String>,
}
