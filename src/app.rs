mod actions;
mod details;
mod dialogs;
mod diff_view;
mod file_view;
mod history;
mod icons;
mod messages;
mod palette;
mod settings_dialog;
mod sidebar;
mod tabs;
mod theme;
mod toolbar;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use notify::Watcher;

use crate::askpass;
use crate::avatar::Avatars;
use crate::git::{self, CommitDetail, Diff, DiffTarget, Oid, Snapshot};
use crate::settings::{Ai, GraphColumns, Hidden, Settings, Theme};
use crate::update;
use crate::worker::{Msg, Worker};
use actions::{Action, confirm, git_action, reset_menu};

const PAGE: usize = 2000;

#[derive(Clone, PartialEq, Eq)]
enum Selection {
    Nothing,
    Wip,
    Commit(String),
}

enum Dialog {
    Untrusted {
        path: PathBuf,
        risks: Vec<String>,
    },
    Settings {
        section: usize,
        theme: Theme,
        ai: Ai,
        show_key: bool,
        gravatar: bool,
        editor: String,
        terminal: String,
        fetch_minutes: u64,
        language: crate::i18n::Language,
        check_updates: bool,
        columns: GraphColumns,
        test: Option<Result<String, String>>,
        models: Vec<String>,
    },
    Confirm {
        text: String,
        args: Vec<String>,
        input: Option<String>,
    },
    Branch {
        at: String,
        name: String,
        checkout: bool,
    },
    Tag {
        at: String,
        name: String,
    },
    Rename {
        from: String,
        name: String,
    },
    Upstream {
        branch: String,
        choice: String,
        options: Vec<String>,
    },
    Remote {
        old: Option<(String, String)>,
        name: String,
        url: String,
    },
    Stash {
        message: String,
        keep_staged: bool,
        files: Vec<(String, bool)>,
    },
    Rebase(git::RebasePlan),
    DiscardAll(usize),
    Cleanup {
        base: String,
        remotes: Vec<String>,
        branches: Vec<(String, bool)>,
    },
    Clone {
        url: String,
        parent: String,
    },
}

struct Repo {
    path: PathBuf,
    git_dir: PathBuf,
    name: String,
    snap: Snapshot,
    labels: HashMap<Oid, Vec<history::Label>>,
    generation: u64,
    loading: bool,
    loaded_at: Instant,
    limit: usize,
    selection: Selection,
    detail: Option<CommitDetail>,
    diff: Option<(DiffTarget, Option<Result<Diff, String>>)>,
    message: String,
    amend: bool,
    committing: bool,
    rewriting: bool,
    picked: BTreeSet<usize>,
    anchor: Option<usize>,
    reload_diff: bool,
    marked: BTreeSet<Oid>,
    loading_more: bool,
    editing: Option<(String, String)>,
    generating: bool,
    search: Option<Search>,
    file_view: Option<FileView>,
    hidden: Hidden,
    scroll_to: Option<(usize, bool)>,
    scroll_y: f32,
    shown_rows: usize,
    view_h: f32,
    busy: Option<Busy>,
    review: Option<String>,
    seek: Option<String>,
    rejected: Option<String>,
    fetched: Option<Instant>,
    fetching: bool,
    queue: VecDeque<(Vec<String>, Option<String>)>,
    dirty: Arc<AtomicBool>,
    index_dirty: Arc<AtomicBool>,
    _watcher: Option<notify::RecommendedWatcher>,
}

impl Repo {
    fn wip_rows(&self) -> usize {
        usize::from(!self.snap.status.is_empty())
    }

    fn set_snapshot(&mut self, snap: Snapshot) {
        self.labels = history::build_labels(&snap, &self.hidden);
        self.snap = snap;
        self.find();
    }

    fn find(&mut self) {
        let Some(search) = &mut self.search else { return };
        let query = search.query.trim().to_lowercase();
        let current = search.current.map(|c| search.matches[c]);
        search.matches.clear();
        search.current = None;
        search.total = 0;
        if query.is_empty() {
            return;
        }
        let has = |text: &str| text.to_lowercase().contains(&query);
        for (i, commit) in self.snap.commits.iter().enumerate() {
            if commit.hash.to_string().starts_with(&query)
                || has(&commit.subject)
                || has(&commit.body)
                || has(&commit.author)
                || search.deep.contains(&commit.hash)
            {
                search.matches.push(i);
            }
        }
        let outside = search.deep.len()
            - search
                .matches
                .iter()
                .filter(|&&i| search.deep.contains(&self.snap.commits[i].hash))
                .count();
        search.total = search.matches.len() + outside;
        search.current = current.and_then(|i| search.matches.iter().position(|&m| m == i));
    }
}

