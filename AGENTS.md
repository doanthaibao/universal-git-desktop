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

## Notifications

A click on a notification writes the request's key (`host/label`) into
`notification-click` in the config folder; `main.rs` polls for it and
`ReviewState::open_notified` opens the request. On macOS the notification
is posted by a helper app inside the bundle (`macos/notifier.swift`, built
by `bundle.sh` into `Contents/Helpers`), because macOS reports a click only
to the app that posted. An unbundled build has no helper and falls back to
AppleScript, whose clicks lead nowhere. The helper must be on the Launch
Services list or macOS refuses it ("Notifications are not allowed for this
application"); `os/macos.rs` registers it. After testing a build from
`target/bundle`, unregister it (`lsregister -u`) so the installed app's
helper is the one macOS starts for a click.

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
`MERGELINE_TOUR=<stop>`, `MERGELINE_OPEN_REQUEST=<label>` (with
`MERGELINE_OPEN_MERGE` or `MERGELINE_OPEN_CLOSE`, the dialog for that), `MERGELINE_AGENT_COMMAND` (a stand-in agent),
`MERGELINE_GITHUB_API` / `MERGELINE_GITLAB_API` / `MERGELINE_BITBUCKET_API`
(a stand-in forge: `scripts/mock_forge.py`).

## The Windows and Linux port: where it stands

Done: the app builds, passes its tests and opens on both. Checked on a
real Ubuntu 26.04 machine: signing in to `gh` from the app opens a Ptyxis
window running the script (`MERGELINE_PROBE=signin` — Ptyxis is Ubuntu's
stock terminal now and is in `TERMINALS`), notifications go out through
`notify-send` (`=notify`), and a repository opens in the terminal
(`=open`). Written but not yet tried by hand on a real machine: the
credential stores.

Checked on a real Windows machine: no console window flashes — every
spawn of a console tool goes through `mergeline_core::programs::quiet`,
which sets `CREATE_NO_WINDOW` there; the window's icon is the app's;
shortcut labels show Ctrl (text is written once with the macOS symbols
and translated at draw time by `os::shortcut`); the count on the Changes
tab no longer wraps; scrollbars and fonts render as designed; the black
bar a CI screenshot once showed over the file panel does not appear on a
real machine. `MERGELINE_AGENT_COMMAND` tests need `python3` — on Windows
the python.org installer makes only `python.exe`, so a `python3.exe` copy
next to it is needed, ahead of the Microsoft Store stub in `WindowsApps`.

Also checked on Windows: opening the editor and terminal (`MERGELINE_PROBE`
`=open` — Visual Studio Code and Windows Terminal launched); signing in to
`gh`/`glab` from the app (`=signin` — `run_in_terminal` writes a `.cmd`
and opens a Command Prompt running it); settings sync (`=sync` — offered
now that `Prefs.editor`/`terminal` store the app's name, `""` meaning the
first installed, with serde migration from the old index); notifications
(`=notify` — a hidden PowerShell `NotifyIcon` shows a toast, attributed
to "Windows PowerShell" rather than the app: the native `Shell_NotifyIconW`
route is blocked by the workspace's `unsafe_code` deny).

Windows shipping is done and verified on this machine: `scripts/bundle.ps1`
builds a per-user Inno Setup installer (`scripts/setup.iss`, needs Inno 6)
and the `-windows.zip` the app downloads to update itself — the update code
unpacks it with the `tar` Windows ships, renames the running `mergeline.exe`
aside (a running program can be renamed, not overwritten) and moves the new
one in; leftovers are swept on the next start. The exe carries the icon and
version via `embed-resource` (build.rs generates the .rc; cfg(windows)
applies to the host for build-dependencies, so build.rs guards the crate
the same way). release.yml has a `windows` job; whichever job reaches the
tag first creates the draft, then both upload. The site shows Windows and
macOS download buttons side by side (`data-download-win`/`data-download-mac`,
`site.js` picks the assets per system).

0.18.0 is published (macOS dmg, Windows setup.exe and update zip). After
it, on Windows: the menu bar was fixed — muda's predefined About does
nothing on Windows without metadata, so off macOS About is the app's own
item (`about` opens Settings > About); Full Screen and Bring All to Front
are macOS-only now; View > Changes/History/Reviews and `open_settings`
close the screens drawn over them (Settings, guide, Clone), or the choice
happened out of sight. Released in 0.18.1.

Testing the Windows menu without touching the user's mouse: read the
window's `GetMenu` with `GetSubMenu`/`GetMenuItemID`, `PostMessage` a
`WM_COMMAND` (0x111) with the item id (the same path a click takes), then
capture with `PrintWindow`. UI Automation does not see muda's menu bar,
and synthetic mouse clicks land on whatever window is in front. A fresh
launch now and then left `mergeline.exe` running with no window after
many forced kills; killing `msedgewebview2.exe` too and relaunching fixed
it every time. Watch whether that ever happens without the kills.

### Next: Linux

Done in 0.18.2 and checked on a real Ubuntu 26.04 machine: the AppImage
and the `linux` job in `release.yml`, and a Linux button on the site.
`scripts/appimage.sh` packs the release build with linuxdeploy and its
GTK plugin; neither packs WebKitGTK's helper programs, so the script
copies them into the AppDir. Release builds of WebKitGTK answer no
environment variable for the helpers' whereabouts — the directory is a
string baked into the library — so the script rewrites that string in
the bundled libwebkit2gtk to `/tmp/mergeline-webkit-4.1` (shorter, NUL
padded, so no offset moves) and an apprun hook symlinks the name at the
AppDir's copy. Without that the helpers come from the *system's* webkit,
and a version mismatch shows the app's page dead. The `linux` job is
pinned to ubuntu-24.04: the
AppImage keeps the glibc it is built against, so the older LTS reaches
more desktops. Ptyxis is in `TERMINALS` — it is Ubuntu's stock terminal
now; without it the probes found no terminal at all on the machine.

Checked there: `MERGELINE_PROBE=window` shows the repository, `=signin`
opens a real Ptyxis window running the script, `=open` launches Ptyxis
at the repository, `=notify` sends through `notify-send`, and the
AppImage's own probe reports `window ok` too.

Still not written: the `.deb`; installing updates from inside the app
(`os/linux.rs` `update` still returns "not available" — the check offers
the release's page); and phase 5 — guide and README per system, the
end-to-end check on all three.

Still never run on a real Linux desktop — try first: `MERGELINE_PROBE`
`=sync`, the Secret Service credential store (without
`MERGELINE_NO_KEYRING`), the menu bar (muda on GTK shows only About,
Copy/Cut/Paste/Select All and separators among the predefined items —
check each custom item fires, as was done on Windows), the tab counts and
scrollbars on WebKitGTK, the window icon, and that shortcut labels read
Ctrl. Build needs `libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev
libayatana-appindicator3-dev librsvg2-dev` plus `build-essential
pkg-config libssl-dev` (see the `linux` jobs in `ci.yml`/`release.yml`;
`appimage.sh` also wants `python3-pil` for the icon's resize). The
self-update idea that worked on Windows carries over: replace the running
AppImage by renaming (the path in `$APPIMAGE`), never by writing over it.
