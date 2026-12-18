# Universal Git Desktop: plan

## Goal

A native desktop Git client, Rust end to end, that covers two jobs in one
window: everyday local Git work, and reviewing merge/pull requests across
GitHub and GitLab. macOS is the first platform. Windows and Linux come after
v0.1.

## Ground rules

- **Written from scratch.** No code, text, screenshots, icons or other assets
  are taken from any earlier project. Features are specified here from what
  the app should do, then designed and implemented new.
- **Public from 0.1.** The repository is public and MIT licensed.
- **macOS first, portable by construction.** Platform-specific code sits
  behind small interfaces from the start so the Windows and Linux ports add
  code instead of rewriting it.
- **Keyboard first, accessible.** Every action reachable without the mouse;
  state never shown by colour alone.

## Decisions

| Area | Decision | Why |
|---|---|---|
| Interface | Dioxus desktop (stable 0.7 line), rendered in the system webview | Components are Rust, layout and styling are HTML and CSS, and on desktop the component code runs natively in the same process, so it calls the Git and forge crates directly with no message layer. Text selection, input methods and accessibility come from the browser engine. |
| Git access | System `git` through a typed command layer | Behaves exactly like the user's own Git: their config, credentials, hooks and signing all apply. A library is considered later for read-heavy paths if profiling asks for it. |
| Forge access | Direct HTTP (REST/GraphQL) behind one `Forge` trait, GitHub and GitLab from day one | Designing against two forges at once keeps the trait honest. |
| Forge sign-in | Reuse the token from `gh` / `glab` when present; otherwise a personal access token stored in the macOS Keychain | No OAuth app to register; the app never writes a token to disk in plain text. |
| Licence | MIT | Short and permissive; anyone may use, change and share the code. |

Risks accepted with these choices:

- Dioxus is pre-1.0. Upgrades can break the build, so the version is pinned and
  bumped deliberately.
- A webview uses more memory than a GPU-native window, and renders slightly
  differently per platform once Windows and Linux arrive.
- Syntax-highlighted, virtualised diff rendering is the hardest interface
  piece. Milestone 0 proves it before anything is built on top. GPUI is the
  fallback if the proof fails.

## Architecture

One Cargo workspace:

```
crates/
  mergeline-core    Domain types and errors. No I/O.
  mergeline-git     Runs git, parses its output (status, diff, log, branches).
  mergeline-forge   Forge trait, GitHub and GitLab clients, token providers.
  mergeline-view    What the interface draws, without a toolkit: diff rows,
                    syntax highlighting.
  mergeline-app     The Dioxus desktop application: windows, views, key bindings.
```

- `core`, `git`, `forge` and `view` do not depend on the interface crate, so they
  build and test on any platform and can be driven from tests without a
  window.
- The interface holds no Git or forge logic. It asks the lower crates for
  data and renders it; slow work runs off the main thread.
- Platform services (keychain, opening URLs, file dialogs) go through traits
  with a macOS implementation first.

## Design direction

Neutral and quiet, in the manner of current developer tools: one family of
greys for every surface, one blue accent, the system typeface throughout with
monospace kept for code. Selection and hover are soft fills; borders are
hairlines and used only to separate. Light and dark themes share the same
structure, and the macOS title bar follows the chosen theme.

## Milestones

Each milestone ends with something that runs and is tested.

### M0. Foundations (done)

Result and measurements: [decisions/0001-interface-stack.md](decisions/0001-interface-stack.md).

- Workspace, formatting and lint settings, CI.
- A window that opens with the theme tokens applied.
- Spike: render a large diff (10,000+ lines) with syntax highlighting,
  smooth scrolling and keyboard navigation, as a virtualised list of HTML
  rows with highlighting computed in Rust. If this is not good enough in
  Dioxus, the interface decision is revisited here, before more is built.

### M1. Read a repository (done)

- Open a folder, recent repositories list.
- Working tree status: changed, staged and untracked files.
- Diff view for the selected file.

### M2. Make commits (done)

- Stage and unstage by file and by hunk.
- Commit with a message; amend.
- Discard changes, always behind a confirmation.

### M3. Branches and remotes (done)

Left for later from M1 to M3: staging single hunks of new or deleted files,
watching files while the window is in the background, a conflict resolution
view, and asking for a password or passphrase when Git needs one.