enum FileView {
    Compare {
        from: String,
        to: String,
        files: Option<Result<Vec<git::FileChange>, String>>,
    },
    History {
        path: String,
        commits: Option<Result<Vec<git::FileCommit>, String>>,
    },
    Blame {
        path: String,
        rev: Option<String>,
        lines: Option<Result<Vec<git::BlameLine>, String>>,
    },
}

struct Search {
    query: String,
    deep: HashSet<Oid>,
    matches: Vec<usize>,
    total: usize,
    current: Option<usize>,
    focus: bool,
    typed: Option<Instant>,
    seeking: bool,
}

struct Busy {
    label: String,
    since: Instant,
    polled: Instant,
    progress: Option<git::Progress>,
    transfer: Option<String>,
}

impl Busy {
    fn new(label: String) -> Self {
        Self {
            label,
            since: Instant::now(),
            polled: Instant::now(),
            progress: None,
            transfer: None,
        }
    }
}

struct Palette {
    query: String,
    selected: usize,
}

pub struct GitMe {
    settings: Settings,
    instance: crate::instance::Pending,
    worker: Worker,
    repo: Option<Repo>,
    others: Vec<Repo>,
    active: usize,
    dialog: Option<Dialog>,
    palette: Option<Palette>,
    found: Option<Vec<PathBuf>>,
    scanning: bool,
    error: Option<String>,
    cloning: Option<Busy>,
    git_version: Option<String>,
    focused: bool,
    restoring: bool,
    prompts: VecDeque<askpass::Request>,
    avatars: Avatars,
    secret: String,
    checking: bool,
}

fn hint(resp: egui::Response, title: &str, text: &str, command: Option<&str>) -> egui::Response {
    resp.on_hover_ui(|ui| {
        ui.set_max_width(320.0);
        ui.label(RichText::new(title).strong());
        ui.label(text);
        if let Some(command) = command {
            ui.add_space(2.0);
            ui.label(RichText::new(command).monospace().weak());
        }
    })
}

fn tilde(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn short(rev: &str) -> &str {
    if rev.len() >= 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        &rev[..7]
    } else {
        rev
    }
}

fn apply_theme(ctx: &egui::Context, theme: Theme) {
    ctx.set_theme(match theme {
        Theme::System => egui::ThemePreference::System,
        Theme::Light => egui::ThemePreference::Light,
        Theme::Dark => egui::ThemePreference::Dark,
    });
}

fn watch(
    ctx: &egui::Context,
    git_dir: &Path,
    dirty: Arc<AtomicBool>,
    index_dirty: Arc<AtomicBool>,
) -> Option<notify::RecommendedWatcher> {
    let ctx = ctx.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else { return };
        let changed: Vec<_> = event
            .paths
            .iter()
            .filter(|p| p.extension().is_none_or(|e| e != "lock"))
            .collect();
        if event.kind.is_access() || changed.is_empty() {
            return;
        }
        if changed.iter().all(|p| p.file_name().is_some_and(|n| n == "index")) {
            index_dirty.store(true, Ordering::Relaxed);
        } else {
            dirty.store(true, Ordering::Relaxed);
        }
        ctx.request_repaint_after(Duration::from_millis(300));
    })
    .ok()?;
    watcher.watch(git_dir, notify::RecursiveMode::NonRecursive).ok()?;
    let _ = watcher.watch(&git_dir.join("refs"), notify::RecursiveMode::Recursive);
    Some(watcher)
}

