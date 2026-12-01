# Roadmap

Planned improvements for GitMe, ordered by the project's priorities: security first, then speed and
memory use, then features and polish. Items marked **Next** are the ones to pick up first.

Ideas and pull requests are welcome; please open an issue before starting on a larger item.

## Next

1. **Code-signed Windows builds.** Sign the `.exe` through a free open-source signing service (for
   example SignPath) so Windows SmartScreen stops warning. This needs the maintainer to register the
   project with the service; the release workflow already publishes build attestations.

## Speed and memory

- Store commit hashes as raw bytes instead of text, for very large histories (about 700 bytes per
  loaded commit today).

## Features and polish

- Interactive rebase: reorder, squash, edit and drop commits from a list.
- Drag a branch onto another branch to merge or rebase.
- Undo the last action using the reflog.
- Live progress for push, pull, fetch and clone.
- Side-by-side diffs and word-level change highlighting.
- More in the Settings window: font size and zoom that persist, choice of terminal, date format, and an
  optional periodic fetch.
- Git worktrees, and marking files stored with Git LFS.

## Distribution

- Homebrew, winget, Flathub and AUR packages for one-command installs.
- Show "new version available" next to the version number in the status bar and Settings when a newer
  release exists, with a link to download it. The check should be cheap (one request to GitHub's
  latest-release endpoint at most once a day) and possible to turn off.

## Code health

- Split `src/app.rs` into smaller modules (tabs, toolbar, actions).
- Unit tests for the graph layout and a smoke test that starts the app in CI.
