# Changelog

What changed in each version of Universal Git Desktop. The section for a
version is also its release notes, and what the app shows when it offers the
update.

## Unreleased

- Stashes. The new Stashes tab (⌘4) sets every uncommitted change aside,
  new files too, under a name if you give one. It shows what each stash
  holds and restores it, with what was staged staged again when that still
  fits. If a restored stash conflicts with newer commits, the files are
  marked and the stash is kept.
- Switching branches with uncommitted changes in the way no longer ends at
  Git's refusal: the app names the files and offers "Stash and switch".
- Changed files can be ignored from the list: "Ignore" on a file's row, or
  i, adds a rule to `.gitignore` for that file, a folder it is in, or every
  file of its type. For a file Git already tracks, the app explains that
  ignoring it also stops tracking it, and keeps the file on disk.

## 0.24.2

- Comparing a request's diff with an earlier version no longer hides its
  comments: threads on the request's head still mark their lines and open
  in the side panel, where they can be read and answered. A new comment
  still waits for "All changes", because the comparison's line numbers are
  not the forge's.
- The Bitbucket inbox asks its repositories for review requests a few at
  a time instead of one after another, so it answers sooner the more
  repositories you have. Lists on GitLab and Bitbucket are read up to
  5,000 entries instead of 1,000.

## 0.24.1

- The app now notices changes made outside it — a file saved in an
  editor, a checkout in a terminal — within a couple of seconds, without
  needing the window to be refocused.
- Merge conflicts can be resolved from the file's row: "Ours" keeps this
  side, "Theirs" takes the incoming one, each after a confirmation that
  says the merge can still be aborted. The file's diff pane explains the
  choices. (A full three-way merge view is still to come.)
- The GitHub inbox now reads every page of its searches, up to the search
  API's own cap of 1,000 requests, where it stopped at the first 100.
  (GitLab and Bitbucket already read all their pages.)
- Images in descriptions and comments load only when clicked — loading
  one tells its server who is reading, so nothing loads on its own.
  Addresses on the forge's own host are read with your sign-in;
  anything else anonymously. Until then each image is a marked link.

## 0.22.2

- AI agents are now found when Universal Git Desktop is launched from the
  macOS desktop, even when their tools are installed in Homebrew, Node
  manager or user bin folders outside the app's short PATH. The app passes
  the expanded path to the agent so it can also find its signed-in CLI.

## 0.22.1

- Recent repositories synced from another computer are skipped when their
  paths do not exist on this one. This prevents a Windows path such as
  `C:\Work\project` from being opened on macOS at startup.

## 0.22.0

- Force push. Amending a commit that was already pushed leaves a branch
  that Push cannot send; the refusal now offers "Force push…", which is
  also in the Repository menu. It lists the commits that would go from the
  remote and asks first. Git is told to refuse if the remote holds commits
  that were never part of your branch, so someone else's work is not
  overwritten. Ticking "Amend" on a pushed commit says a force push will
  be needed.
- Clicking a notification about a review request opens that request. On
  macOS notifications now come from the app itself, under its own name and
  icon, instead of Script Editor — so macOS asks once whether to allow
  them, and a click brings the app forward with the request open. On
  Windows and Linux a click does the same where the system reports it.
- Notifications no longer hold up the window while they are being shown.

## 0.21.0

- A request you wrote can be closed from the app without merging it:
  "Close…" on GitHub and GitLab, "Decline…" on Bitbucket. It asks first
  and says what closing means there — nothing is deleted, and a closed
  request can be opened again on GitHub and GitLab, a declined one on
  Bitbucket cannot. On someone else's request the button is greyed.
- On GitLab projects you own, "Delete…" removes a merge request you wrote
  for good — its description, comments and reviews go, its branch stays.
  It says so and asks first. GitLab allows this only to a project's
  owners, and GitHub and Bitbucket cannot delete a pull request at all,
  so the button appears nowhere else.

## 0.19.0

