//! Bitbucket Cloud, through its 2.0 REST API. Only bitbucket.org: self-hosted
//! Bitbucket (Data Center) is a different API.
//!
//! Two things shape this client. Bitbucket has no list of the pull requests
//! someone is reviewing, so the inbox is assembled per workspace and per
//! repository. And its sign-in is a user name and API token together, sent as
//! basic auth.

use std::collections::HashSet;
use std::sync::OnceLock;

use base64::Engine;
use mergeline_core::diff::DiffFile;
use mergeline_core::review::{
    Anchor, Checks, Comment, ForgeKind, LineTarget, MergeMethod, MergeOffer, Request,
    RequestCommit, RequestDetail, RequestId, Resolution, Side, Thread, Version, parse_timestamp,
};
use mergeline_core::unified;
use serde::Deserialize;
use serde_json::json;

use crate::http::{Http, encode};
use crate::{Forge, ForgeError, ForgeResult, RepoSummary};

/// The most pages read for one list; Bitbucket pages hold up to 100 items.
const MAX_PAGES: usize = 50;
/// The most repositories of one workspace searched for review requests.
const REPO_LIMIT: usize = 100;
/// How many repositories are asked for review requests at once.
const REVIEW_PARALLEL: usize = 8;

pub struct Bitbucket {
    http: Http,
    authorization: String,
    viewer: OnceLock<BbUser>,
}

/// A user as Bitbucket returns one. Newer accounts often have no nickname,
/// so the display name is the fallback.
#[derive(Debug, Clone, Deserialize)]
struct BbUser {
    #[serde(default)]
    nickname: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    uuid: String,
}

impl BbUser {
    fn label(&self) -> String {
        if self.nickname.is_empty() {
            self.display_name.clone()
        } else {
            self.nickname.clone()
        }
    }
}

#[derive(Deserialize)]
struct BbRepo {
    full_name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    is_private: bool,
    #[serde(default)]
    updated_on: String,
    links: BbRepoLinks,
}

#[derive(Deserialize)]
struct BbRepoLinks {
    #[serde(default)]
    html: Option<BbLink>,
    #[serde(default)]
    clone: Vec<BbNamedLink>,
}

#[derive(Deserialize)]
struct BbLink {
    href: String,
}

#[derive(Deserialize)]
struct BbNamedLink {
    #[serde(default)]
    name: String,
    href: String,
}

#[derive(Deserialize)]
struct Page<T> {
    values: Vec<T>,
    next: Option<String>,
}

#[derive(Deserialize)]
struct Workspace {
    slug: String,
}

#[derive(Deserialize)]
struct Repo {
    slug: String,
}

#[derive(Deserialize)]
struct Links {
    html: Link,
}

#[derive(Deserialize)]
struct Link {
    href: String,
}

#[derive(Deserialize)]
struct Pull {
    id: u64,
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    draft: bool,
    author: BbUser,
    #[serde(default)]
    participants: Vec<Participant>,
    source: Endpoint,
    destination: Endpoint,
    links: Links,
    updated_on: String,
}

#[derive(Deserialize)]
struct Endpoint {
    branch: Branch,
    commit: Hashed,
    #[serde(default)]
    repository: Option<RepoName>,
}

#[derive(Deserialize)]
struct RepoName {
    full_name: String,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
    /// The ways the repository lets a pull request into this branch; sent
    /// only when asked for, and only for a destination.
    #[serde(default)]
    merge_strategies: Vec<String>,
    #[serde(default)]
    default_merge_strategy: Option<String>,
}

/// Bitbucket's name for each way of merging, among those the branch allows.
/// "Rebase" is its rebase-then-fast-forward, or a plain fast-forward where
/// that is all the branch takes.
fn strategy(method: MergeMethod, allowed: &[String]) -> Option<&'static str> {
    let has = |name: &str| allowed.is_empty() || allowed.iter().any(|one| one == name);
    match method {
        MergeMethod::Merge => has("merge_commit").then_some("merge_commit"),
        MergeMethod::Squash => has("squash").then_some("squash"),
        MergeMethod::Rebase if allowed.iter().any(|one| one == "rebase_fast_forward") => {
            Some("rebase_fast_forward")
        }
        MergeMethod::Rebase => allowed
            .iter()
            .any(|one| one == "fast_forward")
            .then_some("fast_forward"),
    }
}

