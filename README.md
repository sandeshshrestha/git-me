<p align="center"><img src="assets/icon.png" width="96" alt=""></p>

<h1 align="center">GitMe</h1>

<p align="center">
  A fast, lightweight Git client for Windows, macOS and Linux.<br>
  Free and open source. No account, no subscription, no telemetry. Download it and use it.
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> ·
  <a href="#installation">Installation</a> ·
  <a href="#building-from-source">Build from source</a> ·
  <a href="LICENSE">MIT License</a>
</p>

![GitMe showing the commit graph, branches and working tree](docs/screenshot.png)

## Why GitMe

Most graphical Git clients are web apps in a desktop wrapper, need an account, or cost money
every month. GitMe is a single native binary written in Rust:

- **Small and light.** An 8 MB download that uses about 40 MB of memory with a repository of
  thousands of commits open. No bundled browser, no background services.
- **Zero CPU when idle.** The window only redraws when you interact with it or the repository changes.
  There are no timers and no polling.
- **Works with your setup.** GitMe runs the `git` already on your computer, so your SSH keys,
  credential helpers, hooks, commit signing and `.gitconfig` all work as they do in the terminal.
- **Private.** No accounts, no telemetry. Apart from your Git remotes, it only fetches author pictures
  from Gravatar and, once a day, the latest release number from GitHub. Both can be turned off.

## Features

- Search the whole history with `Ctrl/Cmd + F` by message, author, hash or file name, with matches
  highlighted in the graph; stepping to a match in older history loads it automatically
- Commit graph of all branches, remotes and tags, with colored lanes, author pictures from Gravatar
  (initials when an author has none; can be turned off in **Settings**) and branch labels
  that show whether a branch exists locally, on a remote, or both. When a commit has several labels,
  a **+N** chip stands in for the rest; hover it to list them all
- Author, date and SHA columns in the graph, hidden by default: right-click the graph's header (or open
  **Settings**) to show them. Dates use your system's regional format
- Sidebar with local branches, remote branches, tags, submodules and stashes. Hide it with the button at
  its bottom or `Ctrl/Cmd + B` to leave a strip of icons
- Icon toolbar: fetch, pull and push; new branch, clean up, stash and pop; undo. Hover any icon to see what it does and
  the git command it runs. A dot on pull or push means there are commits waiting
- The current branch sits in a chip at the left of the toolbar, with commits to push and pull
- Add, rename and remove remotes and change their URLs: right-click **Remote** or a remote's name
- File history (following renames) and blame for any file: right-click it, or use the clock and blame
  icons in the diff header
- Stashes appear in the graph next to the commit they were made on
- Signed commits (GPG or SSH) show whether the signature is verified, untrusted, expired or bad
- Hide branches, whole remotes, tags or stashes from the graph with the eye icon; GitMe remembers it
  per repository
- Stage, unstage and discard whole files, single hunks or individual lines, then commit or amend
- Discard every unstaged change at once with the bin icon next to **Unstaged**, after confirming. New
  files are deleted, staged changes are kept
- Right-click a new file to ignore it, every file with its extension, or its folder; GitMe adds the
  line to `.gitignore`
- Edit the subject and description of any commit on the current branch, not only the last one, without
  touching your working copy or staged changes: click the commit's title in the details panel. For a
  commit that's already pushed, GitMe says how many commits get rewritten and that a force push follows
- Optional AI commit messages from the staged diff, with any OpenAI-compatible API (OpenAI, Ollama,
  Open WebUI and others). Enter the endpoint URL and API key under **Settings**; the model is optional
  and **Test connection** lists the ones your endpoint offers
- Colored diffs with line numbers for commits, staged and unstaged changes, unified or side by side,
  with the changed words inside each edited line highlighted. Changed PNG, JPEG and GIF images are shown
  before and after, side by side
- Fetch, pull and push (sets the upstream for new branches automatically). Right-click the pull icon to
  merge or rebase, and a branch to set or remove its upstream. When git needs a username,
  password or SSH key passphrase, GitMe asks in a dialog; your credential helper or SSH agent still
  works as usual
- After a push, the link GitLab, GitHub, Gitea or Bitbucket prints for opening a merge or pull request
  appears in a banner; click it to open the page in your browser
- Checkout, create, rename, delete, merge, rebase and reset to branches from a right-click menu; deleting
  a branch that isn't fully merged offers to force delete it
- Clean up branches with the broom icon: it prunes remote branches deleted on the remote
  (`git remote prune`) and deletes local branches already merged into the main branch (`origin/HEAD`,
  or `main` or `master`). It lists those branches first, and you can untick any to keep them