impl GitMe {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let settings = Settings::load();
        theme::install(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, settings.theme);
        cc.egui_ctx.set_zoom_factor(settings.zoom);
        crate::i18n::set(settings.language);
        let worker = Worker::new(cc.egui_ctx.clone());
        let avatars = Avatars::new(worker.sender(), cc.egui_ctx.clone(), settings.author_pictures);
        let mut app = Self {
            instance: crate::instance::listen(cc.egui_ctx.clone()),
            worker,
            avatars,
            git_version: git::version(),
            settings,
            repo: None,
            others: Vec::new(),
            active: 0,
            dialog: None,
            palette: None,
            found: None,
            scanning: false,
            error: None,
            cloning: None,
            focused: true,
            restoring: true,
            prompts: VecDeque::new(),
            secret: String::new(),
            checking: false,
        };
        askpass::start(app.worker.sender(), cc.egui_ctx.clone());
        let last = app.settings.last.clone();
        let mut tabs = app.settings.tabs.clone();
        if tabs.is_empty() {
            tabs.extend(last.clone());
        }
        for path in tabs.into_iter().filter(|p| p.exists()) {
            app.open(&cc.egui_ctx, path);
        }
        app.restoring = false;
        if let Some(i) = last.and_then(|last| app.tab_paths().iter().position(|p| **p == last)) {
            app.switch_tab(&cc.egui_ctx, i);
        }
        if app
            .repo
            .as_ref()
            .is_some_and(|r| r.dirty.swap(false, Ordering::Relaxed))
        {
            app.refresh();
        }
        app
    }

    fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        let (root, git_dir) = match git::locate(&path) {
            Ok(found) => found,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        if let Some(i) = self.tab_paths().iter().position(|p| **p == root) {
            self.switch_tab(ctx, i);
            return;
        }
        let risks = git::risky_settings(&root, &git_dir);
        if !risks.is_empty() {
            match self.settings.trust.get(&root) {
                Some(trust) if trust.risks == risks => {
                    if trust.safe {
                        git::open_safely(&root, &risks);
                    }
                }
                _ => {
                    self.dialog = Some(Dialog::Untrusted { path: root, risks });
                    return;
                }
            }
        }
        let dirty = Arc::new(AtomicBool::new(self.restoring));
        let index_dirty = Arc::new(AtomicBool::new(false));
        let name = root
            .file_name()
            .map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned());
        self.settings.add_recent(root.clone());
        let hidden = self.settings.hidden.get(&root).cloned().unwrap_or_default();
        if let Some(current) = self.repo.take() {
            self.others.insert(self.active, current);
            self.active = self.others.len();
        }
        self.repo = Some(Repo {
            hidden,
            _watcher: watch(ctx, &git_dir, dirty.clone(), index_dirty.clone()),
            index_dirty,
            path: root,
            git_dir,
            name,
            snap: Snapshot::default(),
            labels: HashMap::new(),
            generation: 0,
            loading: false,
            loaded_at: Instant::now(),
            limit: PAGE,
            selection: Selection::Wip,
            detail: None,
            diff: None,
            message: String::new(),
            amend: false,
            committing: false,
            rewriting: false,
            picked: BTreeSet::new(),
            anchor: None,
            reload_diff: false,
            marked: BTreeSet::new(),
            loading_more: false,
            editing: None,
            generating: false,
            search: None,
            file_view: None,
            scroll_to: None,
            scroll_y: 0.0,
            shown_rows: 0,
            view_h: 0.0,
            busy: None,
            review: None,
            seek: None,
            rejected: None,
            fetched: None,
            fetching: false,
            queue: VecDeque::new(),
            dirty,
        });
        self.error = None;
        if self.restoring {
            return;
        }
        self.show_title(ctx);
        self.save_tabs();
        self.refresh();
    }

    fn refresh(&mut self) {
        if let Some(repo) = &mut self.repo {
            Self::load(&self.worker, repo);
        }
    }

    fn refresh_status(&mut self) {
        let Some(repo) = &mut self.repo else { return };
        repo.generation += 1;
        repo.loading = true;
        let (generation, path, git_dir) = (repo.generation, repo.path.clone(), repo.git_dir.clone());
        self.worker.spawn(move || {
            let status = git::load_status(&path, &git_dir);
            Msg::Status(path, generation, status)
        });
    }

    fn load(worker: &Worker, repo: &mut Repo) {
        repo.generation += 1;
        repo.loading = true;
        let (generation, path, git_dir, limit, hidden) = (
            repo.generation,
            repo.path.clone(),
            repo.git_dir.clone(),
            repo.limit,
            repo.hidden.clone(),
        );
        worker.spawn(move || {
            let snap = git::load(&path, &git_dir, limit, &hidden).map(Box::new);
            Msg::Snapshot(path, generation, snap)
        });
    }

    fn git(&mut self, args: Vec<String>, input: Option<String>) {
        if let Some(repo) = &mut self.repo {
            Self::run_git(&self.worker, repo, args, input);
        }
    }

    fn run_git(worker: &Worker, repo: &mut Repo, args: Vec<String>, input: Option<String>) {
        if repo.busy.is_some() {
            repo.queue.push_back((args, input));
            return;
        }
        let label = format!("git {}", args.join(" "));
        repo.busy = Some(Busy::new(
            label.lines().next().unwrap_or_default().chars().take(80).collect(),
        ));
        repo.rewriting = input.is_none() && args.iter().take(2).eq(["rebase", "-i"]);
        let path = repo.path.clone();
        let report = worker.reporter(Some(path.clone()));
        worker.spawn(move || {
            let result = match input {
                Some(input) => git::run_with_input(&path, &args, &input),
                None if args.iter().take(2).eq(["fetch", "--all"]) => {
                    git::run(&path, &["remote"]).and_then(|remotes| {
                        for remote in remotes.lines() {
                            let mut each = vec!["fetch", "--progress", remote];
                            each.extend(args[2..].iter().map(String::as_str));
                            git::run_with_progress(&path, &each, &report)?;
                        }
                        Ok(String::new())
                    })
                }
                None if matches!(args[0].as_str(), "fetch" | "pull" | "push") => {
                    let mut args = args;
                    args.insert(1, "--progress".into());
                    git::run_with_progress(&path, &args, &report)
                }
                None if args[0] == "switch" => git::switch_keeping_changes(&path, &args),
                None if args.iter().take(2).eq(["rebase", "-i"]) => git::rewrite_commits(&path, &args[2], &args[3..]),
                None => git::run(&path, &args),
            };
            Msg::Done(path, result)
        });
    }

    fn select(&mut self, selection: Selection) {
        let Some(repo) = &mut self.repo else { return };
        if repo.selection == selection && repo.diff.is_none() {
            return;
        }
        repo.selection = selection.clone();
        repo.diff = None;
        repo.editing = None;
        if let Selection::Commit(hash) = selection {
            if repo.detail.as_ref().is_some_and(|d| d.hash == hash) {
                return;
            }
            repo.detail = None;
            let path = repo.path.clone();
            self.worker.spawn(move || {
                let detail = git::detail(&path, &hash);
                Msg::Detail(path, hash, detail)
            });
        }
    }

    fn search_history(&mut self) {
        let Some(repo) = &mut self.repo else { return };
        let Some(search) = &mut repo.search else { return };
        if search.typed.is_none_or(|t| t.elapsed() < Duration::from_millis(400)) {
            return;
        }
        search.typed = None;
        let query = search.query.trim().to_string();
        if query.chars().count() < 2 {
            return;
        }
        let (path, history) = (repo.path.clone(), repo.snap.history.clone());
        self.worker.spawn(move || {
            let hits = history.search(&path, &query);
            Msg::DeepSearch(path, query, hits)
        });
    }

    fn auto_refresh(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let gained_focus = focused && !self.focused;
        self.focused = focused;
        if gained_focus && self.git_version.is_none() {
            self.git_version = git::version();
        }
        let Some(repo) = &mut self.repo else { return };
        if repo.loading || repo.busy.is_some() {
            return;
        }
        let fresh = repo.loaded_at.elapsed() < Duration::from_secs(2);
        if repo.dirty.swap(false, Ordering::Relaxed) {
            repo.index_dirty.store(false, Ordering::Relaxed);
            repo.reload_diff = matches!(repo.diff, Some((DiffTarget::Staged(_) | DiffTarget::Unstaged(_), _)));
            self.refresh();
        } else if repo.index_dirty.swap(false, Ordering::Relaxed) || (gained_focus && !fresh) {
            self.refresh_status();
        }
    }

    fn check_for_update(&mut self) {
        let due = now().saturating_sub(self.settings.update_checked) > 24 * 3600;
        if self.settings.check_updates && due && !self.checking {
            self.checking = true;
            self.worker.spawn(|| Msg::Latest(update::latest()));
        }
    }

    fn periodic_fetch(&mut self, ctx: &egui::Context) {
        let every = Duration::from_secs(60 * self.settings.fetch_minutes);
        let Some(repo) = self
            .repo
            .as_mut()
            .filter(|r| !every.is_zero() && !r.snap.remotes.is_empty())
        else {
            return;
        };
        let since = repo.fetched.map_or(every, |t| t.elapsed());
        if since < every || repo.fetching || repo.busy.is_some() {
            ctx.request_repaint_after(every.saturating_sub(since).max(Duration::from_secs(1)));
            return;
        }
        repo.fetching = true;
        repo.fetched = Some(Instant::now());
        let path = repo.path.clone();
        self.worker.spawn(move || {
            let _ = git::fetch_quietly(&path);
            Msg::Fetched(path)
        });
    }
}