/// The ways to merge into `branch`, its default first.
fn merge_methods(branch: &Branch) -> Vec<MergeMethod> {
    let mut methods: Vec<MergeMethod> =
        [MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase]
            .into_iter()
            .filter(|method| strategy(*method, &branch.merge_strategies).is_some())
            .collect();
    if let Some(default) = branch.default_merge_strategy.as_deref() {
        methods.sort_by_key(|method| strategy(*method, &branch.merge_strategies) != Some(default));
    }
    methods
}

#[derive(Deserialize)]
struct Hashed {
    hash: String,
}

#[derive(Deserialize)]
struct Participant {
    user: BbUser,
    #[serde(default)]
    approved: bool,
    #[serde(default)]
    state: Option<String>,
}

#[derive(Deserialize)]
struct PullCommit {
    hash: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    date: String,
    #[serde(default)]
    author: Option<RawAuthor>,
}

#[derive(Deserialize)]
struct RawAuthor {
    #[serde(default)]
    raw: String,
    #[serde(default)]
    user: Option<BbUser>,
}

#[derive(Deserialize)]
struct Status {
    state: String,
}

#[derive(Deserialize)]
struct PullComment {
    id: u64,
    content: Content,
    user: BbUser,
    created_on: String,
    #[serde(default)]
    inline: Option<Inline>,
    #[serde(default)]
    parent: Option<Parent>,
    #[serde(default)]
    resolution: Option<serde_json::Value>,
    #[serde(default)]
    deleted: bool,
}

#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    raw: String,
}

#[derive(Deserialize)]
struct Inline {
    #[serde(default)]
    path: String,
    #[serde(default)]
    to: Option<u32>,
    #[serde(default)]
    from: Option<u32>,
}

#[derive(Deserialize)]
struct Parent {
    id: u64,
}

impl Bitbucket {
    /// `secret` is the user name and API token, sent as basic auth.
    pub fn new(base: &str, host: &str, user: &str, token: &str) -> Self {
        let auth = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{token}"));
        Bitbucket {
            http: Http::new(
                ForgeKind::Bitbucket,
                host,
                base,
                vec![
                    ("Authorization", format!("Basic {auth}")),
                    ("Accept", "application/json".to_string()),
                ],
            ),
            authorization: format!("Basic {auth}"),
            viewer: OnceLock::new(),
        }
    }

    /// `repositories/<workspace>/<slug>` for a repository's full name.
    /// The slash separates the two slugs, so each part is encoded on its own.
    fn repo_path(repo: &str) -> String {
        let parts: Vec<String> = repo.split('/').map(encode).collect();
        format!("repositories/{}", parts.join("/"))
    }

    /// The same, for one pull request. Bitbucket's addresses nest the pull
    /// request under its repository.
    fn pull_path(id: &RequestId) -> String {
        format!("{}/pullrequests/{}", Self::repo_path(&id.repo), id.number)
    }

    /// One pull request, with the people on it and the ways its target
    /// branch may be merged into, which Bitbucket sends only when asked.
    fn pull(&self, id: &RequestId) -> ForgeResult<Pull> {
        let fields = encode(
            "+participants,+reviewers,+destination.branch.merge_strategies,\
             +destination.branch.default_merge_strategy",
        );
        self.http
            .get(&format!("{}?fields={fields}", Self::pull_path(id)))
    }

    /// Reads a paged list, following each page's `next` address.
    fn get_all<T: for<'de> Deserialize<'de>>(&self, path: &str) -> ForgeResult<Vec<T>> {
        let joiner = if path.contains('?') { '&' } else { '?' };
        let mut address = format!("{path}{joiner}pagelen=100");
        let mut items = Vec::new();
        for _ in 0..MAX_PAGES {
            let page: Page<T> = self.http.get(&address)?;
            items.extend(page.values);
            match page.next {
                Some(next) => address = next,
                None => return Ok(items),
            }
        }
        Ok(items)
    }

