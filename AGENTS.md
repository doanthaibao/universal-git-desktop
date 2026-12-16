# Notes for agents working on this repository

Universal Git Desktop: a Git client in Rust (Dioxus desktop). Released for
macOS; the Windows and Linux port is under way. The plan, with what is done
and what is next, is in `docs/PLAN.md` ("Windows and Linux").

## Layout

- `crates/mergeline-core` — types and pure logic; no I/O.
- `crates/mergeline-git` — runs `git`.
- `crates/mergeline-forge` — GitHub, GitLab, Bitbucket; tokens; updates; sync.
- `crates/mergeline-agent` — AI agents over the Agent Client Protocol.
- `crates/mergeline-view` — diff rendering.
- `crates/mergeline-app` — the window. What differs between systems is in
  `src/os/` (`macos.rs`, `windows.rs`, `linux.rs`), all with the same
  functions; nothing else should ask which system it is on.
- `site/` + `scripts/build_site.py` — the website (GitHub Pages).

## Before calling anything done

Run what CI runs, with the same flags:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/check_contrast.py     # after any colour change
./scripts/e2e.sh                      # macOS only so far (bash, python3)
```

On Windows and Linux, where the end-to-end check does not run yet, this
proves the window comes up and shows a repository:

```sh
MERGELINE_PROBE=window MERGELINE_NO_KEYRING=1 target/release/mergeline <repo>
```

CI (`.github/workflows/ci.yml`) does all of this on macOS, Linux and
Windows. A run's logs can be read only once every job in it has finished.

## Conventions

- The guide's text lives in `crates/mergeline-app/src/guide.rs`;
  `docs/GUIDE.md` is generated. After editing: 
  `MERGELINE_WRITE_GUIDE=1 cargo test -p mergeline-app guide`.
- Every button has a `data-testid`; the guided tour (`tour.rs`) and the
  end-to-end check point at them, and a unit test fails if one goes missing.
- Comments and messages are plain sentences that say why. No emojis.
- Tests that read a file Git checked out must not assume `\n`: Git for
  Windows converts line endings by default.
- Anything not written yet on a system says so to the user; it never
  silently does nothing.

## Releasing

- The version is in the root `Cargo.toml`; each version has a section in
  `CHANGELOG.md`, which becomes the release's notes and what the app shows
  when it offers the update.
- Pushing a tag `vX.Y.Z` builds, signs and attaches the macOS disk image to
  a **draft** release. Publishing the draft is the owner's decision: ask.
- macOS builds are signed with the project's self-signed certificate from
  the repository secrets `MACOS_CERT_P12` and `MACOS_CERT_PASSWORD`; the
  owner keeps the only backup. They are not notarised.
- GitHub's macOS runners run short at times; `.github/workflows/retry.yml`
  re-runs a job that never got a runner.

## Useful switches (environment variables)

`MERGELINE_CONFIG_DIR` (keep settings somewhere else), `MERGELINE_NO_KEYRING`
(tokens in files under the config folder, for tests), `MERGELINE_TOOL_DIRS`
(where to look for `gh`, `glab`, agents), `MERGELINE_OPEN_SETTINGS=<section>`,
`MERGELINE_TOUR=<stop>`, `MERGELINE_AGENT_COMMAND` (a stand-in agent),
`MERGELINE_GITHUB_API` / `MERGELINE_GITLAB_API` / `MERGELINE_BITBUCKET_API`
(a stand-in forge: `scripts/mock_forge.py`).

## The Windows and Linux port: where it stands

Done: the app builds, passes its tests and opens on both. Written but not
yet tried by hand on a real machine: opening the editor and terminal
(`os/windows.rs`, `os/linux.rs`), the menu bar without an app menu, the
credential stores.

Known on Windows, to look at first: a console window may flash for every
`git`, `gh` and `npx` the app starts (they need `CREATE_NO_WINDOW`); the
window's icon is not the app's; shortcut labels still say ⌘; the count on
the Changes tab wraps under its label; and a screenshot from CI showed a
black bar across the top of the file panel that may or may not be real.

Not written yet outside macOS: signing in to `gh`/`glab` from the app,
Windows notifications, installing updates, installers, and settings sync
(off until the editor and terminal choices are stored by name).