impl eframe::App for GitMe {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::instance::bring_forward(&ctx, frame, &self.instance);
        if ctx.zoom_factor() != self.settings.zoom {
            self.settings.zoom = ctx.zoom_factor();
            self.settings.save();
        }
        self.receive(&ctx);
        self.auto_refresh(&ctx);
        self.periodic_fetch(&ctx);
        self.check_for_update();
        self.search_history();

        let mut acts = Vec::new();
        self.shortcuts(&ctx, &mut acts);
        self.tab_bar(ui, &mut acts);
        self.toolbar(ui, &mut acts);
        self.busy_banner(ui);
        self.status_bar(ui, &mut acts);
        self.error_bar(ui);

        let ai_ready = self.settings.ai.configured();
        let split = self.settings.split_diff;
        let columns = self.settings.columns;
        let sidebar_hidden = self.settings.sidebar_hidden;
        if let Some(repo) = &mut self.repo {
            let busy = repo.busy.is_some();
            Self::state_banner(ui, &repo.snap, &mut acts);
            Self::stash_conflict_banner(ui, &repo.snap);
            Self::review_banner(ui, repo, &mut acts);
            Self::rejected_banner(ui, repo, &mut acts);
            if sidebar_hidden {
                egui::Panel::left("rail")
                    .resizable(false)
                    .exact_size(44.0)
                    .show(ui, |ui| sidebar::rail(ui, repo, &mut acts));
            } else {
                egui::Panel::left("sidebar")
                    .resizable(true)
                    .default_size(220.0)
                    .show(ui, |ui| sidebar::show(ui, repo, &mut acts));
            }
            if matches!(repo.selection, Selection::Commit(_))
                || (repo.selection == Selection::Wip && repo.wip_rows() == 1)
            {
                egui::Panel::right("details")
                    .resizable(true)
                    .default_size(340.0)
                    .min_size(260.0)
                    .show(ui, |ui| {
                        details::show(ui, repo, busy, ai_ready, &self.avatars, &mut acts)
                    });
            }
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::central_panel(ui.style())
                        .inner_margin(0)
                        .fill(theme::graph_bg(ui.visuals())),
                )
                .show(ui, |ui| {
                    if repo.diff.is_some() {
                        diff_view::show(ui, repo, split, &mut acts);
                    } else if repo.file_view.is_some() {
                        file_view::show(ui, repo, &mut acts);
                    } else {
                        history::show(ui, repo, columns, &self.avatars, &mut acts);
                    }
                });
        } else {
            self.welcome(ui, &mut acts);
        }

        dialogs::show(&ctx, &mut self.dialog, &mut acts);
        dialogs::credentials(&ctx, &mut self.prompts, &mut self.secret);
        palette::show(
            &ctx,
            &mut self.palette,
            self.repo.as_ref().map(|r| &r.snap),
            &self.settings.recent,
            self.found.as_deref(),
            &mut acts,
        );

        let had_dialog = self.dialog.is_some();
        for action in acts {
            self.apply(&ctx, action);
        }
        if !had_dialog && self.dialog.is_some() {
            ctx.memory_mut(|m| m.stop_text_input());
        }
    }
}