    fn to_request(&self, pull: &Pull, viewer: &BbUser) -> Request {
        let repo = pull.repo_full_name().unwrap_or_default();
        let mine = |participant: &Participant| participant.user.uuid == viewer.uuid;
        Request {
            id: RequestId {
                kind: ForgeKind::Bitbucket,
                host: "bitbucket.org".to_string(),
                repo,
                number: pull.id,
            },
            title: pull.title.clone(),
            author: pull.author.label(),
            draft: pull.draft,
            updated: time(&pull.updated_on),
            url: pull.links.html.href.clone(),
            created_by_me: pull.author.uuid == viewer.uuid,
            reviewed_by_me: pull.participants.iter().any(|p| {
                mine(p) && (p.approved || p.state.as_deref() == Some("changes_requested"))
            }),
        }
    }

    /// Pull requests the viewer wrote or is reviewing, across their
    /// workspaces. There is no endpoint for the reviewing half, so each
    /// repository is asked.
    fn involved(&self) -> ForgeResult<(Vec<Pull>, BbUser)> {
        let viewer = self.viewer_user()?;
        let workspaces: Vec<Workspace> = self.get_all("workspaces?role=member")?;
        let mut pulls: Vec<Pull> = Vec::new();
        // Authored, per workspace. Reviewers and participants are not in a
        // list answer unless asked for.
        let fields = encode("+values.participants,+values.reviewers");
        for workspace in &workspaces {
            let authored: Vec<Pull> = self.get_all(&format!(
                "workspaces/{}/pullrequests/{}?state=OPEN&fields={fields}",
                encode(&workspace.slug),
                encode(&viewer.uuid),
            ))?;
            pulls.extend(authored);
        }
        // Reviewing, per repository: the only route the API offers. The
        // repositories are asked a few at a time, since what takes long is
        // the number of round trips, not the work.
        let query = encode(&format!("reviewers.uuid=\"{}\"", viewer.uuid));
        let mut repos = Vec::new();
        for workspace in &workspaces {
            let listed: Vec<Repo> = self.get_all(&format!(
                "repositories/{}?role=member",
                encode(&workspace.slug)
            ))?;
            repos.extend(
                listed
                    .iter()
                    .take(REPO_LIMIT)
                    .map(|repo| (workspace.slug.clone(), repo.slug.clone())),
            );
        }
        for chunk in repos.chunks(REVIEW_PARALLEL) {
            let answers = std::thread::scope(|scope| {
                chunk
                    .iter()
                    .map(|(workspace, slug)| {
                        scope.spawn(|| {
                            self.get_all::<Pull>(&format!(
                                "repositories/{}/{}/pullrequests?state=OPEN&q={query}&fields={fields}",
                                encode(workspace),
                                encode(slug),
                            ))
                        })
                    })
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|handle| {
                        handle.join().unwrap_or_else(|_| {
                            Err(ForgeError::Unexpected {
                                detail: "a repository scan did not finish".to_string(),
                            })
                        })
                    })
                    .collect::<Vec<_>>()
            });
            for answer in answers {
                pulls.extend(answer?);
            }
        }
        let mut seen = HashSet::new();
        pulls.retain(|pull| seen.insert(pull.links.html.href.clone()));
        Ok((pulls, viewer.clone()))
    }

    fn viewer_user(&self) -> ForgeResult<&BbUser> {
        if let Some(user) = self.viewer.get() {
            return Ok(user);
        }
        let user: BbUser = self.http.get("user")?;
        Ok(self.viewer.get_or_init(|| user))
    }
}

impl Pull {
    /// The repository's `workspace/slug`, from the destination end: a pull
    /// request lives in the repository it merges into.
    fn repo_full_name(&self) -> Option<String> {
        self.destination
            .repository
            .as_ref()
            .map(|repo| repo.full_name.clone())
    }
}

fn time(text: &str) -> i64 {
    parse_timestamp(text).unwrap_or(0)
}

impl Forge for Bitbucket {
    fn kind(&self) -> ForgeKind {
        ForgeKind::Bitbucket
    }

    fn host(&self) -> &str {
        "bitbucket.org"
    }

