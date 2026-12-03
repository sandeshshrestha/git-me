# Working on GitMe

GitMe is a small, fast Git client for Windows, macOS and Linux, written in Rust with egui/eframe. It
shells out to the user's own `git` for everything. This file collects what you need to know before
changing it.

## Priorities and hard rules

In this order: **security**, then **speed, memory and CPU use**, then **features and UI polish**. When
two of these conflict, the earlier one wins.

- No drag-and-drop features.
- Keep dependencies to a minimum. Don't add a crate for something a few lines of code can do, and
  never anything web-based (no Electron, no webviews). New crates must pass `cargo deny` (see
  `deny.toml`).
- Never run commands through a shell. Pass arguments directly, put `--` before file paths, and check
  branch and tag names so they can't be read as options.
- Viewing a repository must never make git run a program from that repository: diffs use
  `--no-ext-diff --no-textconv`, and risky config (`core.fsmonitor`, filters, signing programs,
  hooks) goes through the "open safely" path in `git.rs`.
- No telemetry and no new network connections. The current ones are listed in the README's security
  section; keep that list accurate.
- Idle memory is about 38 MB private (Private_Clean + Private_Dirty from `/proc/<pid>/smaps_rollup`).
  Check that a change doesn't raise it.

## Code style

- Write it the way a careful developer on the team would. Comments only for what the code can't
  say itself; no doc comments that restate a function, no section banners, no narration.
- No abstraction without real repetition: no one-off helpers or wrappers, no named constants for
  values used once.
- No defensive handling for cases that can't happen.
- Match the surrounding code's naming and idiom, and keep each diff to what the task needs.
- `rustfmt.toml` sets `max_width = 120`. CI runs `cargo fmt --check` and
  `cargo clippy --all-targets -- -D warnings`.

## Build, test, CI

```sh
cargo build --release          # target/release/gitme
cargo test                     # unit tests, including i18n checks and real git repos in temp dirs
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo deny check               # advisories, licenses, bans, sources
```

- `.github/workflows/ci.yml` runs fmt, clippy, tests, builds on macOS and Windows, and `cargo deny`
  on every push and every Monday.
- If `cargo deny` fails in CI but passes locally, the local crates.io index is probably stale. A
  yanked crate is the usual cause; fix it with `cargo update -p <crate>`.
- `pages.yml` deploys `site/` with two screenshots from `docs/`.
- `release.yml` builds Linux (tar.gz, AppImage, deb, rpm on x86_64 and aarch64), Windows and a
  universal macOS dmg when a `v*` tag is pushed, attests the builds and publishes a GitHub release.
  Third-party actions are pinned to full commit hashes; keep it that way.

## Releasing

1. Bump `version` in `Cargo.toml` and build once so `Cargo.lock` follows.
2. Commit as `Release X.Y.Z`.
3. Tag `vX.Y.Z` and push the branch and the tag.

Use a patch version for fixes only.

## Commits

- One fix or feature per commit, with its README and screenshot updates in the same commit.
- Write commit subjects as plain sentences in the imperative, e.g. "Let the Remote section collapse
  again".
- Don't add co-author trailers or tool attribution lines to commits or pull requests.

## Layout of the code

| File | What it holds |
| --- | --- |
| `src/main.rs` | Entry point: askpass helper mode, single-instance hand-over, window options |
| `src/app.rs` | `GitMe` app state, `Repo` (per tab), `Selection`, `Dialog`, the top-level `ui` that lays out panels |
| `src/app/actions.rs` | `Action` enum, keyboard shortcuts, and `apply`, where every user action is carried out |
| `src/app/messages.rs` | Handling of results coming back from the worker |
| `src/worker.rs` | Background thread pool; jobs return a `Msg` and wake the UI |
| `src/git.rs` | Every git call, parsing, `Snapshot` (refs, commits, status), diffs, staging of hunks and lines, safe-open |
| `src/graph.rs` | Commit graph lane layout (`Layout`, `Row`, `Seg`) |
| `src/app/history.rs` | Graph and commit list drawing, WIP row, keyboard navigation |
| `src/app/details.rs` | Right panel: commit details or the working tree (unstaged, staged, commit box) |
| `src/app/diff_view.rs` | Unified and split diffs, line and hunk staging, and the per-conflict view for conflicted files |
| `src/app/file_view.rs` | File history, blame and revision compare |
| `src/app/sidebar.rs` | Left sidebar (local, remote, tags, submodules, stashes) and the collapsed icon rail |
| `src/app/toolbar.rs` | Branch chip, toolbar icon groups, status bar |
| `src/app/tabs.rs` | Repository tabs |
| `src/app/palette.rs` | Ctrl/Cmd+P picker for branches and repositories |
| `src/app/dialogs.rs` | Modal dialogs (confirm, branch, clone, remote, rebase, credentials) |
| `src/app/settings_dialog.rs` | Settings dialog with its section list |
| `src/app/theme.rs` | Fonts, visuals and shared colours (`ACCENT`, `graph_bg`, `ahead`) |
| `src/app/icons.rs` | Every icon, drawn with the painter |
| `src/i18n.rs` | Translations and language detection |
| `src/settings.rs` | Settings saved as JSON in the user config folder |
| `src/ai.rs` | Optional AI commit messages through an OpenAI-compatible endpoint, called with the system `curl` |
| `src/askpass.rs` | Password prompts from git, passed back over a local socket with a per-session secret |
| `src/avatar.rs` | Gravatar pictures, fetched with `curl` and cached |
| `src/scan.rs` | Finds repositories in the home folder for the picker |
| `src/update.rs` | Once-a-day check for a new release |
| `src/launch.rs` | Opening the editor, terminal and file manager |
| `src/instance.rs` | Single instance: a second launch hands its path to the running one |