- Requests can be merged from the app. "Merge…" on an open pull or merge
  request asks how — merge, squash or rebase, whichever the repository
  allows, its preferred way first — and points out failing checks or a
  missing approval before anything is sent. While the forge says the
  request cannot be merged (conflicts, a draft, a required review), the
  button waits and the reason is shown. The merge goes through only for
  the commit you were shown; a merged request leaves the list. On GitHub,
  GitLab and Bitbucket, for those who may merge there.
- The guided tour keeps its spotlight in place even when the window is
  covered or on another desktop.

## 0.18.2

- Universal Git Desktop is now on Linux. The download is an AppImage: one
  file with everything the window needs inside — make it executable and
  open it (it needs libfuse2 if the desktop does not have it already).
- On Linux the app works as on the other systems: files and repositories
  open in your editor (Visual Studio Code, Cursor, Zed, Sublime Text), a
  repository opens in your terminal (Ptyxis, GNOME Terminal, Konsole and
  more), signing in to GitHub or GitLab opens a terminal with the sign-in
  command, and notifications go through the system's notification service.
- Installing an update from inside the app is not on Linux yet; the update
  check offers the release's page.

## 0.18.1

- On Windows, the menu bar works: Help > About opens the app's About page,
  and View > Changes, History and Reviews switch the view even while
  Settings or the guide is open. Menu items that only macOS can carry out
  are no longer shown on Windows and Linux.

## 0.18.0

- Universal Git Desktop is now on Windows 10 and 11. The Windows download is
  a small installer: it puts the app in your own Programs folder, adds it to
  the Start menu and updates itself from inside the app — the restart is
  still your click.
- On Windows the app works as on macOS: files and repositories open in your
  editor (Visual Studio Code, Cursor, Zed, Sublime Text), a repository opens
  in your terminal (Windows Terminal, PowerShell, Command Prompt, Git Bash),
  signing in to GitHub or GitLab opens a terminal with the right sign-in
  command, and shortcut labels read the keys of a PC keyboard.
- Settings sync no longer asks for a Mac: the editor and terminal choices
  travel by name between systems, so the same settings land on macOS and
  Windows alike.

## 0.17.1

- A new app icon: the merge as one solid black mark on a white tile —
  three commits and the lines between them, flowing into each other.
- Tooltips beside the rail's icons and below the toolbar's buttons appear a
  moment after the pointer settles, in the app's own style instead of the
  slow system ones, and name each button's shortcut.

## 0.16.3

- Releases are signed with the project's own certificate, so the app keeps
  the same identity from one version to the next. macOS asks once more for
  the keychain after this update — choose Always Allow — and then stops
  asking after updates.
- The first-launch steps are right for current macOS: open the app once,
  then press Open Anyway in System Settings > Privacy & Security. Right-click
  and Open no longer does it on macOS 15 and later.

## 0.16.1

- Installing an update waits and tries again when macOS's disk-image
  service is briefly busy, instead of failing.

## 0.16.0

- A guided tour. Help > Take the Tour (or the button at the top of Help)
  walks the app through its own screens: a spotlight glides to each button,
  a pointer shows where you would press, and a card says what it is for.
  It runs in a demo repository made for the purpose, never presses
  anything, and ends back exactly where you were. Next and Back or the
  arrow keys move through it, Play walks on by itself, Esc ends it. Each
  chapter of the guide has a "Show me" button that plays just its part,
  and Home offers the tour once to newcomers. Motion follows the system's
  Reduce motion setting.

## 0.15.1