    fn repositories(&self, query: &str) -> ForgeResult<Vec<RepoSummary>> {
        let workspaces: Vec<Workspace> = self.get_all("workspaces?role=member")?;
        let mut out = Vec::new();
        let needle = query.trim().to_lowercase();
        for workspace in workspaces {
            let slug = workspace.slug;
            if slug.is_empty() {
                continue;
            }
            let mut path = format!(
                "repositories/{}?role=member&sort=-updated_on",
                encode(&slug)
            );
            if !needle.is_empty() {
                let wanted = encode(&format!("name~\"{needle}\""));
                path.push_str(&format!("&q={wanted}"));
            }
            for repo in self.get_all::<BbRepo>(&path)? {
                let clone_url = repo
                    .links
                    .clone
                    .iter()
                    .find(|link| link.name == "https")
                    .map(|link| link.href.clone())
                    .unwrap_or_default();
                if clone_url.is_empty() {
                    continue;
                }
                out.push(RepoSummary {
                    full_name: repo.full_name,
                    description: repo.description,
                    clone_url,
                    web_url: repo.links.html.map(|link| link.href).unwrap_or_default(),
                    updated: parse_timestamp(&repo.updated_on).unwrap_or(0),
                    private: repo.is_private,
                });
            }
        }
        Ok(out)
    }

    fn clone_authorization(&self) -> String {
        self.authorization.clone()
    }

    fn viewer(&self) -> ForgeResult<String> {
        Ok(self.viewer_user()?.label())
    }

    fn inbox(&self) -> ForgeResult<Vec<Request>> {
        let (pulls, viewer) = self.involved()?;
        Ok(pulls
            .iter()
            .map(|pull| self.to_request(pull, &viewer))
            .collect())
    }

    fn review_requests(&self) -> ForgeResult<Vec<Request>> {
        let (pulls, viewer) = self.involved()?;
        Ok(pulls
            .iter()
            .filter(|pull| pull.author.uuid != viewer.uuid)
            .map(|pull| self.to_request(pull, &viewer))
            .collect())
    }

    fn detail(&self, id: &RequestId) -> ForgeResult<RequestDetail> {
        let viewer = self.viewer_user()?.clone();
        let path = Self::pull_path(id);
        let pull = self.pull(id)?;
        let mut commits: Vec<PullCommit> = self.get_all(&format!("{path}/commits"))?;
        commits.sort_by_key(|commit| time(&commit.date));
        let statuses: Vec<Status> = self.get_all(&format!("{path}/statuses"))?;
        let mut checks = Checks::default();
        for status in &statuses {
            match status.state.as_str() {
                "SUCCESSFUL" => checks.passed += 1,
                "FAILED" | "STOPPED" => checks.failed += 1,
                _ => checks.pending += 1,
            }
        }
        let mine = |participant: &Participant| participant.user.uuid == viewer.uuid;
        Ok(RequestDetail {
            request: self.to_request(&pull, &viewer),
            body: pull.description.clone().unwrap_or_default(),
            source_branch: pull.source.branch.name.clone(),
            target_branch: pull.destination.branch.name.clone(),
            head_sha: pull.source.commit.hash.clone(),
            base_sha: pull.destination.commit.hash.clone(),
            start_sha: None,
            commits: commits
                .into_iter()
                .map(|commit| RequestCommit {
                    sha: commit.hash,
                    title: commit
                        .message
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                    author: commit
                        .author
                        .and_then(|author| {
                            author.user.map(|user| user.label()).or(Some(author.raw))
                        })
                        .unwrap_or_default(),
                })
                .collect(),
            checks,
            approved_by_me: pull.participants.iter().any(|p| mine(p) && p.approved),
            approvers: pull
                .participants
                .iter()
                .filter(|p| p.approved)
                .map(|p| p.user.label())
                .collect(),
            changes_requested_by: pull
                .participants
                .iter()
                .filter(|p| p.state.as_deref() == Some("changes_requested"))
                .map(|p| p.user.label())
                .collect(),
            merge: MergeOffer {
                blocked: pull.draft.then(|| "It is still a draft.".to_string()),
                methods: merge_methods(&pull.destination.branch),
            },
            can_delete: false,
        })
    }

    fn diff(&self, id: &RequestId) -> ForgeResult<Vec<DiffFile>> {
        let text = self
            .http
            .get_text(&format!("{}/diff", Self::pull_path(id)), "text/plain")?;
        Ok(unified::parse(&text))
    }

