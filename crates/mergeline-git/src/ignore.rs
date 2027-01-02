//! Ignoring changed files: the rules on offer, and writing one to `.gitignore`.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use mergeline_core::repo::{Change, StatusEntry};

use crate::command::{GitError, GitResult, run};
use crate::repo::Repo;

const IGNORE_FILE: &str = ".gitignore";

/// What an ignore rule covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IgnoreScope {
    /// The one path.
    File,
    /// Everything new in this folder, named from the top of the repository.
    Folder(String),
    /// Every new file with this extension, anywhere in the repository.
    Extension(String),
}

/// One way to ignore a changed file, with the line it adds to `.gitignore`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreRule {
    pub scope: IgnoreScope,
    pub pattern: String,
}

/// `text` with the characters that mean something in a pattern escaped.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '?' | '[') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    // Git drops trailing spaces unless they are escaped.
    let kept = escaped.trim_end_matches(' ').len();
    let spaces = escaped.len() - kept;
    escaped.truncate(kept);
    escaped.push_str(&"\\ ".repeat(spaces));
    escaped
}

/// The ways one unstaged change can be ignored, narrowest first. Empty when
/// ignoring makes no sense for it.
///
/// A file Git already tracks is not affected by `.gitignore` until it stops
/// being tracked, which is done to that file alone, so wider rules are
/// offered only for untracked files.
pub fn ignore_rules(entry: &StatusEntry) -> Vec<IgnoreRule> {
    let path = entry.path.trim_end_matches('/');
    let name = path.rsplit('/').next().unwrap_or(path);
    if entry.conflicted
        || !matches!(
            entry.worktree,
            Some(Change::Added | Change::Modified | Change::TypeChanged)
        )
        || name == IGNORE_FILE
        // A rule is one line, so a name with a line break cannot have one.
        || path.contains(['\n', '\r'])
    {
        return Vec::new();
    }
    // Git lists a repository nested in this one as a single path with a slash.
    let folder = entry.path.ends_with('/');
    let mut rules = vec![IgnoreRule {
        scope: IgnoreScope::File,
        pattern: if folder {
            format!("/{}/", escape(path))
        } else {
            format!("/{}", escape(path))
        },
    }];
    if !entry.untracked {
        return rules;
    }
    let mut inner = path;
    while let Some((parent, _)) = inner.rsplit_once('/') {
        rules.push(IgnoreRule {
            scope: IgnoreScope::Folder(parent.to_string()),
            pattern: format!("/{}/", escape(parent)),
        });
        inner = parent;
    }
    if !folder
        && let Some((stem, extension)) = name.rsplit_once('.')
        && !stem.is_empty()
        && !extension.is_empty()
    {
        rules.push(IgnoreRule {
            scope: IgnoreScope::Extension(extension.to_string()),
            pattern: format!("*.{}", escape(extension)),
        });
    }
    rules
}

