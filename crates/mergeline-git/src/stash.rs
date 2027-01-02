//! Stashes: setting uncommitted changes aside and bringing them back.

use mergeline_core::diff::DiffFile;
use mergeline_core::repo::{Branch, Stash};

use crate::command::{GitError, GitResult, run};
use crate::diff;
use crate::repo::Repo;

/// Separates the fields of one stash in `git stash list` output.
const FIELD: char = '\x1f';
/// Ends one stash in `git stash list` output.
const RECORD: char = '\x1e';

/// How bringing a stash back ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restored {
    /// Its changes are in the working tree again.
    Cleanly,
    /// Its changes are back, but some collide with what the files say now.
    /// Git marked those files as conflicted, and the stash is kept.
    WithConflicts,
}

fn refusal(message: impl Into<String>) -> GitError {
    GitError::Failed {
        command: "stash".to_string(),
        message: message.into(),
    }
}

/// Reads one record: id, time, and the line Git keeps about the stash,
/// either `On main: the message` or `WIP on main: 1a2b3c4 a commit`.
fn parse_stash(record: &str) -> Option<Stash> {
    let mut fields = record.trim_start_matches('\n').splitn(3, FIELD);
    let oid = fields.next().filter(|oid| !oid.is_empty())?.to_string();
    let time = fields.next()?.parse().unwrap_or(0);
    let line = fields.next()?;
    let (unnamed, rest) = match line.strip_prefix("WIP on ") {
        Some(rest) => (true, rest),
        None => (false, line.strip_prefix("On ").unwrap_or_default()),
    };
    // A branch name cannot hold a colon, so the first one ends it.
    let (branch, message) = match rest.split_once(": ") {
        Some((branch, message)) => (Some(branch), message),
        // `git stash store` takes any words at all.
        None => (None, line),
    };
    Some(Stash {
        oid,
        time,
        branch: branch
            .filter(|name| *name != "(no branch)")
            .map(str::to_string),
        message: (!unnamed && !message.is_empty()).then(|| message.to_string()),
    })
}

impl Repo {
    /// The stashes, newest first.
    pub fn stashes(&self) -> GitResult<Vec<Stash>> {
        let output = self.git(&["stash", "list", "--format=%H%x1f%ct%x1f%gs%x1e"])?;
        Ok(output
            .stdout
            .split(RECORD)
            .filter_map(parse_stash)
            .collect())
    }

    /// The commit a name stands for, or `None` when there is no such name.
    fn resolve(&self, name: &str) -> GitResult<Option<String>> {
        let output = run(
            self.root(),
            &["rev-parse", "--verify", "-q", name],
            None,
            &[1],
        )?;
        Ok((output.code == 0).then(|| output.stdout.trim().to_string()))
    }

    /// Whether a merge has been started and not yet committed or aborted.
    pub fn merging(&self) -> GitResult<bool> {
        Ok(self.resolve("MERGE_HEAD")?.is_some())
    }

    /// Sets every uncommitted change aside, staged, unstaged and untracked,
    /// leaving the working tree as the last commit has it. Ignored files stay
    /// where they are. Returns the stash's id, or `None` when there was
    /// nothing to set aside.
    pub fn stash(&self, message: &str) -> GitResult<Option<String>> {
        // Git would stash here too, and in cleaning up forget that a merge
        // was going on: the next commit would then not be a merge.
        for (name, doing) in [
            ("MERGE_HEAD", "merge"),
            ("CHERRY_PICK_HEAD", "cherry-pick"),
            ("REVERT_HEAD", "revert"),
        ] {
            if self.resolve(name)?.is_some() {
                return Err(refusal(format!(
                    "A {doing} is in progress, and stashing would lose track of it. Commit or abort it first."
                )));
            }
        }
        if self.status()?.entries.iter().any(|entry| entry.conflicted) {
            return Err(refusal("Resolve the conflicted files first, then stash."));
        }
        let before = self.resolve("refs/stash")?;
        let mut args = vec!["stash", "push", "-q", "--include-untracked"];
        let message = message.trim();
        if !message.is_empty() {
            args.extend(["-m", message]);
        }
        self.git(&args)?;
        let after = self.resolve("refs/stash")?;
        Ok(after.filter(|oid| before.as_ref() != Some(oid)))
    }