    /// Earlier states of the request, as on GitHub: any earlier commit, since
    /// Bitbucket keeps no record of pushes.
    fn versions(&self, id: &RequestId) -> ForgeResult<Vec<Version>> {
        let pull: Pull = self.http.get(&Self::pull_path(id))?;
        let head = pull.source.commit.hash.clone();
        let mut commits: Vec<PullCommit> =
            self.get_all(&format!("{}/commits", Self::pull_path(id)))?;
        commits.sort_by_key(|commit| std::cmp::Reverse(time(&commit.date)));
        Ok(commits
            .into_iter()
            .filter(|commit| commit.hash != head)
            .map(|commit| Version {
                label: format!(
                    "After {} {}",
                    &commit.hash[..commit.hash.len().min(7)],
                    commit.message.lines().next().unwrap_or_default()
                ),
                sha: commit.hash,
                created: time(&commit.date),
            })
            .collect())
    }

    fn diff_since(&self, id: &RequestId, from: &str, head: &str) -> ForgeResult<Vec<DiffFile>> {
        // Bitbucket's own diff endpoint takes two revisions; `from..head`
        // compares them directly, which is what "since that version" means.
        let text = self.http.get_text(
            &format!(
                "{}/diff/{}..{}",
                Self::repo_path(&id.repo),
                encode(from),
                encode(head)
            ),
            "text/plain",
        )?;
        Ok(unified::parse(&text))
    }

    fn threads(&self, id: &RequestId) -> ForgeResult<Vec<Thread>> {
        let comments: Vec<PullComment> =
            self.get_all(&format!("{}/comments?sort=created_on", Self::pull_path(id)))?;
        let mut threads = Vec::new();
        for root in comments.iter().filter(|c| c.parent.is_none() && !c.deleted) {
            let replies: Vec<&PullComment> = comments
                .iter()
                .filter(|c| c.parent.as_ref().is_some_and(|p| p.id == root.id) && !c.deleted)
                .collect();
            let anchor = root
                .inline
                .as_ref()
                .and_then(|inline| match (inline.to, inline.from) {
                    (Some(line), _) => Some(Anchor {
                        path: inline.path.clone(),
                        line,
                        side: Side::New,
                    }),
                    (None, Some(line)) => Some(Anchor {
                        path: inline.path.clone(),
                        line,
                        side: Side::Old,
                    }),
                    (None, None) => None,
                });
            let comment = |c: &PullComment| Comment {
                author: c.user.label(),
                body: c.content.raw.clone(),
                created: time(&c.created_on),
            };
            let mut all = vec![comment(root)];
            all.extend(replies.iter().map(|c| comment(c)));
            threads.push(Thread {
                id: root.id.to_string(),
                anchor,
                comments: all,
                can_reply: true,
                // Only a top-level inline comment can be resolved.
                resolution: root.inline.as_ref().map(|_| Resolution {
                    id: root.id.to_string(),
                    resolved: root.resolution.is_some(),
                }),
            });
        }
        Ok(threads)
    }

    fn comment(&self, id: &RequestId, body: &str) -> ForgeResult<()> {
        self.http.post(
            &format!("{}/comments", Self::pull_path(id)),
            Some(&json!({ "content": { "raw": body } })),
        )
    }

    fn comment_on_line(
        &self,
        detail: &RequestDetail,
        target: &LineTarget,
        body: &str,
    ) -> ForgeResult<()> {
        let (path, line_key, line) = match (target.new_line, target.old_line) {
            (Some(line), _) => (target.new_path.clone(), "to", line),
            (None, Some(line)) => (target.old_path.clone(), "from", line),
            (None, None) => {
                return Err(ForgeError::Unexpected {
                    detail: "the line has no number to attach a comment to".to_string(),
                });
            }
        };
        self.http.post(
            &format!("{}/comments", Self::pull_path(&detail.request.id)),
            Some(&json!({
                "content": { "raw": body },
                "inline": { "path": path, line_key: line },
            })),
        )
    }

    fn reply(&self, id: &RequestId, thread: &Thread, body: &str) -> ForgeResult<()> {
        let parent: u64 = thread.id.parse().map_err(|_| ForgeError::Unexpected {
            detail: "this thread cannot be replied to".to_string(),
        })?;
        self.http.post(
            &format!("{}/comments", Self::pull_path(id)),
            Some(&json!({
                "content": { "raw": body },
                "parent": { "id": parent },
            })),
        )
    }