- Branch list, create, switch, delete.
- History list with commit details and per-commit diff.
- Fetch, pull, push, with progress and readable errors.

### M4. Review inbox (done)

- Accounts: detect `gh` / `glab` tokens, or add a token by hand.
- Cross-repository list of open merge/pull requests that involve the user.
- Filters: review state (any, reviewed or approved by me, not reviewed yet)
  and author (any, created by me, created by others).
- Clicking a request whose repository is not on disk offers to clone it, or
  to open it in the browser.

### M5. Review a request (done)

How M4 and M5 turned out differently from the plan above:

- A request is reviewed from the forge's own diff, so nothing needs to be
  cloned. The offer to clone a repository that is not on disk is dropped;
  "Open on GitHub/GitLab" remains.
- Sign-in comes from `gh` and `glab` (or `GITHUB_TOKEN` / `GITLAB_TOKEN`).
  Adding a token by hand, kept in the Keychain, is left for later.
- Since done: Markdown in descriptions and comments, requesting changes on
  GitHub, resolving and reopening threads, and company hosts (self-managed
  GitLab, GitHub Enterprise). Still open: a review summary sent together
  with its line comments.

- Request view: description, commits, checks summary.
- Files changed, using the same diff view as local changes.
- Line comments and a review summary; approve and revoke approval.

### M6. Ship v0.1 (done)

`scripts/bundle.sh` builds the app and disk image; the release workflow runs
it on a version tag.

- Settings, key binding list, light and dark theme.
- `.app` bundle and `.dmg`, ad-hoc signed.
- A pass on empty states, error messages and accessibility.

### M7. Compare versions and viewed files (done)

- Compare a request's current state with an earlier one: GitLab's stored
  versions, one per push; on GitHub, which keeps no record of pushes, any
  earlier commit of the request.
- Mark files as viewed, by a box in the file list or the `v` key. The mark
  is stored with a fingerprint of the file's diff, so later changes to the
  file clear it. Marks are local; they are not synced with GitHub's own.

### After v0.1, built so far (through v0.4)

- Settings as a full page with a left panel and a search box: launch
  behaviour, text size and density, syntax and tab width, editor and
  terminal integration, notifications, accounts, updates.
- Help as a page of the same shape, one source for the in-app guide and
  `docs/GUIDE.md`; a macOS menu bar.
- Notifications when a new request names the user as reviewer, with a count
  on the rail. Only while the app runs; macOS shows them under Script
  Editor, which a native notification library would fix.
- An update check against the GitHub releases, with the release notes and
  the download, and a release workflow that reads the changelog.
- The guided tour (0.16.0): stops are data, like the guide — a chapter, a
  screen, the `data-testid` to light up, and the words. A unit test checks
  every target and chapter exists. The tour drives the same signals the
  rail does and runs in a demo repository in the temporary folder, opened
  without being remembered; positioning lives in a small script in the
  page that follows the target through screen changes and resizes.
- Settings sync (0.15.0): a private repository on the user's own GitHub
  holds one JSON file — the settings, recents and hosts files verbatim,
  wrapped with a timestamp and machine name. The Contents API reads and
  writes it; there is no clone. Tokens never sync. Last write wins.
- The interface redrawn neutral: one grey family, one blue accent, the
  system typeface, an icon rail on the left edge, and a new icon drawn by
  `scripts/icon.py`.
- Home can clone (0.6.0): the forge trait grew `repositories(query)` and
  `clone_authorization`, and Home searches every signed-in forge for a
  repository and clones it. The sign-in travels in Git's environment as a
  one-off setting, so it never lands in the clone's configuration — which
  is also what the end-to-end check asserts.
- AI agents answer from inside the app (0.8.0), through the Agent Client
  Protocol — the open standard Zed created and IntelliJ adopted — in a new
  `mergeline-agent` crate. The app is a client: it spawns the agent's
  adapter, opens a session in the repository and streams the answer.
  Sign-in stays in each agent's own command-line tool; nothing is stored.
  Phase one is deliberately small: "Write with AI" drafts the commit
  message from the staged diff, and "Explain" answers for a file's changes
  or a commit. Claude Code and Codex run through their adapters via `npx`
  when the bare binary is absent, so there is nothing to install. The
  chat panel followed in 0.9.0: one session per conversation over a
  persistent connection, tool calls as activity lines, and permission
  requests mediated in the conversation itself — allowed or refused, the
  answer reaching the agent. In 0.11.0 the chat docked beside the
  repository view the way editors do it, and 0.12.0 brought the review
  assistance the phases aimed at: "Summarize" on a pull or merge request
  opens the panel beside the review with the agent's reading of it, and
  "Draft" streams a review comment into the box — edited and sent by the
  user, never posted by the agent.