### How a frame works

The UI never blocks on git. Views push `Action`s into a `Vec<Action>`, and `GitMe::apply` runs them
after drawing. Slow work goes to `self.worker.spawn(move || ... Msg::...)`, and the result comes back
through `receive` → `messages.rs`. Results carry the repository path, plus a generation number where
it matters, so a stale answer for another tab is dropped.

## UI design ("Graphite")

- **Theme:** dark by default with a light theme. Colours live in `theme::install`. The accent is
  `rgb(91, 163, 245)`. The graph background (`theme::graph_bg`) is slightly darker than the panels in
  dark mode.
- **Fonts:** Inter Regular and SemiBold, subset to Latin, in `assets/fonts/` under the OFL (keep
  `Inter-LICENSE.txt`). Use `theme::semibold(text)` for bold text; egui's default fonts are the
  fallback for other scripts.
- **Icons:** buttons are icons, not text, with a tooltip saying what they do. All icons are drawn with
  the painter in `icons.rs`. Don't add an icon font or image assets. `icons::button` gives the
  standard 30×28 icon button.
- **Sizes:** sidebar items and file rows are 26 px; tabs are 30 px rounded pills; the toolbar row is
  32 px.
- **The commit graph's look is settled.** Don't restyle it.
- Any visible change needs fresh screenshots in `docs/` (see below), in dark and light where both
  exist.

### egui pitfalls this code has already hit

- Labels are selectable by default and swallow clicks. For a row made clickable with
  `ui.interact(...)` over labels, set `ui.style_mut().interaction.selectable_labels = false` (see
  `palette.rs`).
- A widget registered later wins the hit test. An area laid over a row for a context menu must not
  cover the row's toggle or buttons (see the Remote header in `sidebar.rs`).
- Labels in a horizontal layout don't wrap. Use `egui::Label::new(...).wrap()`, and allow
  `break_anywhere` for paths. Long text must wrap or be shortened so the side panels can be narrowed.
- `with_layout(Layout::right_to_left(Align::Center))` inside a scroll area takes the full height. Use
  `Align::Min` inside `horizontal_top` for a top-right button.
- To keep a title clear of buttons on the right, lay out the buttons first with `right_to_left`, then
  add the title in a nested `left_to_right` that fills what's left (see the diff header).
- Hovering must never override keyboard selection in lists: only follow the mouse when the pointer
  has actually moved (see `palette.rs`).

## The commit graph (`graph.rs`)

- Lanes are assigned in a single pass over the commits in display order. Colours come from a counter
  as lanes are created, and `lane_color` maps them onto an 8-colour palette.
- The layout must not depend on which branch is checked out. Node positions and colours stay the same
  when the user switches branches.
- The WIP row's dashed line runs straight up from the checked-out commit, in that commit's own column
  (`Layout::link_wip`). When that column is taken above the commit, only the rows above it shift one
  column right from there, and they curve back at the commit.
- A stash's first parent keeps its own lane. A merge whose other parent is an existing lane curves
  into that lane.
- `Layout::extend` is called once per page of history, so a change must work when the checked-out
  commit arrives in a later page.

## Translations

Every user-visible string goes through `tr("English")` or `trf("... {name} ...", &[("name", value)])`.
The `TEXTS` table in `i18n.rs` holds `(English, Danish, Swedish)` for each string. The tests
fail when a used string is missing, a translation is unused or duplicated, or a placeholder is lost.
Remove a string from the table when it stops being used.

## README and screenshots

- Keep `README.md` in step with every change it describes: features, usage, the keyboard shortcut
  table and the security section.
- `docs/` holds `screenshot.png`, `screenshot-light.png`, `screenshot-diff.png`,
  `screenshot-diff-light.png`, `screenshot-conflict.png` and `screenshot-rebase.png`.
  - Take them at 1280×800 from a release build, using a demo repository called `shop`: a few
    branches and merges, a tag, a stash, a remote, and authors with neutral example names and
    `example.com` addresses.
  - Use a throwaway HOME and XDG folders, so the screenshots never show real repositories, names or
    paths.
  - On Linux, a nested X server (Xephyr) with `xdotool` and ImageMagick's `import` makes this
    repeatable.
- `ROADMAP.md` lists planned work in priority order.