    fn set_resolved(&self, id: &RequestId, thread: &Thread, resolved: bool) -> ForgeResult<()> {
        let resolution = thread
            .resolution
            .as_ref()
            .ok_or_else(|| ForgeError::Unexpected {
                detail: "this thread cannot be resolved".to_string(),
            })?;
        let path = format!("{}/comments/{}/resolve", Self::pull_path(id), resolution.id);
        if resolved {
            self.http.post(&path, None)
        } else {
            self.http.delete(&path)
        }
    }

    /// Bitbucket's request-changes carries no text, so what would go with the
    /// review is posted as a comment first.
    fn request_changes(&self, id: &RequestId, body: &str) -> ForgeResult<()> {
        if !body.trim().is_empty() {
            self.comment(id, body)?;
        }
        self.http
            .post(&format!("{}/request-changes", Self::pull_path(id)), None)
    }

    fn approve(&self, id: &RequestId) -> ForgeResult<()> {
        self.http
            .post(&format!("{}/approve", Self::pull_path(id)), None)
    }

    fn close(&self, id: &RequestId) -> ForgeResult<()> {
        self.http
            .post(&format!("{}/decline", Self::pull_path(id)), None)
    }

    fn delete(&self, _id: &RequestId) -> ForgeResult<()> {
        Err(ForgeError::Api {
            status: 400,
            message: "Bitbucket has no way to delete a pull request. Decline it instead."
                .to_string(),
        })
    }

    fn merge(&self, detail: &RequestDetail, method: MergeMethod) -> ForgeResult<()> {
        let id = &detail.request.id;
        // Bitbucket takes no commit to hold the merge to, so the head is
        // checked here: what merges is what the user was shown.
        let pull = self.pull(id)?;
        if pull.source.commit.hash != detail.head_sha {
            return Err(ForgeError::Api {
                status: 409,
                message: "The pull request has new commits. Look at them, then merge.".to_string(),
            });
        }
        let allowed = &pull.destination.branch.merge_strategies;
        let strategy = strategy(method, allowed).ok_or_else(|| ForgeError::Api {
            status: 400,
            message: format!("This repository does not allow \"{}\" here.", method.name()),
        })?;
        self.http.post(
            &format!("{}/merge", Self::pull_path(id)),
            Some(&json!({ "type": "pullrequest", "merge_strategy": strategy })),
        )
    }

    fn image(&self, url: &str) -> ForgeResult<(String, Vec<u8>)> {
        self.http.image(url)
    }

    fn revoke_approval(&self, id: &RequestId) -> ForgeResult<()> {
        self.http
            .delete(&format!("{}/approve", Self::pull_path(id)))
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;

    fn branch(strategies: &[&str], default: Option<&str>) -> Branch {
        Branch {
            name: "main".to_string(),
            merge_strategies: strategies.iter().map(|s| s.to_string()).collect(),
            default_merge_strategy: default.map(str::to_string),
        }
    }

    #[test]
    fn the_methods_are_the_branchs_strategies_with_its_default_first() {
        assert_eq!(
            merge_methods(&branch(
                &["merge_commit", "squash", "fast_forward"],
                Some("squash")
            )),
            [MergeMethod::Squash, MergeMethod::Merge, MergeMethod::Rebase]
        );
        // A branch that takes only squashes offers only that.
        assert_eq!(
            merge_methods(&branch(&["squash"], Some("squash"))),
            [MergeMethod::Squash]
        );
        // When Bitbucket does not say, the two every repository has.
        assert_eq!(
            merge_methods(&branch(&[], None)),
            [MergeMethod::Merge, MergeMethod::Squash]
        );
    }

    #[test]
    fn rebase_is_bitbuckets_rebase_or_else_its_fast_forward() {
        let both = [
            "fast_forward".to_string(),
            "rebase_fast_forward".to_string(),
        ];
        assert_eq!(
            strategy(MergeMethod::Rebase, &both),
            Some("rebase_fast_forward")
        );
        assert_eq!(
            strategy(MergeMethod::Rebase, &both[..1]),
            Some("fast_forward")
        );
        assert_eq!(strategy(MergeMethod::Rebase, &["squash".to_string()]), None);
        assert_eq!(strategy(MergeMethod::Merge, &["squash".to_string()]), None);
    }
}