- The app no longer asks for your keychain password on its own. When a
  saved token (Bitbucket's, usually) cannot be read without macOS asking —
  as happens after an update — the forge simply stays out of the inbox, and
  Settings under Accounts offers "Use the saved token", the one place the
  question is asked, and only when you press it. A forge you never set up
  is never asked about.

## 0.15.0

- Settings can sync across your Macs. Turn it on in Settings under Sync and
  the app keeps them in a private repository on your own GitHub — only you
  can see it. Changes push themselves a moment after you make them and the
  app pulls when it starts; the newer change wins. Tokens never sync:
  sign-in stays in each machine's own credential store. The account menu's
  sync entry now leads here too.

## 0.14.0

- Updates install themselves. When a newer version is out, "Update to
  version…" downloads the disk image, puts the new build in place of this
  one and offers "Restart now" — the copy is complete before anything
  moves, and the restart is always your own click. The manual download
  stays as a small fallback.

## 0.13.1

- Cursor is no longer among the agents; Grok takes its place.

## 0.13.0

- Cursor and Grok join the agents the app can drive — both speak the Agent
  Client Protocol themselves (`cursor-agent acp`, `grok agent stdio`), so
  there is nothing extra to install when their command-line tools are
  present. Choose either in Settings under AI agents; sign-in stays in
  each tool, as with the others.

## 0.12.1

- The Commit button's label is centered in the button.

## 0.12.0

- The agent joins code review. On an open pull or merge request, "Summarize"
  asks the agent what the change does, what is risky and what deserves the
  closest look — the chat panel opens beside the review with the answer
  streaming in, the diff still in view. "Draft" beside the comment box
  streams a review comment into the box itself: you read it, change it, and
  press Send or Request changes yourself. A draft never posts itself.
- The chat panel can now open beside the reviews screen too, with the same
  Agent button in the reviews header, so the conversation is there while
  you read a diff on any forge.

## 0.11.0

- The agent chat moves into the repository view, docked at the right edge
  the way editors do it: the diff, the files and the history stay in view
  while you talk. The "Agent" button in the toolbar opens and closes the
  panel; Escape closes it too.

## 0.10.0

- The chat says which repository the agent works in, in its header — and a
  combobox there moves the conversation to any of your recent repositories.
  Moving starts the conversation over, because the agent's memory is of the
  place it was made in.

## 0.9.0

- The agent becomes a conversation: the sparkle icon in the left rail opens
  a chat with the AI agent in the open repository. Answers stream in as
  they are written, commands and file changes the agent wants to make are
  asked about right in the conversation — you allow or refuse, once or
  always — and the tools it uses show as quiet activity lines. "New
  conversation" ends the chat and the agent process.
- The conversation is real multi-turn: everything you ask after the first
  answer remembers what came before, because one session stays open.

## 0.8.0

- AI agents answer from inside the app. With changes staged, "Write with AI"
  in the commit box writes the message for them — you read it and press
  Commit yourself. "Explain" above a file's diff or beside a commit in
  History says what the change does in a sentence or two.
- The app speaks the Agent Client Protocol, the open standard that Zed and
  IntelliJ use, so it works with Claude Code, Codex, Gemini CLI and opencode
  rather than any one vendor. Each agent signs in with its own command-line
  tool; the app never sees a password or token.
- Settings gains an "AI agents" section: which agents are installed, which
  one to ask. Claude Code and Codex run through a small adapter that the
  app runs through Node.js when it is present — nothing to install by hand.

## 0.7.0

- Cloning becomes a screen of its own, reached from Home. It lists your
  repositories as soon as it opens, narrows them as you type — no button —
  and a combobox filters by forge, offering exactly the accounts you are
  signed into. The arrow keys or the mouse pick a repository, and the bar
  at the bottom says what will be cloned before anything happens.

## 0.6.0

- Home can clone: search the repositories you own or belong to on GitHub,
  GitLab and Bitbucket, pick one, and it is copied to your Mac and opened.
  The sign-in used for cloning is passed to Git for the copy itself and is
  never written into the repository's configuration.

## 0.5.1

- Sign-in with a pasted token did not work at all: the credential library
  was built without its macOS backend, so it kept tokens in memory only
  and the keychain stayed empty. Tokens now reach the real keychain, and a
  probe test exercises the real store so this cannot regress silently.
- When a pasted token does not sign in, the row says why (a wrong token,
  missing scopes, a network problem) instead of only "Not signed in."
- Accounts: the Bitbucket row no longer shows its host as if it were a
  server you added, nor offers to remove it; the paste-token form wraps
  below its row instead of squeezing into it, and where pasting is the only
  way in its button looks like one.

## 0.5.0

- Bitbucket Cloud joins GitHub and GitLab: the inbox lists its pull
  requests, and opening one shows its conversation, checks and diff.
  Commenting, replying, resolving threads, approving, asking for changes
  and comparing with an earlier commit all work.
- Sign in by pasting an API token, kept in the Mac's credential store.
  Bitbucket needs this (it has no command-line tool); for GitHub and GitLab
  it is an alternative to gh and glab.

## 0.4.1

- Renamed to Universal Git Desktop, from Universal Git Mergeline. Settings,
  recent repositories and viewed marks carry over from either earlier
  folder.

## 0.4.0

- New app icon: a branch merging into a line, in the interface's blue on
  graphite, replacing the warm one. It is drawn by `scripts/icon.py`.
- The two filters in Reviews moved into the request list's own header, side
  by side, so the top bar is a single tidy row.
- New layout: a strip of icons down the left edge replaces the buttons in the
  toolbar. Home lists recent repositories; then the open repository, and
  your pull and merge requests; Help, Settings and your accounts sit at the
  bottom. Toolbar buttons have icons.
- The account button shows who is signed in on each forge. Syncing settings
  across devices is shown there but not available yet.
- New look: neutral greys with a blue accent in place of the cream and
  terracotta, the system typeface for headings, smaller headings and tighter
  controls. The dark theme is a true neutral dark, and the title bar follows
  the theme.
- Company servers: add a self-managed GitLab or a GitHub Enterprise server
  under Settings > Accounts. Its requests join the inbox and notifications.
- Threads on a line can be resolved and reopened, on GitHub and GitLab.
- On GitHub, "Request changes" sends what you typed as a review that asks
  for changes, and the request shows who asked.
- Descriptions and comments are shown as formatted text: headings, lists,
  tables, code and links. Links open in your browser. Images are not loaded;
  each is a link to the image.

## 0.3.0

- Settings is now a full page with a left panel of sections: General,
  Appearance, Notifications, Keyboard, Accounts, Git, Syntax, External
  editor, Terminal, Updates and About.
- Notifications: while the app runs, it looks for pull and merge requests
  that newly name you as reviewer, shows a macOS notification and puts a
  count on the Reviews button. Settings > Notifications turns it off, sets
  how often to look, and sends a test notification.
- Settings can be searched: type a setting's name, or a word about it, and
  click a result to go to its section.
- Help is now a page like Settings: the guide's sections on the left, with a
  search box.
- General: choose what the app shows when it starts, and forget the recent
  repositories.
- Appearance: size of the interface text, size of code in diffs, and
  compact rows in lists.
- Syntax: turn colouring of code off, choose how wide a tab is, and leave
  lines that differ only in spacing out of local diffs and History.
- Git: shows the Git that was found, and edits your name, email, default
  branch name and how Pull combines changes, in Git's own configuration.
- External editor: choose the editor, then open the repository (Editor in
  the toolbar, ⇧⌘E) or the selected file ("Open in editor") in it.
- Terminal: choose the terminal app; Terminal in the toolbar (⇧⌘T) opens it
  in the repository's folder.
- Keyboard: the shortcut list can be searched.
- About: links to the guide and the project, and "Show in Finder" for the
  folder that holds the settings.

## 0.2.0

- Updates: the app checks for a newer version when it starts and in
  Settings, shows what changed, and downloads the new disk image.
- Account setup: Settings shows, for GitHub and GitLab, the next step towards
  signing in. It can install the forge's tool with Homebrew and opens a
  Terminal window to sign in.
- A user guide, under Help or with ⌘/.
- A full menu bar: App, File, Edit, View, Repository, Window and Help.
- Approval is shown in blue.
- Errors from GitHub and GitLab say what failed and why, in plain words.
  Approve is no longer offered on your own GitHub pull request.

## 0.1.0

The first version, for macOS.

- Local Git: changed files with highlighted diffs; stage, unstage and discard
  by file or by block; commit and amend; branches; history; fetch, pull and
  push.
- Reviews: one list of the open pull and merge requests that involve you on
  GitHub and GitLab, with filters; read a request's description, commits,
  checks, conversation and diff; comment, reply, approve and revoke.
- Compare a request with an earlier version, and mark files as viewed.
- Light and dark themes, and keyboard shortcuts throughout.
