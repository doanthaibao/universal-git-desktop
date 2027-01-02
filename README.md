# Universal Git Desktop

A native Git client written in Rust: local Git work and merge/pull request
review on GitHub, GitLab and Bitbucket in one window. macOS first; Windows
and Linux follow.

[![ci](https://github.com/doanthaibao/universal-git-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/doanthaibao/universal-git-desktop/actions/workflows/ci.yml)

![Staging changes in the dark theme](docs/screenshots/changes.png)

Website: https://doanthaibao.github.io/universal-git-desktop/

If the app saves you time, you can [sponsor its development on GitHub](https://github.com/sponsors/doanthaibao).

Status: version 0.16, macOS. See [docs/PLAN.md](docs/PLAN.md) for what comes
next. Licensed under the [MIT License](LICENSE).

## Get the app

Download the `.dmg` from the
[latest release](https://github.com/doanthaibao/universal-git-desktop/releases/latest),
open it, and drag the app to Applications. The app is not notarised by Apple
yet, so macOS stops it the first time:

1. Open the app. macOS says it cannot verify it; press Done.
2. Open System Settings > Privacy & Security, scroll to Security, and press
   **Open Anyway** next to Universal Git Desktop. Confirm with your password.

That is needed once. On macOS 14 and earlier, right-clicking the app and
choosing Open does the same. Updates install themselves afterwards and are
not stopped again. Or, in Terminal:
`xattr -dr com.apple.quarantine "/Applications/Universal Git Desktop.app"`.

Or build it yourself:

```sh
scripts/bundle.sh --universal
open "target/bundle/Universal Git Desktop.app"
```

This builds the app and a `.dmg` for Apple silicon and Intel.

To run it without packaging:

```sh
cargo run --release -p mergeline-app            # opens the last repository
cargo run --release -p mergeline-app -- ~/code/project
```

## What works today

![Home in the light theme](docs/screenshots/home.png)

- Get around from the icon rail on the left: Home with your recent
  repositories, the open repository, your reviews, then Help, Settings and
  your account at the bottom.
- Open a repository; recent ones are remembered.
- Clone from a server: a screen off Home lists the repositories you own or
  belong to on GitHub, GitLab and Bitbucket, narrows them as you type and
  filters by forge. Pick one and it is copied to your Mac and opened. The
  sign-in is never written into the clone.
- See staged and unstaged files, with a syntax-highlighted diff of each.
- Stage, unstage and discard by file or by single hunk. Anything that cannot
  be undone asks first.
- Ignore a changed file, its folder or every file of its type. The rule goes
  into `.gitignore`.
- Commit, or amend the last commit.
- Force push a branch you rewrote, such as after amending a pushed commit.
  It lists what would go from the remote, asks first, and refuses to
  overwrite commits that were never part of your branch.
- Switch, create and delete branches. When uncommitted changes are in the
  way of a switch, "Stash and switch" sets them aside first.
- Stash everything that is not committed, new files too, under a name if
  you like. The Stashes tab shows what each stash holds and restores it.
- Browse history and see what each commit changed.
![The agent chat docked beside the changes](docs/screenshots/agent.png)

- Ask an AI agent without leaving the window: "Write with AI" drafts the
  commit message from the staged changes, and "Explain" says what a file's
  changes or a commit do. The chat docks beside your changes like an
  editor panel — multi-turn, streaming, and the agent asks permission in
  the conversation before running commands or changing files. The app
  speaks the Agent Client Protocol — Claude Code, Codex, Gemini CLI,
  opencode and Grok all work — and sign-in stays in each agent's own
  command-line tool. The app never holds a token.
- Fetch, pull and push, with Git's progress and its own words when it fails.
- Open the repository in your editor or terminal app, chosen in Settings.

![The review inbox in the dark theme](docs/screenshots/reviews.png)

- Reviews: one list of the open pull and merge requests that involve you on
  GitHub, GitLab and Bitbucket, filtered by review state and by author.
  "Summarize" has the agent read the request and say what matters before
  you start, and "Draft" writes a review comment into the box for you to
  edit and send — it never posts anything itself.
- A notification when a new request names you as reviewer; the count shows
  on the rail until you look.
  Clicking the notification opens that request.
- Open a request to read its description, commits, checks and conversation —
  formatted, not raw Markdown — and its diff, without cloning the
  repository.
- Comment on a request or on a line of its diff, reply in a thread, resolve
  a thread, approve, take an approval back, and (on GitHub and Bitbucket)
  ask for changes.
- Merge a request once it is ready: "Merge…" asks how — merge, squash or
  rebase, as the repository allows — and says what stands out (failing
  checks, no approval) before anything is sent. While the forge says it
  cannot be merged, the button waits and the reason is shown. The merge
  goes through only for the commit you were shown.
- Close a request you wrote without merging it ("Decline" on Bitbucket).
  It asks first, and is greyed on anyone else's request. On GitLab
  projects you own, "Delete…" removes your merge request for good.
- Narrow a request's diff to what changed since an earlier point: a stored
  version on GitLab (one per push), an earlier commit on GitHub and
  Bitbucket.
- Mark files of a request as viewed. A file whose diff changes afterwards
  shows as unviewed again. The marks are kept on this computer only.

![Settings in the light theme](docs/screenshots/settings.png)

![The AI agents section](docs/screenshots/agents.png)

- Settings (⌘,) is a full page with a search box: appearance and text size,
  notifications, syntax and tab width, your editor and terminal, accounts,
  updates and more.
- Light and dark themes, following the system or chosen in Settings.
- Checks for a newer version when it starts, shows what changed, and
  updates itself: one click downloads, installs and offers a restart.
  Can be turned off.
![The Sync section](docs/screenshots/sync.png)

- Settings sync across your Macs through a private repository on your own
  GitHub: turn it on once per machine and changes follow you. Tokens never
  sync — sign-in stays in each machine's credential store.
![The guided tour, its spotlight on Write with AI](docs/screenshots/tour.png)

- A guided tour (Help > Take the Tour): the app walks itself through its
  screens with a spotlight on each button, in a demo repository made for
  the purpose, and puts you back where you were. Each guide chapter's
  "Show me" plays just its part.
- A user guide in the app (Help, or ⌘/) and in
  [docs/GUIDE.md](docs/GUIDE.md).

## Signing in

GitHub and GitLab use the sign-in that each forge's own tool already holds,
so there is nothing to set up in the app:

```sh
gh auth login      # GitHub
glab auth login    # GitLab
```

`GITHUB_TOKEN` and `GITLAB_TOKEN` work too. Bitbucket has no such tool:
paste an API token under Settings > Accounts ("Make a token" opens the token
page; the token needs read access to user data, workspaces and repositories,
and read and write access to pull requests). Pasted tokens are kept in the
Mac's credential store, and pasting works for GitHub and GitLab too.

For a company's own GitLab or a GitHub Enterprise server, add its address
under Settings > Accounts, then press "Sign in…" on its row.

## Keys

| Where | Key | Does |
|---|---|---|
| Anywhere | ⌘O | Open a repository |
| | ⌘R | Re-read the repository, or the review inbox |
| | ⌘1 / ⌘2 | Changes / History |
| | ⌘3 | Reviews |
| | ⌘4 | Stashes |
| | ⌘B | Branch menu |
| | ⇧⌘E / ⇧⌘T | Open in your editor / terminal |
| | ⌘, | Settings |
| | ⌘/ | User guide |
| | Esc | Close a dialog or menu; leave Reviews |
| File list | ↑ ↓ | Select a file |
| | Enter | Stage or unstage it |
| | Delete | Discard its changes (asks first) |
| | i | Ignore it, its folder or its type |
| Commit message | ⌘↩ | Commit |
| Diff | ↑ ↓, j k, Page Up/Down | Move by line or page |
| | n / p | Next or previous file |
| | s | Stage or unstage the hunk under the cursor |
| | d | Discard that hunk (asks first) |
| Branch menu | ↑ ↓, Enter | Pick a branch; a new name creates one |
| History, Stashes, Reviews | ↑ ↓ | Select a commit, a stash or a request |
| Request diff | c | Comment on the line under the cursor |
| | v | Mark the file under the cursor as viewed, or clear the mark |
| Comment box | ⌘↩ | Send |
| Tour | → / ← | Next or previous stop |
| | Esc | End the tour, back where you were |

## Limits to know about

- Single hunks can be staged only in modified text files. A new or
  deleted file is a single hunk — the whole file — by definition, so
  staging it whole is the same thing; binary files cannot be split.
- The app re-reads the repository when its window gets focus, after each
  action, and every couple of seconds while a repository is open, so
  changes made in another program appear on their own.
- A conflicted file can be resolved with "Ours" or "Theirs" beside its
  name, which asks first; editing it and staging marks it resolved too.
  There is no three-way merge view — for that, open the file in your
  editor or resolve on the command line.
- Git is never given a terminal, so it cannot ask for a password or
  passphrase. Remotes need a credential helper or an SSH agent.
- Images in descriptions and comments are shown as links and load only
  when clicked — loading one tells its server who is reading, so it waits
  for you. Addresses on the forge's own host are read with your
  sign-in; anything else anonymously.
- Asking for changes works on GitHub and Bitbucket; GitLab's API has no
  such review. Editing and deleting comments is done on the forge.
- A pull request cannot be deleted: GitHub and Bitbucket have no way to.
  Closing (declining, on Bitbucket) is what the app offers there. GitLab
  deletes a merge request only for a project's owners, so "Delete…"
  appears only for them. Both work only on requests you wrote.
- Merging offers what each forge's API tells: on GitLab, merging or
  squashing by the project's own method; on Bitbucket, no word on conflicts
  before the merge is tried. A merged request cannot be reverted from the
  app.
- While a diff is compared with an earlier version, comments on the
  request's head still mark their lines and can be read, but replying is
  the only writing offered — a new comment would carry the comparison's
  line numbers to the forge. Viewed marks belong to the whole diff and
  stay on "All changes". The comparison always runs to the request's
  current head.
- GitHub has no "unapprove": taking an approval back dismisses it, which
  GitHub allows only with write access to the repository.
- Notifications arrive only while the app is running. On Windows they are
  listed under Windows PowerShell, and a click opens the request only for
  about a minute after one appears.
- The inbox reads up to 1,000 requests per GitHub search — the search
  API's own cap — and 5,000 per GitLab or Bitbucket list. On Bitbucket,
  reviewer requests are found by scanning each repository in your
  workspaces, asked a few at a time; there is no endpoint that lists them
  across repositories, so it is slower the more you have.
- Released for macOS, Windows and Linux. On Linux the `.deb` package and
  updating from inside the app are not written yet; see
  [docs/PLAN.md](docs/PLAN.md).

## Checks

```sh
cargo test --workspace     # unit tests, and Git tests against temporary repositories
scripts/check_contrast.py  # both themes' text colours meet WCAG AA on their backgrounds
./scripts/e2e.sh           # drives the real window against a throwaway repository
                           # and a stand-in forge; posts nothing real

python3 scripts/build_site.py /tmp/site  # builds the website (site/ plus the guide) to preview

# Read-only check against your real accounts:
cargo test -p mergeline-forge --test live -- --ignored --nocapture
```

## Where it is going

- A signed and notarised build.
- Windows and Linux: the app builds and runs there now; integrations,
  installers and updates follow.

[docs/PLAN.md](docs/PLAN.md) has the reasoning and the detail.

## Stack

- Rust for everything: Git, forge access and the interface.
- Interface: [Dioxus](https://dioxuslabs.com) on desktop. Components are written in
  Rust and rendered as HTML and CSS in the system webview.
- Git: the system `git` binary, driven through a typed command layer.
- Icons: [Tabler Icons](https://tabler.io/icons) (MIT); see
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
