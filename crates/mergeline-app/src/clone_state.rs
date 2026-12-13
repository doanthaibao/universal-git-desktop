//! Searching and cloning repositories from the forges the user signed into.

use std::path::PathBuf;
use std::sync::Arc;

use dioxus::prelude::*;

use mergeline_core::review::ForgeKind;
use mergeline_forge::{Account, Forge, RepoSummary};
use mergeline_git::clone_repository;

use crate::review_state::ReviewState;
use crate::state::{AppState, blocking};

/// One repository the search found, with the sign-in that can clone it.
#[derive(Clone)]
pub struct Hit {
    pub account: Account,
    pub client: Arc<dyn Forge>,
    pub repo: RepoSummary,
}

impl PartialEq for Hit {
    fn eq(&self, other: &Self) -> bool {
        self.account == other.account && self.repo == other.repo
    }
}

/// The clone-a-repository panel on Home. The signals are created in the
/// app's root, so work they are in the middle of survives the panel closing.
#[derive(Clone, Copy)]
pub struct CloneState {
    pub query: Signal<String>,
    pub hits: Signal<Vec<Hit>>,
    pub searching: Signal<bool>,
    /// The forge the list is narrowed to; `None` searches every account.
    pub filter: Signal<Option<Account>>,
    /// The hit the user picked, as its index in `hits`.
    pub selected: Signal<Option<usize>>,
    /// How many of the hits are on show; the rest wait behind "Show more".
    pub shown: Signal<usize>,
    /// Counts keystrokes, so a slow search never answers a newer question.
    pub generation: Signal<u64>,
    /// The last thing Git said while a clone runs; `None` when idle.
    pub progress: Signal<Option<String>>,
}

/// How many repositories a page of the list holds.
pub const PAGE: usize = 10;

impl CloneState {
    pub fn new() -> Self {
        CloneState {
            query: Signal::new(String::new()),
            hits: Signal::new(Vec::new()),
            searching: Signal::new(false),
            filter: Signal::new(None),
            selected: Signal::new(None),
            shown: Signal::new(PAGE),
            generation: Signal::new(0),
            progress: Signal::new(None),
        }
    }

    /// The accounts the combobox can narrow to: those with a sign-in.
    pub fn signed_in_accounts(&self, reviews: ReviewState) -> Vec<Account> {
        let mut reviews = reviews;
        reviews
            .all_accounts()
            .into_iter()
            .filter(|account| reviews.client(account).is_some())
            .collect()
    }

    /// Types a little and waits: if nothing newer was typed in the pause,
    /// the search runs. This is what makes searching feel like a search
    /// engine instead of a form.
    pub async fn search_soon(mut self, state: AppState, reviews: ReviewState) {
        let generation = *self.generation.peek() + 1;
        self.generation.set(generation);
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        if *self.generation.peek() == generation {
            self.search(state, reviews).await;
        }
    }

    /// Searches every signed-in forge for the query now in the box.
    pub async fn search(mut self, mut state: AppState, reviews: ReviewState) {
        // Searches may overlap: a newer one invalidates the older through the
        // generation, whose results are then dropped rather than shown.
        let query = self.query.peek().clone();
        let generation = *self.generation.peek() + 1;
        self.generation.set(generation);
        self.searching.set(true);
        self.hits.set(Vec::new());
        self.selected.set(None);
        self.shown.set(PAGE);
        // Clients are built here, on the interface side: only they cross into
        // the worker thread, never the signals.
        let mut reviews = reviews;
        let mut signed_in = Vec::new();
        for account in reviews.all_accounts() {
            if self
                .filter
                .peek()
                .as_ref()
                .is_some_and(|only| *only != account)
            {
                continue;
            }
            if let Some(client) = reviews.client(&account) {
                signed_in.push((account, client));
            }
        }
        if signed_in.is_empty() {
            self.searching.set(false);
            return;
        }
        let (found, failures) = blocking(move || {
            let mut found = Vec::new();
            let mut failures = Vec::new();
            for (account, client) in signed_in {
                match client.repositories(&query) {
                    Ok(repos) => found.extend(repos.into_iter().map(|repo| Hit {
                        account: account.clone(),
                        client: client.clone(),
                        repo,
                    })),
                    Err(err) => failures.push(format!(
                        "{}: {err}",
                        host_label(account.kind, &account.host)
                    )),
                }
            }
            found.sort_by_key(|hit| -hit.repo.updated);
            (found, failures)
        })
        .await;
        if *self.generation.peek() != generation {
            return;
        }
        self.hits.set(found);
        self.searching.set(false);
        if self.hits.peek().is_empty()
            && let Some(first) = failures.into_iter().next()
        {
            state.fail(format!("Nothing found. {first}"));
        }
    }

    /// Clones `hit` beneath `parent` and opens it in the app.
    pub async fn clone(mut self, mut state: AppState, hit: Hit, parent: PathBuf) {
        let name = hit
            .repo
            .full_name
            .rsplit('/')
            .next()
            .unwrap_or("repository")
            .to_string();
        let dest = parent.join(&name);
        if dest.exists() {
            state.fail(format!("{} already exists.", dest.display()));
            return;
        }
        self.progress
            .set(Some(format!("Cloning {}…", hit.repo.full_name)));
        let url = hit.repo.clone_url.clone();
        let auth = hit.client.clone_authorization();
        // Git's progress crosses to the interface over a channel, since a
        // signal cannot go into the worker thread.
        let (send, mut receive) = tokio::sync::mpsc::unbounded_channel::<String>();
        let mut progress = self.progress;
        let listener = spawn(async move {
            while let Some(line) = receive.recv().await {
                progress.set(Some(line));
            }
        });
        let result = blocking(move || {
            clone_repository(
                &url,
                &dest,
                if auth.is_empty() { None } else { Some(&auth) },
                move |line| {
                    let _ = send.send(line.to_string());
                },
            )
            .map(|_| dest)
        })
        .await;
        listener.cancel();
        match result {
            Ok(dest) => {
                self.progress.set(None);
                self.hits.set(Vec::new());
                self.query.set(String::new());
                state.open(dest).await;
            }
            Err(err) => {
                self.progress.set(None);
                state.fail(err);
            }
        }
    }
}

impl CloneState {
    /// Moves the selection by `step` rows, wrapping around the ends. With
    /// nothing chosen yet, down picks the first row and up the last.
    pub fn move_selection(mut self, step: isize) {
        let count = self.hits.peek().len().min(*self.shown.peek());
        if count == 0 {
            return;
        }
        let next = match (*self.selected.peek()).map(|index| index as isize) {
            None => {
                if step > 0 {
                    0
                } else {
                    count - 1
                }
            }
            Some(current) => (current + step).rem_euclid(count as isize) as usize,
        };
        self.selected.set(Some(next));
    }
}

/// What the little host tag on a hit says.
pub fn host_label(kind: ForgeKind, host: &str) -> String {
    let plain = match kind {
        ForgeKind::GitHub => "GitHub",
        ForgeKind::GitLab => "GitLab",
        ForgeKind::Bitbucket => "Bitbucket",
    };
    let public = match kind {
        ForgeKind::GitHub => "github.com",
        ForgeKind::GitLab => "gitlab.com",
        ForgeKind::Bitbucket => "bitbucket.org",
    };
    if host == public {
        plain.to_string()
    } else {
        format!("{plain} · {host}")
    }
}