- Switching branches takes your uncommitted changes along: GitMe stashes them, switches and brings
  them back, leaving a copy in the stash only if they conflict with the new branch. When they do, a
  banner says so and the conflicted files are listed on their own. Staged changes stay staged when
  the new branch can take them as they are
- Force push after amending or rebasing pushed commits: right-click a branch or the push icon. It
  uses `--force-with-lease --recurse-submodules=on-demand`, so git refuses if the remote changed since your
  last fetch
- Cherry-pick, revert, reset (soft, mixed, hard), tag and branch from any commit
- Apply the changes of one or several commits without committing them: **Cherry-pick without committing**
  leaves them staged, ready to edit or commit as one
- Push one tag or all of them, and delete tags locally or from the remote
- Cherry-pick, revert, squash, move or drop several commits at once: Ctrl/Cmd-click or Shift-click them in
  the graph
- Compare any two commits (select both, then right-click) or a branch with the current one (right-click
  the branch): see every file that differs and open each diff
- Stash all changes or only the files you pick, optionally keeping staged changes in place; apply,
  pop and drop
- Undo the last change on a branch (commit, amend, merge, rebase, reset, pull and more) with the undo icon
  or `Ctrl/Cmd + Z`; undoing a commit keeps its changes staged, and pushed work is never rewritten
- Clone and create repositories
- Open several repositories side by side in tabs; GitMe reopens them next time and only loads a tab
  when you switch to it. Right-click a tab to close it, the other tabs or all of them
- One window: starting GitMe again brings the open window to the front instead of opening a second one
- Submodules in the sidebar; double-click one to open it in its own tab, or open a changed one from its diff.
  A tick or a sync icon shows whether each is on the commit recorded in the repository; the sync icon next
  to **Submodules** runs `git submodule update`. Right-click one to discard its changes, commit its new
  commit, update, open, copy or delete it, or to edit `.gitmodules`
- Interactive rebase: right-click a commit to reorder, squash, fix up, edit or drop the commits made
  after it, oldest first, with a warning when any of them are already pushed
- Drop a commit from the current branch: right-click it and choose **Drop commit…**. With several commits
  selected, **Drop … commits…** removes them all in one rebase
- Squash the selected commits into the oldest of them with **Squash … commits**; every message is kept
- Reorder commits on the current branch: right-click one, or several selected ones, and choose **Move up**
  or **Move down** to swap places with the neighbouring commit. The moved commits stay selected, so the
  step can be repeated
- Fetch, pull, push and clone show live transfer progress, and long rebases and cherry-picks show
  which commit they are on (for example "Rebasing commit 972 of 1500")
- When a merge, rebase, cherry-pick or revert stops on a conflict, a banner shows where it stopped.
  Conflicted files get their own list above the unstaged ones, with **Mark all resolved**. Opening one
  shows each conflict on its own, numbered, with both sides labelled and real line numbers. Settle each
  conflict separately with **Use ours**, **Use theirs** or **Use both**, or click (Shift-click for a range)
  the exact lines to keep from either side and press **Use selected lines**. When the last conflict in a
  file is settled, the file is marked resolved. Then continue, skip that commit, or abort and go back to
  where you started
- Clicks made while git is busy are queued and run in order instead of being dropped
- Quick switcher (`Ctrl+P`) for the open repository's branches and the Git repos on your machine
- Open the repository in your terminal (`Ctrl+T`) or your editor (`Ctrl+O`; VS Code by default). Both
  can be changed in **Settings**; the file icon in a diff's header opens the changed file in the same editor
- Shows **Update to x.y.z** next to the version number when a newer release is out
- Refreshes automatically when the repository changes, and fetches the open repository in the background
  every 5 minutes (change or turn it off in **Settings**; remotes that need a password are skipped)
- Light and dark themes, or follow the system, set in the Inter typeface
- In English, Danish (dansk) or Swedish (svenska): GitMe follows your system language, and you can
  pick another in **Settings**

![Diff view](docs/screenshot-diff.png)

![Resolving a merge conflict](docs/screenshot-conflict.png)

![Interactive rebase](docs/screenshot-rebase.png)

![The commit graph in the light theme](docs/screenshot-light.png)

![The diff view in the light theme](docs/screenshot-diff-light.png)

## Installation

GitMe needs **Git 2.31 or newer**. These links always point to the latest release
(all files and checksums are on the [releases page](../../releases/latest)):

