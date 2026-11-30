# Roadmap

Planned improvements for GitMe, ordered by the project's priorities: security first, then speed and
memory use, then features and polish. Items marked **Next** are the ones to pick up first.

Ideas and pull requests are welcome; please open an issue before starting on a larger item.

## Next

1. **Password and passphrase prompt.** Pushing to an HTTPS remote without a credential helper, or using
   an SSH key with a passphrase, currently fails because GitMe stops git from asking in a terminal. Add
   a small dialog that git calls through `GIT_ASKPASS` / `SSH_ASKPASS`, keeping nothing on disk.
2. **Signed, verifiable releases.** Publish build provenance attestations so anyone can verify a
   download came from this repository's workflow, sign Windows builds through a free open-source
   signing service to avoid SmartScreen warnings, and pin workflow actions and the AppImage tool to
   exact versions and checksums.
3. **Load only the visible tab at startup.** Background tabs load the first time they are opened, so
   launching with many tabs is faster and uses less memory.
4. **Search history** (`Ctrl/Cmd + F`) by message, author, hash or file, with matches highlighted in the
   graph.
5. **File history and blame.** Every commit that touched a file, and who last changed each line.
6. **Simpler tab strip actions.** Remove the Recent button (recent repositories are already in
   `Ctrl/Cmd + P`), and replace the Theme button with a Settings button that opens a settings window.
   It starts with the theme choice and is where future settings go.

## Security

- Run `cargo audit` and `cargo deny` in CI and enable Dependabot for crates and workflow actions.
- Warn before working in a repository whose `.git/config` can make git run programs on read commands
  (for example `core.fsmonitor`), and offer to open it with those settings turned off.

## Speed and memory

- Refresh only what changed: the file status when the index changes, the branches when refs change,
  instead of a full reload on every file event.
- Store history compactly for very large repositories (100k+ commits): hashes as raw bytes and author
  names stored once.
- Extend the graph when loading more commits instead of laying out the whole history again.
- Cache branch label layout per row to lower the per-frame cost on dense graphs.

## Features and polish

- Interactive rebase: reorder, squash, edit and drop commits from a list.
- Drag a branch onto another branch to merge or rebase.
- Undo the last action using the reflog.
- Live progress for push, pull, fetch and clone.
- Side-by-side diffs and word-level change highlighting.
- More in the Settings window: font size and zoom that persist, choice of editor and terminal, date
  format, and an optional periodic fetch.
- Git worktrees, and marking files stored with Git LFS.

## Distribution

- Homebrew, winget, Flathub and AUR packages for one-command installs.
- Optional check for new versions, which would be the only network request GitMe makes on its own.

## Code health

- Split `src/app.rs` into smaller modules (tabs, toolbar, actions).
- Unit tests for the graph layout and a smoke test that starts the app in CI.
