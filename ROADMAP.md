# Roadmap

Planned improvements for GitMe, ordered by the project's priorities: security first, then speed and
memory use, then features and polish. Items marked **Next** are the ones to pick up first.

Ideas and pull requests are welcome; please open an issue before starting on a larger item.

## Next

1. **Code-signed Windows builds.** Sign the `.exe` through a free open-source signing service (for
   example SignPath) so Windows SmartScreen stops warning. This needs the maintainer to register the
   project with the service; the release workflow already publishes build attestations.

## Features and polish

- Drag a branch onto another branch to merge or rebase.
- Git worktrees, and marking files stored with Git LFS.

## Distribution

- Homebrew, winget, Flathub and AUR packages for one-command installs.

## Code health

- Split `src/app.rs` into smaller modules (tabs, toolbar, actions).
- Unit tests for the graph layout and a smoke test that starts the app in CI.