| System | Download |
| --- | --- |
| Windows 10 / 11 (64-bit) | [GitMe-windows-x64.exe](../../releases/latest/download/GitMe-windows-x64.exe) |
| macOS 11+ (Apple Silicon and Intel) | [GitMe-macos-universal.dmg](../../releases/latest/download/GitMe-macos-universal.dmg) |
| Debian, Ubuntu, Mint, Pop!_OS | [x86_64 .deb](../../releases/latest/download/GitMe-linux-x86_64.deb) · [ARM64 .deb](../../releases/latest/download/GitMe-linux-aarch64.deb) |
| Fedora, RHEL, openSUSE | [x86_64 .rpm](../../releases/latest/download/GitMe-linux-x86_64.rpm) · [ARM64 .rpm](../../releases/latest/download/GitMe-linux-aarch64.rpm) |
| Any Linux distribution | [x86_64 AppImage](../../releases/latest/download/GitMe-linux-x86_64.AppImage) · [ARM64 AppImage](../../releases/latest/download/GitMe-linux-aarch64.AppImage) |
| Arch and others | [x86_64 .tar.gz](../../releases/latest/download/GitMe-linux-x86_64.tar.gz) · [ARM64 .tar.gz](../../releases/latest/download/GitMe-linux-aarch64.tar.gz) |

### Windows