/// The ignore file's content with `pattern` as its last line, keeping the
/// line endings it already uses.
fn with_rule(content: &[u8], pattern: &str) -> Vec<u8> {
    let ending: &[u8] = if content.windows(2).any(|pair| pair == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    let mut new = content.to_vec();
    if !new.is_empty() && !new.ends_with(b"\n") {
        new.extend_from_slice(ending);
    }
    new.extend_from_slice(pattern.as_bytes());
    new.extend_from_slice(ending);
    new
}

fn refused(message: String) -> GitError {
    GitError::Failed {
        command: "ignore".to_string(),
        message,
    }
}

impl Repo {
    /// Adds `rule` to the `.gitignore` at the top of the repository. A file
    /// Git tracks also stops being tracked: it stays on disk, and its removal
    /// from the repository is staged. When the file would still not be
    /// ignored, everything is put back and the reason returned.
    pub fn ignore(&self, entry: &StatusEntry, rule: &IgnoreRule) -> GitResult<()> {
        if entry.untracked {
            return self.add_ignore_rule(entry, rule);
        }
        if entry.index.is_some() {
            return Err(refused(format!(
                "{} also has staged changes. Unstage them first, then ignore it.",
                entry.path
            )));
        }
        if self.root().join(&entry.path).is_dir() {
            return Err(refused(format!(
                "{} is a submodule, which cannot be ignored here.",
                entry.path
            )));
        }
        // The path is a name, not a pattern that could match other files.
        self.git(&[
            "--literal-pathspecs",
            "rm",
            "--cached",
            "-q",
            "--",
            &entry.path,
        ])?;
        self.add_ignore_rule(entry, rule).inspect_err(|_| {
            // Nothing was staged for it, so the index goes back as it was.
            let _ = self.git(&["--literal-pathspecs", "reset", "-q", "--", &entry.path]);
        })
    }

    fn add_ignore_rule(&self, entry: &StatusEntry, rule: &IgnoreRule) -> GitResult<()> {
        if self.is_ignored(&entry.path)? {
            return Ok(());
        }
        let file = self.root().join(IGNORE_FILE);
        let failed = |err| refused(format!("{IGNORE_FILE} could not be changed: {err}."));
        let before = match fs::read(&file) {
            Ok(content) => Some(content),
            Err(err) if err.kind() == ErrorKind::NotFound => None,
            Err(err) => return Err(failed(err)),
        };
        let content = with_rule(before.as_deref().unwrap_or_default(), &rule.pattern);
        fs::write(&file, content).map_err(failed)?;
        let ignored = self.is_ignored(&entry.path);
        if matches!(ignored, Ok(true)) {
            return Ok(());
        }
        restore(&file, before.as_deref()).map_err(failed)?;
        ignored?;
        Err(refused(format!(
            "{} was not ignored: a {IGNORE_FILE} in one of its folders says to keep it.",
            entry.path
        )))
    }

    fn is_ignored(&self, path: &str) -> GitResult<bool> {
        // The prefix keeps a name that starts with ":" from being read as
        // Git's path syntax. Without `--no-index`, a name such as "a[b]" is
        // taken as a pattern, and a tracked "ab" makes the answer no.
        // Exit code 1 means no rule ignores the path.
        let path = format!("./{path}");
        let output = run(
            self.root(),
            &["check-ignore", "-q", "--no-index", "--", &path],
            None,
            &[1],
        )?;
        Ok(output.code == 0)
    }
}

fn restore(file: &Path, before: Option<&[u8]>) -> std::io::Result<()> {
    match before {
        Some(content) => fs::write(file, content),
        None => fs::remove_file(file),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn untracked(path: &str) -> StatusEntry {
        StatusEntry {
            path: path.to_string(),
            orig_path: None,
            index: None,
            worktree: Some(Change::Added),
            untracked: true,
            conflicted: false,
        }
    }

    fn patterns(entry: &StatusEntry) -> Vec<String> {
        ignore_rules(entry).into_iter().map(|r| r.pattern).collect()
    }

    #[test]
    fn an_untracked_file_offers_itself_its_folders_and_its_type() {
        assert_eq!(
            patterns(&untracked("a/b/c.tar.gz")),
            ["/a/b/c.tar.gz", "/a/b/", "/a/", "*.gz"]
        );
        assert_eq!(patterns(&untracked(".env")), ["/.env"]);
        assert_eq!(
            patterns(&untracked("lib/nested/")),
            ["/lib/nested/", "/lib/"]
        );
    }

    #[test]
    fn special_characters_are_escaped() {
        assert_eq!(patterns(&untracked("a[1]*?\\ ")), ["/a\\[1]\\*\\?\\\\\\ "]);
    }

    #[test]
    fn only_changes_that_can_be_ignored_offer_rules() {
        let tracked = StatusEntry {
            worktree: Some(Change::Modified),
            untracked: false,
            ..untracked("a/b.txt")
        };
        assert_eq!(patterns(&tracked), ["/a/b.txt"]);
        let deleted = StatusEntry {
            worktree: Some(Change::Deleted),
            ..tracked.clone()
        };
        assert!(patterns(&deleted).is_empty());
        let conflicted = StatusEntry {
            conflicted: true,
            ..tracked
        };
        assert!(patterns(&conflicted).is_empty());
        assert!(patterns(&untracked("a/.gitignore")).is_empty());
        assert!(patterns(&untracked("a\nb")).is_empty());
    }

    #[test]
    fn a_rule_goes_on_its_own_line_in_the_files_line_endings() {
        assert_eq!(with_rule(b"", "/a"), b"/a\n");
        assert_eq!(with_rule(b"x", "/a"), b"x\n/a\n");
        assert_eq!(with_rule(b"x\r\ny", "/a"), b"x\r\ny\r\n/a\r\n");
    }
}