    /// Brings a stash's changes back into the working tree, with what was
    /// staged staged again where that is still possible. The stash is then
    /// removed, unless `keep` is set or its changes met a conflict.
    pub fn restore_stash(&self, oid: &str, keep: bool) -> GitResult<Restored> {
        // Git brings tracked files back before it notices that an untracked
        // one is in the way, and would stop halfway. Look first.
        let in_the_way: Vec<String> = self
            .stashed_untracked(oid)?
            .into_iter()
            .filter(|path| self.root().join(path).symlink_metadata().is_ok())
            .collect();
        if !in_the_way.is_empty() {
            return Err(refusal(format!(
                "The stash holds new files that already exist here:\n{}\nMove or delete them, then restore the stash again. Nothing was changed.",
                in_the_way.join("\n")
            )));
        }
        let conflicted = || -> GitResult<bool> {
            Ok(self.status()?.entries.iter().any(|entry| entry.conflicted))
        };
        if conflicted()? {
            return Err(refusal(
                "Resolve the conflicted files first, then restore the stash.",
            ));
        }
        let mut applied = self.git(&["stash", "apply", "-q", "--index", oid]);
        // What was staged no longer fits the index. Git has changed nothing
        // yet; the changes can still come back, all of them unstaged.
        if matches!(&applied, Err(err) if err.to_string().contains("without --index")) {
            applied = self.git(&["stash", "apply", "-q", oid]);
        }
        if let Err(err) = applied {
            return if conflicted()? {
                Ok(Restored::WithConflicts)
            } else {
                Err(err)
            };
        }
        if !keep {
            self.drop_stash(oid)?;
        }
        Ok(Restored::Cleanly)
    }

    /// Deletes a stash and the changes in it. Callers confirm with the user
    /// first.
    pub fn drop_stash(&self, oid: &str) -> GitResult<()> {
        // Git deletes by position, and positions shift when a stash is made
        // or dropped elsewhere, so the position is looked up at the last
        // moment.
        let index = self
            .stashes()?
            .iter()
            .position(|stash| stash.oid == oid)
            .ok_or_else(|| refusal("This stash no longer exists."))?;
        self.git(&["stash", "drop", "-q", &format!("stash@{{{index}}}")])
            .map(drop)
    }

    /// The untracked files a stash holds.
    fn stashed_untracked(&self, oid: &str) -> GitResult<Vec<String>> {
        // Git keeps them in a third parent, there only when there are any.
        let Some(untracked) = self.resolve(&format!("{oid}^3"))? else {
            return Ok(Vec::new());
        };
        let listed = self.git(&["ls-tree", "-r", "-z", "--name-only", &untracked])?;
        Ok(listed
            .stdout
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect())
    }

    /// What a stash holds, against the commit it was made on: changed files
    /// first, then the untracked ones. With `ignore_whitespace`, lines that
    /// differ only in spacing are left out.
    pub fn stash_diff(&self, oid: &str, ignore_whitespace: bool) -> GitResult<Vec<DiffFile>> {
        let whitespace = if ignore_whitespace {
            "-w"
        } else {
            "--no-ext-diff"
        };
        let shared = ["--no-color", "--no-ext-diff", "-M", whitespace];
        let base = format!("{oid}^1");
        let mut args = vec!["diff"];
        args.extend(shared);
        args.extend([base.as_str(), oid]);
        let mut files = diff::parse(&self.git(&args)?.stdout);
        if let Some(untracked) = self.resolve(&format!("{oid}^3"))? {
            let mut args = vec!["diff-tree", "-p", "--root", "--no-commit-id"];
            args.extend(shared);
            args.push(&untracked);
            files.extend(diff::parse(&self.git(&args)?.stdout));
        }
        Ok(files)
    }

    /// Stashes every uncommitted change, then switches to `branch`. When the
    /// switch fails all the same, the changes are put back.
    pub fn stash_and_switch(&self, branch: &Branch) -> GitResult<()> {
        let stashed = self.stash("")?;
        let switched = self.switch_branch(branch);
        if let (Err(err), Some(oid)) = (&switched, &stashed)
            && !matches!(self.restore_stash(oid, false), Ok(Restored::Cleanly))
        {
            return Err(refusal(format!(
                "{err}\nYour changes are kept in the newest stash."
            )));
        }
        switched
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stash_lines_give_the_branch_and_the_message() {
        let read = |line: &str| {
            let stash = parse_stash(&format!("\nabc\x1f42\x1f{line}")).unwrap();
            assert_eq!((stash.oid.as_str(), stash.time), ("abc", 42));
            (stash.branch, stash.message)
        };
        let some = |text: &str| Some(text.to_string());
        assert_eq!(
            read("On fix/login: try: again"),
            (some("fix/login"), some("try: again"))
        );
        assert_eq!(
            read("WIP on main: 1a2b3c4 A commit"),
            (some("main"), None),
            "Git's own words are not a message"
        );
        assert_eq!(read("On (no branch): x"), (None, some("x")));
        assert_eq!(read("stored by hand"), (None, some("stored by hand")));
        assert_eq!(parse_stash("\n"), None);
    }
}
