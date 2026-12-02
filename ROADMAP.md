# Roadmap

Planned improvements for GitMe, ordered by the project's priorities: security first, then speed and
memory use, then features and polish. Items marked **Next** are the ones to pick up first.

Ideas and pull requests are welcome; please open an issue before starting on a larger item.

## Next

1. **Code-signed Windows builds.** Sign the `.exe` through a free open-source signing service (for
   example SignPath) so Windows SmartScreen stops warning. This needs the maintainer to register the
   project with the service; the release workflow already publishes build attestations.

## Fixes

- The uncommitted-changes (WIP) row is drawn above the newest commit, so it looks like it belongs to
  that commit's branch. Connect it to the checked-out commit instead, with a dashed line in the
  checked-out branch's lane.
- Selecting the WIP row leaves the right panel empty even when files have changed. It should list
  the changed files so they can be staged and committed from there.

## Features and polish

- When one commit has several branches or tags, show the first label with a "+N" chip for the rest,
  and list them all when the row is hovered.
- Right-clicking a branch, tag or stash label in the graph opens the same menu as that item in the
  sidebar, instead of the commit menu.
- Git worktrees.

## Distribution

- Homebrew, winget, Flathub and AUR packages for one-command installs.

## Code health

- Unit tests for the graph layout and a smoke test that starts the app in CI.