1. Install Git for Windows from [git-scm.com](https://git-scm.com/download/win) if you don't have it.
2. Download [GitMe-windows-x64.exe](../../releases/latest/download/GitMe-windows-x64.exe).
3. Run it. There is nothing to install; put the file wherever you like.

Windows SmartScreen may warn about an unrecognized app because the release is not code-signed.
Click **More info → Run anyway**.

### macOS

1. Download [GitMe-macos-universal.dmg](../../releases/latest/download/GitMe-macos-universal.dmg).
2. Open it and drag **GitMe** into **Applications**.
3. Start GitMe. If Git isn't installed yet, click **Install Git**: macOS opens Apple's installer for
   the Command Line Tools, which include Git. Click **Install**, and GitMe continues once it's done.
   (If you prefer Homebrew, `brew install git` works too.)

The app is not notarized by Apple, so the first launch is blocked. Either right-click GitMe in
Applications and choose **Open**, or run:

```sh
xattr -dr com.apple.quarantine /Applications/GitMe.app
```

### Linux

Install Git with your package manager if you don't have it, then pick the package for your system.
Replace `x86_64` with `aarch64` on ARM machines.

**Debian, Ubuntu, Mint, Pop!_OS**

```sh
sudo apt install ./GitMe-linux-x86_64.deb
```

**Fedora, RHEL**

```sh
sudo dnf install ./GitMe-linux-x86_64.rpm
```

**openSUSE**

```sh
sudo zypper install ./GitMe-linux-x86_64.rpm
```

**Any distribution (AppImage)**

```sh
chmod +x GitMe-linux-x86_64.AppImage
./GitMe-linux-x86_64.AppImage
```

**Arch and others (archive)**

```sh
tar xzf GitMe-linux-x86_64.tar.gz
./GitMe-linux-x86_64/gitme
```

The `.deb` and `.rpm` packages add GitMe to your applications menu. File dialogs use the XDG desktop
portal, which every major desktop ships. On a minimal window manager, install `xdg-desktop-portal` and a
backend such as `xdg-desktop-portal-gtk`.

### Verifying downloads

Every release includes a `SHA256SUMS` file. On Linux or macOS:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

Releases from v0.2.0 on also carry a signed build provenance attestation, which proves a file was built
by this repository's release workflow from a specific commit. With the [GitHub CLI](https://cli.github.com):

```sh
gh attestation verify GitMe-linux-x86_64.AppImage --repo sandeshshrestha/git-me
```

## Usage

Open a repository from the start screen, with `Ctrl/Cmd + P`, or with the open (folder), clone (arrow into a
tray) or new (plus) icons at the right end of the tab strip. The gear next to them opens **Settings**, grouped into
General, Appearance, Editor and terminal, Fetching, AI commit messages and Keyboard shortcuts. Then:

- **Click** a commit to see its message and changed files; click a file to see its diff.
- **Click a commit hash** anywhere (details, file history, blame) to jump to that commit in the graph.
- **Click the WIP row** at the top of the graph to stage changes and commit.
- **In a diff**, use **Stage hunk** on any hunk, or click lines (Shift-click for a range) and stage,
  unstage or discard just those lines.
- The **columns** icon in the diff header switches between side-by-side and single-column diffs.
- **Double-click** a branch in the sidebar or its label in the graph to check it out.
- **Ctrl/Cmd-click** or **Shift-click** commits to select several, then right-click to cherry-pick,
  revert, squash, move or drop them together. Shift-click takes the commits on the line between the two
  and leaves out other branches' commits that only sit between them in the list.
- **Right-click a commit** and choose **Interactive rebase from here…** to rework the commits after it.
- **Right-click** branches, tags, stashes, commits and files, in the sidebar or the graph, for everything
  else, including file history and blame. In a file's history, click a commit to see its details and
  files in the sidebar.
- **Hover** any toolbar icon to see what it does and which git command it runs.

| Shortcut | Action |
| --- | --- |
| `Ctrl/Cmd + P` | Find and switch branches and repositories: local branches and remote branches without a local copy (picking one checks it out and selects it in the graph, like double-clicking it in the sidebar), then recent repos and Git repos up to 4 folders deep in your home folder; a repository whose folder is gone drops out of the list. The last entry, **Browse for a folder…**, opens any other repository. Small spelling mistakes still match, with the closest matches first |
| `Ctrl/Cmd + F` | Search history; `Enter` / `Shift + Enter` for next / previous match |
| `Ctrl/Cmd + Tab` / `Ctrl/Cmd + Shift + Tab` | Next / previous tab |
| `Ctrl/Cmd + Plus` / `Ctrl/Cmd + Minus` / `Ctrl/Cmd + 0` | Make everything larger / smaller / back to normal; GitMe remembers the size (also in **Settings**) |
| `Ctrl/Cmd + W` | Close the tab |
| `Ctrl/Cmd + B` | Hide or show the sidebar |
| `Ctrl/Cmd + Z` | Undo the last change on the branch (when not typing in a text field) |
| `Ctrl/Cmd + T` | Open the repository in a terminal (the system's, or the one chosen in Settings) |
| `Ctrl/Cmd + O` | Open the repository in your editor (VS Code unless you pick another in Settings) |
| `Ctrl/Cmd + Enter` | Commit |
| `F5` | Refresh |
| `↑` / `↓` | Move through commits |
| `Esc` | Close the diff, file view, search bar or dialog; with none open, deselect the commit |

Settings and the list of recent repositories are stored in your user config folder
(`~/.config/gitme`, `%APPDATA%\gitme` or `~/Library/Application Support/gitme`).

## Security

- GitMe never runs commands through a shell. Every git call passes its arguments directly, with `--`
  before file paths, and branch and tag names are checked so they can't be read as options.
- Diffs are produced with `--no-ext-diff --no-textconv`, so a repository can't make GitMe run an
  external diff or filter program just by being viewed.
- When git asks for a password or passphrase, GitMe passes your answer straight to git over a local
  connection protected by a random per-session secret, and never stores it.
- The build workflows pin every third-party action to a full commit hash and check the SHA-256 of
  downloaded build tools. CI checks every dependency against the RustSec advisory database and an
  allow-list of licenses on each push and every Monday, using `cargo deny`.
- GitMe has no accounts or telemetry. Its only connections are:
  - fetches, pulls, pushes, clones and remote prunes, made by your own git: the ones you start, plus a background
    fetch of the open repository every 5 minutes (**Settings → Fetching**);
  - GitHub's latest-release endpoint, at most once a day, to show when a new version is out. Nothing
    about you or your repositories is sent. Turn it off in **Settings → General**;
  - Gravatar, for author pictures: it receives a SHA-256 hash of each visible author's email address.
    Pictures are cached for a week. Turn this off in **Settings → Appearance**;
  - the AI endpoint you choose, only if you set one up and only when you click the generate button.
- AI requests go over HTTPS (plain HTTP only to a model on your own computer) through the system
  `curl`, with the API key passed on standard input so it never shows up in process listings. The key
  is stored in GitMe's settings file, which only your user account can read.
- Before opening a repository whose settings or hooks make git run programs on its own
  (`core.fsmonitor`, filter programs, signing programs, `core.hooksPath` or hook files), GitMe lists them
  and offers to open it safely, with all of them turned off. Your choice is remembered until those settings change.

## Building from source

Install Rust from [rustup.rs](https://rustup.rs), then:

```sh
git clone <this repository>
cd git-me
cargo build --release
```

The binary is `target/release/gitme` (`gitme.exe` on Windows).

## Releasing

1. Update `version` in `Cargo.toml` and commit.
2. Tag the commit and push the tag:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

The [release workflow](.github/workflows/release.yml) builds every package on Windows, macOS and
Linux runners and publishes them, with checksums, as a GitHub release.

The website in [`site/`](site/) is published by the [website workflow](.github/workflows/pages.yml)
on every push to `main`. Turn it on once under **Settings → Pages → Source: GitHub Actions**.

## Roadmap

See [ROADMAP.md](ROADMAP.md) for what's planned next.

## Contributing

Bug reports and pull requests are welcome. Please open an issue first for larger changes so we
can agree on the approach. Run `cargo fmt` and `cargo clippy` before sending a pull request.

## License

GitMe is released under the [MIT License](LICENSE).
The bundled Inter typeface is by The Inter Project Authors and released under the
[SIL Open Font License 1.1](assets/fonts/Inter-LICENSE.txt).