### Still to come: the roadmap

Four pieces of work, in the order planned. The interface crate is the only
platform-bound code; the core, git, forge and view crates already build
anywhere.

**1. Bitbucket — done in 0.5.0.** A third forge behind the same `Forge`
trait, with requesting changes and resolving threads. Since Bitbucket has
no sign-in tool of its own, tokens are pasted and kept in the system
credential store (the `keyring` crate), which also serves GitHub and GitLab
as an alternative to their tools. Only bitbucket.org is covered; self-hosted
Bitbucket (Data Center) is a different API and out of scope.

**2. Platform abstraction.** The macOS-only code in the interface —
opening apps, picking editors and terminals, notifications, revealing
files — moves behind one small API with a module per operating system.
Notifications move to a native library on all three systems, which also
fixes macOS showing them under Script Editor.

**3. Windows and Linux**, together, in five steps. What differs between
systems lives in `crates/mergeline-app/src/os/`, one module per system with
the same functions; the rest of the app never asks which system it is on.

- [x] *Build and run.* The split into `os/`; programs found the way each
  system names them; each system's own credential store; CI that lints,
  tests and builds the whole workspace on all three and runs the app on
  Linux and Windows to see the window come up (`MERGELINE_PROBE=window`).
- [x] *Git and interface parity.* No console window flashing up for each
  `git` on Windows; shortcut labels (Ctrl for ⌘); scrollbars and fonts;
  the tab counts that wrap on WebKitGTK and WebView2; the window's icon.
- [x] *Integrations.* Signing in to `gh`/`glab` from the app; Windows
  notifications; editor and terminal choices stored by name so that sync,
  off outside macOS until then, can travel between systems.
- [ ] *Shipping.* A per-user installer for Windows, an AppImage and a
  `.deb` for Linux, self-update for each, a release workflow that builds
  all three, and download buttons on the website that know the system.
  Windows done and released in 0.18.0 (installer, self-update, release
  job, site buttons). Linux has its AppImage and release job in 0.18.2;
  the `.deb`, self-update and site button remain.
- [ ] *Docs and tests.* The guide and README per system; the end-to-end
  check on all three.

Deliberately not planned: self-hosted Bitbucket (Data Center), a conflict
resolution view, installers that update themselves, and signed or notarised
builds beyond what ad-hoc signing gives (a paid Apple Developer account
would change that).

## Testing

- `git` crate: integration tests against temporary repositories created in
  the test.
- `forge` crate: both clients run against a local HTTP server that answers
  with canned JSON and records what it is sent; no network in CI. A separate
  read-only test, run by hand, reads the real forges with the machine's
  sign-in to confirm the answers still have the expected shape.
- Interface: view logic kept in plain functions and state types that test
  without a window.
- End to end: `scripts/e2e.sh` builds the app and lets it drive its own
  window against a throwaway repository with a local remote and a stand-in
  forge, checking the result after each step. It needs a desktop session, so it runs by
  hand and not in CI.

## CI and releases

- Every push and pull request: formatting and the theme contrast check on
  Linux; lint, tests and a build of the app and its disk image on macOS.
- A version tag (`v0.1.0`) builds the universal app and attaches the `.dmg`
  to a draft release. Publishing the draft is done by hand.

## Public-launch checklist

- [x] Choose a licence (MIT).
- [x] Make the repository public.
- [x] CI builds the macOS app on every push.
- [ ] Check the name against trademarks; register a domain if wanted.
- [x] README screenshots, taken from this app (`docs/screenshots/`).
- [x] A fixed signing identity (0.16.3): releases are signed with a
  self-signed certificate kept in the repository secrets MACOS_CERT_P12 and
  MACOS_CERT_PASSWORD, so the keychain keeps trusting the app across
  updates. Losing that certificate means one more keychain prompt for every
  user, so it has a backup outside the repository.
- [ ] A notarised macOS build (needs an Apple Developer account): the
  Gatekeeper warning on first launch goes away only with that.
