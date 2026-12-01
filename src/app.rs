mod details;
mod dialogs;
mod diff_view;
mod file_view;
mod history;
mod icons;
mod palette;
mod sidebar;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};
use notify::Watcher;

use crate::ai;
use crate::askpass;
use crate::avatar::Avatars;
use crate::git::{self, CommitDetail, Diff, DiffTarget, Oid, RefKind, RepoState, Snapshot};
use crate::launch;
use crate::scan;
use crate::settings::{Ai, GraphColumns, Hidden, Settings, Theme, Trust};
use crate::update;
use crate::worker::{Msg, Worker};

const PAGE: usize = 2000;

#[derive(Clone, PartialEq, Eq)]
enum Selection {
    Wip,
    Commit(String),
}

enum Action {
    Git(Vec<String>),
    Patch(Vec<String>, String),
    Confirm(String, Vec<String>),
    Dialog(Dialog),
    Select(Selection),
    Jump(String),
    Diff(DiffTarget),
    CloseDiff,
    Commit,
    PrefillAmend,
    Push(String),
    LoadMore,
    Refresh,
    OpenFile(String),
    OpenRepo(PathBuf),
    PickRepo,
    InitRepo,
    CloseTab(usize),
    SwitchTab(usize),
    Clone(String, PathBuf),
    Terminal,
    OpenEditor,
    Trust(PathBuf, Vec<String>, bool),
    InstallGit,
    Download,
    SetUpdateCheck(bool),
    CheckGit,
    SetEditor(String),
    SetTerminal(String),
    SetFetch(u64),
    Palette,
    Theme(Theme),
    SetMarks(BTreeSet<Oid>),
    OpenSearch,
    Generate,
    SetSplit(bool),
    SetColumns(GraphColumns),
    Zoom(f32),
    Undo,
    SetGravatar(bool),
    Reword(String, String),
    PlanRebase(String),
    OpenSettings,
    TestAi(Ai),
    SaveAi(Ai),
    FileHistory(String),
    Blame(String, Option<String>),
    CloseFileView,
    SearchEdited,
    SearchStep(bool),
    Escape,
    ToggleLocal(String),
    ToggleRemote(String),
    ToggleTag(String),
    ToggleStash(String),
}

enum Dialog {
    Untrusted {
        path: PathBuf,
        risks: Vec<String>,
    },
    Settings {
        theme: Theme,
        ai: Ai,
        show_key: bool,
        gravatar: bool,
        editor: String,
        terminal: String,
        fetch_minutes: u64,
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
    Stash {
        message: String,
    },
    Rebase(git::RebasePlan),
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

fn git_action(args: &[&str]) -> Action {
    Action::Git(args.iter().map(|s| s.to_string()).collect())
}

fn confirm(text: impl Into<String>, args: &[&str]) -> Action {
    Action::Confirm(text.into(), args.iter().map(|s| s.to_string()).collect())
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

fn short(hash: &str) -> &str {
    hash.get(..7).unwrap_or(hash)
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

fn push_args(snap: &git::Snapshot, branch: &str) -> Result<Vec<String>, String> {
    let local = snap.refs.iter().find(|r| r.kind == RefKind::Local && r.name == branch);
    if let Some(upstream) = local.and_then(|r| r.upstream.as_deref()) {
        if snap.branch.as_deref() == Some(branch) {
            return Ok(vec!["push".into()]);
        }
        let remote = upstream.split('/').next().unwrap_or("origin");
        return Ok(vec!["push".into(), remote.into(), branch.into()]);
    }
    let remote = snap
        .remotes
        .iter()
        .find(|r| *r == "origin")
        .or(snap.remotes.first())
        .ok_or("This repository has no remote to push to.")?;
    Ok(vec!["push".into(), "-u".into(), remote.clone(), branch.into()])
}

impl GitMe {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let settings = Settings::load();
        apply_theme(&cc.egui_ctx, settings.theme);
        cc.egui_ctx.set_zoom_factor(settings.zoom);
        let worker = Worker::new(cc.egui_ctx.clone());
        let avatars = Avatars::new(worker.sender(), cc.egui_ctx.clone(), settings.author_pictures);
        let mut app = Self {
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

    fn tab_paths(&self) -> Vec<&PathBuf> {
        let mut paths: Vec<&PathBuf> = self.others.iter().map(|r| &r.path).collect();
        if let Some(repo) = &self.repo {
            paths.insert(self.active, &repo.path);
        }
        paths
    }

    fn save_tabs(&mut self) {
        self.settings.tabs = self.tab_paths().into_iter().cloned().collect();
        self.settings.last = self.repo.as_ref().map(|r| r.path.clone());
        self.settings.save();
    }

    fn show_title(&self, ctx: &egui::Context) {
        let title = self
            .repo
            .as_ref()
            .map_or("GitMe".into(), |r| format!("{} - GitMe", r.name));
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    fn switch_tab(&mut self, ctx: &egui::Context, index: usize) {
        if index == self.active || index > self.others.len() {
            return;
        }
        let Some(current) = self.repo.take() else { return };
        self.others.insert(self.active, current);
        let next = self.others.remove(index);
        let stale = next.dirty.swap(false, Ordering::Relaxed);
        self.repo = Some(next);
        self.active = index;
        self.show_title(ctx);
        self.save_tabs();
        if stale {
            self.refresh();
        }
    }

    fn close_tab(&mut self, ctx: &egui::Context, index: usize) {
        if index == self.active {
            self.repo = None;
            if !self.others.is_empty() {
                self.active = index.min(self.others.len() - 1);
                self.repo = Some(self.others.remove(self.active));
                self.refresh();
            }
        } else if index < self.active {
            self.others.remove(index);
            self.active -= 1;
        } else if index <= self.others.len() {
            self.others.remove(index - 1);
        }
        self.show_title(ctx);
        self.save_tabs();
    }

    fn tab_mut<'a>(repo: &'a mut Option<Repo>, others: &'a mut [Repo], path: &Path) -> Option<&'a mut Repo> {
        match repo {
            Some(repo) if repo.path == path => Some(repo),
            _ => others.iter_mut().find(|r| r.path == path),
        }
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
                None => git::run(&path, &args),
            };
            Msg::Done(path, result.map(|_| ()))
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

    fn receive(&mut self, ctx: &egui::Context) {
        let mut reload = None;
        while let Some(msg) = self.worker.try_recv() {
            match msg {
                Msg::Snapshot(path, generation, result) => {
                    let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) else {
                        continue;
                    };
                    if generation != repo.generation {
                        continue;
                    }
                    repo.loading = false;
                    repo.loaded_at = Instant::now();
                    match result {
                        Ok(snap) => repo.set_snapshot(*snap),
                        Err(e) => self.error = Some(e),
                    }
                    if std::mem::take(&mut repo.reload_diff) {
                        let status = &repo.snap.status;
                        let same = |list: &[git::FileChange], path: &str| list.iter().find(|f| f.path == path).cloned();
                        reload = match repo.diff.as_ref().map(|(t, _)| t) {
                            Some(DiffTarget::Unstaged(f)) => same(&status.unstaged, &f.path).map(DiffTarget::Unstaged),
                            Some(DiffTarget::Staged(f)) => same(&status.staged, &f.path).map(DiffTarget::Staged),
                            _ => None,
                        };
                        if reload.is_none() {
                            repo.diff = None;
                        }
                    }
                }
                Msg::Status(path, generation, result) => {
                    let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) else {
                        continue;
                    };
                    if generation != repo.generation {
                        continue;
                    }
                    repo.loading = false;
                    repo.loaded_at = Instant::now();
                    match result {
                        Ok(fresh) if fresh.head != repo.snap.head || fresh.branch != repo.snap.branch => {
                            Self::load(&self.worker, repo);
                        }
                        Ok(fresh) => {
                            repo.snap.status = fresh.status;
                            repo.snap.state = fresh.state;
                            repo.snap.progress = fresh.progress;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Msg::Detail(path, hash, result) => {
                    let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) else {
                        continue;
                    };
                    if repo.selection != Selection::Commit(hash) {
                        continue;
                    }
                    match result {
                        Ok(detail) => repo.detail = Some(detail),
                        Err(e) => self.error = Some(e),
                    }
                }
                Msg::Diff(path, target, result) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path)
                        && let Some((open, diff)) = &mut repo.diff
                        && *open == target
                    {
                        *diff = Some(result);
                    }
                }
                Msg::Done(path, result) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) {
                        repo.busy = None;
                        let committed = std::mem::take(&mut repo.committing);
                        if committed && result.is_ok() {
                            repo.message.clear();
                            repo.amend = false;
                        }
                        repo.reload_diff =
                            matches!(repo.diff, Some((DiffTarget::Staged(_) | DiffTarget::Unstaged(_), _)));
                    }
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) {
                        let paused = git::repo_state(&repo.git_dir) != RepoState::Clean;
                        if let Err(e) = result
                            && !paused
                        {
                            let cancelled = e.contains("unable to read askpass response");
                            self.error = Some(if cancelled { "Sign-in cancelled.".into() } else { e });
                        }
                        Self::load(&self.worker, repo);
                        if let Some((args, input)) = repo.queue.pop_front() {
                            Self::run_git(&self.worker, repo, args, input);
                        }
                    }
                }
                Msg::Cloned(result) => {
                    self.cloning = None;
                    match result {
                        Ok(path) => self.open(ctx, path),
                        Err(e) => self.error = Some(e),
                    }
                }
                Msg::Latest(found) => {
                    self.checking = false;
                    self.settings.update_checked = now();
                    if let Some(version) = found {
                        self.settings.latest = version;
                    }
                    self.settings.save();
                }
                Msg::Fetched(path) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) {
                        repo.fetching = false;
                    }
                }
                Msg::Scanned(found) => {
                    self.scanning = false;
                    self.found = Some(found);
                }
                Msg::Askpass(request) => self.prompts.push_back(request),
                Msg::AiTest(result) => {
                    if let Some(Dialog::Settings { test, models, ai, .. }) = &mut self.dialog {
                        *test = Some(result.map(|(message, found)| {
                            if ai.model.trim().is_empty()
                                && let Some(first) = found.first()
                            {
                                ai.model = first.clone();
                            }
                            *models = found;
                            message
                        }));
                    }
                }
                Msg::Avatar(email, image) => self.avatars.loaded(ctx, email, image),
                Msg::Progress(path, line) => {
                    let busy = match path {
                        Some(path) => {
                            Self::tab_mut(&mut self.repo, &mut self.others, &path).and_then(|r| r.busy.as_mut())
                        }
                        None => self.cloning.as_mut(),
                    };
                    if let Some(busy) = busy {
                        busy.transfer = Some(line);
                    }
                }
                Msg::RebasePlan(path, result) => {
                    if self.repo.as_ref().is_some_and(|r| r.path == path) {
                        match result {
                            Ok(plan) => self.dialog = Some(Dialog::Rebase(plan)),
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                Msg::Reworded(path, result) => {
                    let active = self.repo.as_ref().is_some_and(|r| r.path == path);
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) {
                        repo.busy = None;
                        Self::load(&self.worker, repo);
                        match result {
                            Ok(new) => {
                                repo.editing = None;
                                if active {
                                    self.select(Selection::Commit(new));
                                }
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                Msg::Generated(path, result) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) {
                        repo.generating = false;
                        match result {
                            Ok(message) => repo.message = message,
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                Msg::FileHistory(path, file, result) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path)
                        && let Some(FileView::History { path, commits }) = &mut repo.file_view
                        && *path == file
                    {
                        *commits = Some(result);
                    }
                }
                Msg::Blame(path, file, result) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path)
                        && let Some(FileView::Blame { path, lines, .. }) = &mut repo.file_view
                        && *path == file
                    {
                        *lines = Some(result);
                    }
                }
                Msg::DeepSearch(path, query, hits) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path)
                        && let Some(search) = &mut repo.search
                        && search.query.trim() == query
                    {
                        search.deep = hits;
                        repo.find();
                    }
                }
                Msg::More(path, generation, result) => {
                    let active = self.repo.as_ref().is_some_and(|r| r.path == path);
                    let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) else {
                        continue;
                    };
                    repo.loading_more = false;
                    if generation != repo.generation {
                        continue;
                    }
                    match result {
                        Ok((commits, history)) => {
                            let before = repo.search.as_ref().map_or(0, |s| s.matches.len());
                            let snap = &mut repo.snap;
                            snap.layout.extend(&commits, &mut snap.graph);
                            snap.commits.extend(commits);
                            snap.history = history;
                            repo.limit = snap.history.loaded;
                            repo.find();
                            let more = repo.snap.history.more;
                            if let Some(search) = &mut repo.search
                                && search.seeking
                            {
                                if search.matches.len() > before {
                                    search.seeking = false;
                                    search.current = (before > 0).then(|| before - 1);
                                    if active {
                                        self.apply(ctx, Action::SearchStep(true));
                                    }
                                } else if more && active {
                                    self.apply(ctx, Action::LoadMore);
                                } else {
                                    search.seeking = false;
                                }
                            }
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
        if let Some(target) = reload {
            self.apply(ctx, Action::Diff(target));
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
        let Some(repo) = &self.repo else { return };
        if repo.loading || repo.busy.is_some() {
            return;
        }
        let fresh = repo.loaded_at.elapsed() < Duration::from_secs(2);
        if repo.dirty.swap(false, Ordering::Relaxed) {
            repo.index_dirty.store(false, Ordering::Relaxed);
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

    fn shortcuts(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        let command = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        ctx.input_mut(|i| {
            if i.consume_shortcut(&command(Key::P)) {
                acts.push(Action::Palette);
            }
            if i.consume_shortcut(&command(Key::T)) {
                acts.push(Action::Terminal);
            }
            if i.consume_shortcut(&command(Key::O)) {
                acts.push(Action::OpenEditor);
            }
            if i.consume_shortcut(&command(Key::F)) {
                acts.push(Action::OpenSearch);
            }
            if i.consume_shortcut(&command(Key::W)) && self.repo.is_some() {
                acts.push(Action::CloseTab(self.active));
            }
            let tabs = self.others.len() + usize::from(self.repo.is_some());
            if tabs > 1 {
                if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab)) {
                    acts.push(Action::SwitchTab((self.active + tabs - 1) % tabs));
                } else if i.consume_shortcut(&command(Key::Tab)) {
                    acts.push(Action::SwitchTab((self.active + 1) % tabs));
                }
            }
            if i.consume_key(Modifiers::NONE, Key::F5) || i.consume_shortcut(&command(Key::R)) {
                acts.push(Action::Refresh);
            }
        });
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && ctx.input_mut(|i| i.consume_shortcut(&command(Key::Z))) {
            acts.push(Action::Undo);
        }
        let modal_open = self.dialog.is_some() || self.palette.is_some() || !self.prompts.is_empty();
        if !modal_open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            acts.push(Action::Escape);
        }
    }

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Git(args) => self.git(args, None),
            Action::Patch(args, patch) => self.git(args, Some(patch)),
            Action::Confirm(text, args) => {
                self.dialog = Some(Dialog::Confirm {
                    text,
                    args,
                    input: None,
                })
            }
            Action::Dialog(dialog) => self.dialog = Some(dialog),
            Action::Select(selection) => {
                if let Some(repo) = &mut self.repo {
                    repo.marked.clear();
                }
                self.select(selection);
            }
            Action::SetMarks(marks) => {
                if let Some(repo) = &mut self.repo {
                    repo.marked = marks;
                }
            }
            Action::Jump(hash) => {
                if let Some(repo) = &mut self.repo
                    && let Some(i) = repo.snap.commits.iter().position(|c| c.hash == hash)
                {
                    repo.scroll_to = Some((i + repo.wip_rows(), true));
                }
                self.select(Selection::Commit(hash));
            }
            Action::Diff(target) => {
                let Some(repo) = &mut self.repo else { return };
                let same_file = repo
                    .diff
                    .as_ref()
                    .is_some_and(|(open, _)| open.file().path == target.file().path);
                let shown = repo.diff.take().filter(|_| same_file).and_then(|(_, diff)| diff);
                repo.diff = Some((target.clone(), shown));
                repo.picked.clear();
                repo.anchor = None;
                let path = repo.path.clone();
                self.worker.spawn(move || {
                    let diff = git::diff(&path, &target);
                    Msg::Diff(path, target, diff)
                });
            }
            Action::CloseDiff => {
                if let Some(repo) = &mut self.repo {
                    repo.diff = None;
                }
            }
            Action::Escape => {
                if let Some(repo) = &mut self.repo {
                    if repo.diff.is_some() {
                        repo.diff = None;
                    } else if repo.file_view.is_some() {
                        repo.file_view = None;
                    } else {
                        repo.search = None;
                    }
                }
            }
            Action::FileHistory(file) => {
                let Some(repo) = &mut self.repo else { return };
                repo.diff = None;
                repo.file_view = Some(FileView::History {
                    path: file.clone(),
                    commits: None,
                });
                let path = repo.path.clone();
                self.worker.spawn(move || {
                    let commits = git::file_history(&path, &file);
                    Msg::FileHistory(path, file, commits)
                });
            }
            Action::Blame(file, rev) => {
                let Some(repo) = &mut self.repo else { return };
                repo.diff = None;
                repo.file_view = Some(FileView::Blame {
                    path: file.clone(),
                    rev: rev.clone(),
                    lines: None,
                });
                let path = repo.path.clone();
                self.worker.spawn(move || {
                    let lines = git::blame(&path, rev.as_deref(), &file);
                    Msg::Blame(path, file, lines)
                });
            }
            Action::CloseFileView => {
                if let Some(repo) = &mut self.repo {
                    repo.file_view = None;
                }
            }
            Action::Generate => {
                let Some(repo) = &mut self.repo else { return };
                if repo.generating || !self.settings.ai.configured() {
                    return;
                }
                repo.generating = true;
                let (path, settings) = (repo.path.clone(), self.settings.ai.clone());
                self.worker.spawn(move || {
                    let message = ai::commit_message(&path, &settings);
                    Msg::Generated(path, message)
                });
            }
            Action::Reword(hash, message) => {
                let Some(repo) = &mut self.repo else { return };
                if repo.busy.is_some() {
                    return;
                }
                repo.busy = Some(Busy::new("Editing commit message".into()));
                let path = repo.path.clone();
                self.worker.spawn(move || {
                    let result = git::reword(&path, &hash, &message);
                    Msg::Reworded(path, result)
                });
            }
            Action::PlanRebase(base) => {
                let Some(repo) = &self.repo else { return };
                let path = repo.path.clone();
                self.worker.spawn(move || {
                    let plan = git::rebase_plan(&path, &base);
                    Msg::RebasePlan(path, plan)
                });
            }
            Action::SetGravatar(on) => {
                self.settings.author_pictures = on;
                self.avatars.enabled = on;
                self.settings.save();
            }
            Action::Zoom(zoom) => ctx.set_zoom_factor(zoom),
            Action::SetColumns(columns) => {
                self.settings.columns = columns;
                self.settings.save();
            }
            Action::SetSplit(split) => {
                self.settings.split_diff = split;
                self.settings.save();
            }
            Action::Undo => {
                let Some(repo) = &self.repo else { return };
                let Some(undo) = repo.snap.undo.as_ref().filter(|u| u.blocked.is_none()) else {
                    return;
                };
                let keeps = if undo.args[1] == "--soft" {
                    "Your changes from that commit stay staged."
                } else {
                    "Uncommitted changes are kept; git refuses if they would be overwritten."
                };
                self.dialog = Some(Dialog::Confirm {
                    text: format!("Undo \"{}\"? {keeps}", undo.what),
                    args: undo.args.clone(),
                    input: None,
                });
            }
            Action::OpenSettings => {
                self.dialog = Some(Dialog::Settings {
                    theme: self.settings.theme,
                    ai: self.settings.ai.clone(),
                    show_key: false,
                    gravatar: self.settings.author_pictures,
                    editor: self.settings.editor.clone(),
                    terminal: self.settings.terminal.clone(),
                    fetch_minutes: self.settings.fetch_minutes,
                    check_updates: self.settings.check_updates,
                    columns: self.settings.columns,
                    test: None,
                    models: Vec::new(),
                });
            }
            Action::TestAi(settings) => {
                self.worker.spawn(move || Msg::AiTest(ai::test(&settings)));
            }
            Action::SaveAi(settings) => {
                if self.settings.ai != settings {
                    self.settings.ai = settings;
                    self.settings.save();
                }
            }
            Action::OpenSearch => {
                if let Some(repo) = &mut self.repo {
                    repo.diff = None;
                    let search = repo.search.get_or_insert_with(|| Search {
                        query: String::new(),
                        deep: HashSet::new(),
                        matches: Vec::new(),
                        total: 0,
                        current: None,
                        focus: false,
                        typed: None,
                        seeking: false,
                    });
                    search.focus = true;
                }
            }
            Action::SearchEdited => {
                let Some(repo) = &mut self.repo else { return };
                let Some(search) = &mut repo.search else { return };
                search.deep.clear();
                search.seeking = false;
                search.typed = Some(Instant::now());
                ctx.request_repaint_after(Duration::from_millis(450));
                repo.find();
                self.apply(ctx, Action::SearchStep(true));
            }
            Action::SearchStep(forward) => {
                let Some(repo) = &mut self.repo else { return };
                let more = repo.snap.history.more;
                let Some(search) = &mut repo.search else { return };
                let n = search.matches.len();
                let at_end = search.current.is_none_or(|c| c + 1 >= n);
                if forward && at_end && search.total > n && more {
                    search.seeking = true;
                    self.apply(ctx, Action::LoadMore);
                    return;
                }
                if n == 0 {
                    return;
                }
                let next = match search.current {
                    Some(c) if forward => (c + 1) % n,
                    Some(c) => (c + n - 1) % n,
                    None => 0,
                };
                search.current = Some(next);
                let index = search.matches[next];
                repo.scroll_to = Some((index + repo.wip_rows(), true));
                let hash = repo.snap.commits[index].hash.to_string();
                repo.marked.clear();
                self.select(Selection::Commit(hash));
            }
            Action::Commit => {
                let Some(repo) = &mut self.repo else { return };
                let mut args = vec!["commit".to_string()];
                if repo.amend {
                    args.push("--amend".into());
                }
                args.push("-m".into());
                args.push(repo.message.trim().to_string());
                repo.committing = true;
                self.git(args, None);
            }
            Action::PrefillAmend => {
                let Some(repo) = &mut self.repo else { return };
                if let Ok(message) = git::run(&repo.path, &["log", "-1", "--format=%B"]) {
                    repo.message = message.trim_end().to_string();
                }
            }
            Action::Push(branch) => {
                let Some(repo) = &self.repo else { return };
                match push_args(&repo.snap, &branch) {
                    Ok(args) => self.git(args, None),
                    Err(e) => self.error = Some(e),
                }
            }
            Action::LoadMore => {
                let Some(repo) = &mut self.repo else { return };
                if repo.loading_more || !repo.snap.history.more {
                    return;
                }
                repo.loading_more = true;
                let (path, generation, mut history) = (repo.path.clone(), repo.generation, repo.snap.history.clone());
                self.worker.spawn(move || {
                    let page = history.page(&path, PAGE).map(|commits| (commits, history));
                    Msg::More(path, generation, page)
                });
            }
            Action::Refresh => self.refresh(),
            Action::OpenFile(file) => {
                let Some(repo) = &self.repo else { return };
                if let Err(e) = launch::editor(&self.settings.editor, &repo.path.join(file)) {
                    self.error = Some(e);
                }
            }
            Action::OpenRepo(path) => self.open(ctx, path),
            Action::PickRepo => {
                if let Some(path) = rfd::FileDialog::new().set_title("Open repository").pick_folder() {
                    self.open(ctx, path);
                }
            }
            Action::InitRepo => {
                let Some(path) = rfd::FileDialog::new().set_title("New repository").pick_folder() else {
                    return;
                };
                match git::run(&path, &["init"]) {
                    Ok(_) => self.open(ctx, path),
                    Err(e) => self.error = Some(e),
                }
            }
            Action::CloseTab(index) => self.close_tab(ctx, index),
            Action::SwitchTab(index) => self.switch_tab(ctx, index),
            Action::Clone(url, dest) => {
                if self.cloning.is_some() {
                    return;
                }
                self.cloning = Some(Busy::new(format!("Cloning {url}")));
                let report = self.worker.reporter(None);
                self.worker.spawn(move || {
                    let parent = dest.parent().map(Path::to_path_buf).unwrap_or_default();
                    let result = git::run_with_progress(
                        &parent,
                        &[
                            "clone".as_ref(),
                            "--progress".as_ref(),
                            "--".as_ref(),
                            url.as_ref(),
                            dest.as_os_str(),
                        ],
                        &report,
                    );
                    Msg::Cloned(result.map(|_| dest))
                });
            }
            Action::Terminal => {
                if let Some(repo) = &self.repo
                    && let Err(e) = launch::terminal(&self.settings.terminal, &repo.path)
                {
                    self.error = Some(e);
                }
            }
            Action::SetFetch(minutes) => {
                self.settings.fetch_minutes = minutes;
                self.settings.save();
            }
            Action::SetTerminal(terminal) => {
                let terminal = terminal.trim().to_string();
                if terminal != self.settings.terminal {
                    self.settings.terminal = terminal;
                    self.settings.save();
                }
            }
            Action::SetEditor(editor) => {
                let editor = editor.trim().to_string();
                if !editor.is_empty() && editor != self.settings.editor {
                    self.settings.editor = editor;
                    self.settings.save();
                }
            }
            Action::Download => {
                if let Err(e) = launch::open_file(Path::new(update::PAGE)) {
                    self.error = Some(e);
                }
            }
            Action::SetUpdateCheck(on) => {
                self.settings.check_updates = on;
                self.settings.save();
            }
            Action::InstallGit => {
                if let Err(e) = launch::install_git() {
                    self.error = Some(e);
                }
            }
            Action::CheckGit => self.git_version = git::version(),
            Action::Trust(path, risks, safe) => {
                self.settings.trust.insert(path.clone(), Trust { risks, safe });
                self.settings.save();
                self.open(ctx, path);
            }
            Action::OpenEditor => {
                if let Some(repo) = &self.repo
                    && let Err(e) = launch::editor(&self.settings.editor, &repo.path)
                {
                    self.error = Some(e);
                }
            }
            Action::Palette => {
                self.palette = Some(Palette {
                    query: String::new(),
                    selected: 0,
                });
                if self.found.is_none() && !self.scanning {
                    self.scanning = true;
                    self.worker.spawn(|| Msg::Scanned(scan::find_repos()));
                }
            }
            Action::Theme(theme) => {
                self.settings.theme = theme;
                self.settings.save();
                apply_theme(ctx, theme);
            }
            Action::ToggleLocal(name) => self.toggle_hidden(|h| &mut h.local, name),
            Action::ToggleRemote(name) => self.toggle_hidden(|h| &mut h.remote, name),
            Action::ToggleTag(name) => self.toggle_hidden(|h| &mut h.tags, name),
            Action::ToggleStash(hash) => self.toggle_hidden(|h| &mut h.stashes, hash),
        }
    }

    fn toggle_hidden(&mut self, list: impl Fn(&mut Hidden) -> &mut Vec<String>, name: String) {
        let Some(repo) = &mut self.repo else { return };
        let names = list(&mut repo.hidden);
        if let Some(i) = names.iter().position(|n| *n == name) {
            names.remove(i);
        } else {
            names.push(name);
        }
        if repo.hidden.is_empty() {
            self.settings.hidden.remove(&repo.path);
        } else {
            self.settings.hidden.insert(repo.path.clone(), repo.hidden.clone());
        }
        self.settings.save();
        self.refresh();
    }

    fn tab_bar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let paths = self.tab_paths();
        let bar = ui.visuals().extreme_bg_color;
        egui::Panel::top("tabs")
            .frame(egui::Frame::new().fill(bar).inner_margin(egui::Margin {
                left: 6,
                right: 6,
                top: 5,
                bottom: 0,
            }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, path) in paths.iter().enumerate() {
                        let name = path
                            .file_name()
                            .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
                        let active = i == self.active;
                        let visuals = ui.visuals();
                        let color = if active {
                            visuals.strong_text_color()
                        } else {
                            visuals.weak_text_color()
                        };
                        let galley = ui
                            .painter()
                            .layout_no_wrap(name, egui::FontId::proportional(13.0), color);
                        let size = egui::vec2((galley.size().x + 44.0).min(220.0), 28.0);
                        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                        let hovered = ui.rect_contains_pointer(rect);
                        let painter = ui.painter_at(rect);
                        let fill = if active {
                            ui.visuals().panel_fill
                        } else if hovered {
                            ui.visuals().widgets.hovered.weak_bg_fill
                        } else {
                            bar
                        };
                        painter.rect_filled(
                            rect,
                            egui::CornerRadius {
                                nw: 6,
                                ne: 6,
                                sw: 0,
                                se: 0,
                            },
                            fill,
                        );
                        if active {
                            let line = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 2.0));
                            painter.rect_filled(line, 1.0, egui::Color32::from_rgb(94, 174, 255));
                        }
                        let text_clip =
                            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - 26.0, rect.bottom()));
                        painter.with_clip_rect(text_clip).galley(
                            egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0),
                            galley,
                            color,
                        );
                        let close = egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 14.0, rect.center().y),
                            egui::vec2(18.0, 18.0),
                        );
                        let close_resp = ui.interact(close, resp.id.with("close"), egui::Sense::click());
                        if active || hovered {
                            if close_resp.hovered() {
                                painter.rect_filled(close, 4.0, ui.visuals().widgets.hovered.bg_fill);
                            }
                            let c = close.center();
                            let stroke = egui::Stroke::new(1.4, color);
                            painter.line_segment([c + egui::vec2(-3.5, -3.5), c + egui::vec2(3.5, 3.5)], stroke);
                            painter.line_segment([c + egui::vec2(-3.5, 3.5), c + egui::vec2(3.5, -3.5)], stroke);
                        }
                        if close_resp.clicked() || resp.middle_clicked() {
                            acts.push(Action::CloseTab(i));
                        } else if resp.clicked() {
                            acts.push(Action::SwitchTab(i));
                        }
                        resp.on_hover_text(tilde(path));
                    }
                    let add = ui.add_sized([28.0, 28.0], egui::Button::new("+").frame(false));
                    if hint(
                        add,
                        "New tab  (Ctrl+P)",
                        "Find and open another repository in a new tab.",
                        None,
                    )
                    .clicked()
                    {
                        acts.push(Action::Palette);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        self.repo_menu(ui, acts);
                    });
                });
            });
    }

    fn toolbar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if self.repo.is_none() {
            return;
        }
        egui::Panel::top("toolbar")
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(8, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let Some(repo) = &self.repo else { return };
                    let snap = &repo.snap;
                    let idle = repo.busy.is_none();
                    let upstream = snap.branch.as_ref().and_then(|b| {
                        snap.refs.iter().find(|r| r.kind == RefKind::Local && &r.name == b)
                    });
                    match &snap.branch {
                        Some(branch) => {
                            let resp = ui.label(RichText::new(branch).strong());
                            let (ahead, behind) = upstream.map_or((0, 0), |r| sidebar::ahead_behind(&r.track));
                            sidebar::track(ui, ahead, behind);
                            let text = match upstream.and_then(|r| r.upstream.as_deref()) {
                                Some(up) => format!(
                                    "Tracking {up}\n{ahead} commit(s) to push, {behind} commit(s) to pull"
                                ),
                                None => "This branch has no upstream yet. Push it to publish it.".into(),
                            };
                            hint(resp, "Current branch", &text, None);
                        }
                        None => {
                            let resp = ui.label(RichText::new("detached HEAD").italics());
                            hint(resp, "Not on a branch", "Create a branch here to keep new commits.", None);
                        }
                    }
                    ui.separator();
                    let branch = snap.branch.as_deref().unwrap_or("HEAD");
                    ui.add_enabled_ui(idle, |ui| {
                        let fetch = hint(
                            ui.button("Fetch"),
                            "Fetch",
                            "Download new commits, branches and tags from every remote.\nYour files and branches are not changed.",
                            Some("git fetch --all --prune"),
                        );
                        if fetch.clicked() {
                            acts.push(git_action(&["fetch", "--all", "--prune"]));
                        }
                        let pull = hint(
                            ui.button("Pull"),
                            "Pull",
                            &format!("Fetch the upstream of {branch} and merge its new commits into your working copy."),
                            Some("git pull"),
                        );
                        if pull.clicked() {
                            acts.push(git_action(&["pull"]));
                        }
                        let push_text = match upstream.and_then(|r| r.upstream.as_deref()) {
                            Some(up) => format!("Upload your commits on {branch} to {up}."),
                            None => format!("Publish {branch} to the remote and set it as the upstream."),
                        };
                        let push = hint(
                            ui.add_enabled(snap.branch.is_some(), egui::Button::new("Push")),
                            "Push",
                            &push_text,
                            Some("git push"),
                        )
                        .on_disabled_hover_text("Check out a branch to push.");
                        if push.clicked()
                            && let Some(branch) = &snap.branch
                        {
                            acts.push(Action::Push(branch.clone()));
                        }
                        ui.separator();
                        let new_branch = hint(
                            ui.button("Branch"),
                            "New branch",
                            "Create a branch from the current commit and check it out.",
                            Some("git switch -c <name>"),
                        );
                        if new_branch.clicked() {
                            acts.push(Action::Dialog(Dialog::Branch {
                                at: "HEAD".into(),
                                name: String::new(),
                                checkout: true,
                            }));
                        }
                        let stash = hint(
                            ui.button("Stash"),
                            "Stash",
                            "Save all uncommitted changes, including new files, and clean the working tree.\nBring them back later with Pop.",
                            Some("git stash push --include-untracked"),
                        );
                        if stash.clicked() {
                            acts.push(Action::Dialog(Dialog::Stash { message: String::new() }));
                        }
                        let pop = hint(
                            ui.add_enabled(!snap.stashes.is_empty(), egui::Button::new("Pop")),
                            "Pop",
                            "Restore the most recent stash and remove it from the stash list.",
                            Some("git stash pop"),
                        )
                        .on_disabled_hover_text("There are no stashes to restore.");
                        if pop.clicked() {
                            acts.push(git_action(&["stash", "pop"]));
                        }
                        ui.separator();
                        let undo = snap.undo.as_ref();
                        let ready = undo.is_some_and(|u| u.blocked.is_none());
                        let text = match undo {
                            Some(u) => format!("Undo the last change on this branch: {}", u.what),
                            None => "Nothing to undo on this branch.".to_string(),
                        };
                        let button = hint(
                            ui.add_enabled(ready, egui::Button::new("Undo")),
                            "Undo  (Ctrl+Z)",
                            &text,
                            undo.map(|u| u.args.join(" ")).as_deref().map(|a| format!("git {a}")).as_deref(),
                        )
                        .on_disabled_hover_text(undo.and_then(|u| u.blocked.clone()).unwrap_or(text.clone()));
                        if button.clicked() {
                            acts.push(Action::Undo);
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if repo.busy.is_some() || repo.loading {
                            ui.spinner();
                        }
                    });
                });
            });
    }

    fn repo_menu(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let small = |text: &str| egui::Button::new(RichText::new(text).size(12.5));
        if hint(
            ui.add(small("Settings")),
            "Settings",
            "Theme, AI commit messages and keyboard shortcuts.",
            None,
        )
        .clicked()
        {
            acts.push(Action::OpenSettings);
        }
        ui.separator();
        if hint(
            ui.add(small("New")),
            "New repository",
            "Create an empty Git repository in a folder.",
            Some("git init"),
        )
        .clicked()
        {
            acts.push(Action::InitRepo);
        }
        if hint(
            ui.add(small("Clone")),
            "Clone repository",
            "Download a repository from a URL.",
            Some("git clone"),
        )
        .clicked()
        {
            acts.push(Action::Dialog(Dialog::Clone {
                url: String::new(),
                parent: String::new(),
            }));
        }
        if hint(
            ui.add(small("Open")),
            "Open repository",
            "Pick a folder to open in a new tab. Ctrl+P finds repositories for you.",
            None,
        )
        .clicked()
        {
            acts.push(Action::PickRepo);
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if let Some(repo) = &self.repo {
                    ui.weak(tilde(&repo.path));
                    let more = if repo.snap.history.more { "+" } else { "" };
                    ui.weak(format!("{}{more} commits", repo.snap.commits.len()));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(self.git_version.as_deref().unwrap_or("git not found"));
                    ui.weak("·");
                    if let Some(latest) = self.update() {
                        let link = ui.link(format!("Update to {latest}"));
                        if link.on_hover_text(update::PAGE).clicked() {
                            acts.push(Action::Download);
                        }
                    }
                    ui.weak(concat!("GitMe ", env!("CARGO_PKG_VERSION")));
                });
            });
        });
    }

    fn update(&self) -> Option<&str> {
        let latest = self.settings.latest.as_str();
        (self.settings.check_updates && update::newer(latest, env!("CARGO_PKG_VERSION"))).then_some(latest)
    }

    fn error_bar(&mut self, ui: &mut egui::Ui) {
        let Some(error) = &self.error else { return };
        let mut dismiss = false;
        let fill = if ui.visuals().dark_mode {
            egui::Color32::from_rgb(90, 30, 30)
        } else {
            egui::Color32::from_rgb(255, 225, 225)
        };
        egui::Panel::bottom("error")
            .frame(egui::Frame::new().fill(fill).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Dismiss").clicked() {
                        dismiss = true;
                    }
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(error).monospace()).selectable(true));
                    });
                });
            });
        if dismiss {
            self.error = None;
        }
    }

    fn busy_banner(&mut self, ui: &mut egui::Ui) {
        let busy = if let Some(Repo {
            busy: Some(busy),
            git_dir,
            ..
        }) = &mut self.repo
        {
            if busy.polled.elapsed() > Duration::from_millis(250) {
                busy.polled = Instant::now();
                busy.progress = git::progress(git_dir);
            }
            &*busy
        } else if let Some(busy) = &self.cloning {
            busy
        } else {
            return;
        };
        if busy.since.elapsed() < Duration::from_millis(300) {
            return;
        }
        let (label, progress) = (&busy.label, busy.progress.as_ref());
        egui::Panel::top("busy")
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    if let Some(line) = &busy.transfer {
                        ui.label(RichText::new(label.as_str()).strong());
                        if let Some(done) = git::percent(line) {
                            ui.add(egui::ProgressBar::new(done).desired_width(200.0));
                        }
                        ui.weak(line.strip_prefix("remote: ").unwrap_or(line));
                        return;
                    }
                    match progress.and_then(|p| p.step) {
                        Some((done, total)) => {
                            ui.label(RichText::new(format!("Rebasing commit {done} of {total}")).strong());
                            ui.add(egui::ProgressBar::new(done as f32 / total.max(1) as f32).desired_width(240.0));
                        }
                        None => match progress.and_then(|p| p.left) {
                            Some(left) => {
                                ui.label(RichText::new(format!("Applying commits, {left} left")).strong());
                            }
                            None => {
                                ui.label(RichText::new(label.as_str()).strong());
                            }
                        },
                    }
                    ui.weak("Working… you can keep browsing, actions are paused until it finishes.");
                });
            });
    }

    fn state_banner(ui: &mut egui::Ui, snap: &Snapshot, acts: &mut Vec<Action>) {
        let (what, cont, skip, abort): (&str, &[&str], &[&str], &[&str]) = match snap.state {
            RepoState::Clean => return,
            RepoState::Merging => ("Merge", &["commit", "--no-edit"], &[], &["merge", "--abort"]),
            RepoState::Rebasing => (
                "Rebase",
                &["rebase", "--continue"],
                &["rebase", "--skip"],
                &["rebase", "--abort"],
            ),
            RepoState::CherryPicking => (
                "Cherry-pick",
                &["cherry-pick", "--continue"],
                &["cherry-pick", "--skip"],
                &["cherry-pick", "--abort"],
            ),
            RepoState::Reverting => (
                "Revert",
                &["revert", "--continue"],
                &["revert", "--skip"],
                &["revert", "--abort"],
            ),
        };
        let progress = snap.progress.as_ref();
        let mut title = format!("{what} paused");
        if let Some((done, total)) = progress.and_then(|p| p.step) {
            title += &format!(" at commit {done} of {total}");
        }
        if let Some(hash) = progress.and_then(|p| p.stopped_at.as_deref()) {
            title += &format!(" ({hash})");
        }
        if let Some(more) = progress.and_then(|p| p.left).filter(|&left| left > 1) {
            title += &format!(", {} more after this", more - 1);
        }
        let conflicts = snap.status.unstaged.iter().filter(|f| f.code == 'U').count();
        let next = if conflicts > 0 {
            format!(
                "{conflicts} conflicted file{}: open each one, pick ours or theirs or edit it, then mark it resolved.",
                if conflicts == 1 { "" } else { "s" }
            )
        } else {
            "No conflicts left. Stage your changes and continue.".to_string()
        };
        let fill = if ui.visuals().dark_mode {
            egui::Color32::from_rgb(80, 62, 20)
        } else {
            egui::Color32::from_rgb(255, 240, 200)
        };
        egui::Panel::top("state")
            .frame(egui::Frame::new().fill(fill).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong());
                    ui.label(next);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let abort_text = format!("Abort the {} and go back to where you started?", what.to_lowercase());
                        if hint(
                            ui.button("Abort"),
                            "Abort",
                            "Undo everything done so far and return to the state before you started.",
                            Some(&abort.join(" ")),
                        )
                        .clicked()
                        {
                            acts.push(confirm(abort_text, abort));
                        }
                        if !skip.is_empty()
                            && hint(
                                ui.button("Skip commit"),
                                "Skip commit",
                                "Drop this commit and carry on with the next one.",
                                Some(&skip.join(" ")),
                            )
                            .clicked()
                        {
                            acts.push(confirm("Skip this commit? Its changes will not be applied.", skip));
                        }
                        let ready = conflicts == 0;
                        let resp = ui.add_enabled(ready, egui::Button::new("Continue"));
                        if hint(
                            resp,
                            "Continue",
                            "Commit the resolved changes and carry on.",
                            Some(&cont.join(" ")),
                        )
                        .on_disabled_hover_text("Resolve and mark every conflicted file first.")
                        .clicked()
                        {
                            acts.push(git_action(cont));
                        }
                    });
                });
            });
    }

    fn welcome(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.12);
                ui.label(RichText::new("GitMe").size(32.0).strong());
                ui.weak("Free, open source Git client");
                ui.add_space(8.0);
                if self.git_version.is_none() {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        "GitMe needs Git, and it isn't installed yet.",
                    );
                    ui.add_space(6.0);
                    let how = if cfg!(target_os = "macos") {
                        "Install Git opens Apple's installer for the Command Line Tools, which include Git. Click \
                         Install there; GitMe picks Git up as soon as you come back."
                    } else if cfg!(windows) {
                        "Install Git opens the Git for Windows download page. Run the installer, then come back."
                    } else {
                        "Install it with your package manager, for example sudo apt install git, sudo dnf install \
                         git or sudo pacman -S git, then come back."
                    };
                    ui.label(how);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 210.0).max(0.0) / 2.0);
                        if ui.button("Install Git").clicked() {
                            acts.push(Action::InstallGit);
                        }
                        if ui.button("Check again").clicked() {
                            acts.push(Action::CheckGit);
                        }
                    });
                }
                ui.add_space(16.0);
                let size = egui::vec2(220.0, 30.0);
                if ui.add_sized(size, egui::Button::new("Open repository…")).clicked() {
                    acts.push(Action::PickRepo);
                }
                if ui
                    .add_sized(size, egui::Button::new("Find repository…  (Ctrl+P)"))
                    .clicked()
                {
                    acts.push(Action::Palette);
                }
                if ui.add_sized(size, egui::Button::new("Clone repository…")).clicked() {
                    acts.push(Action::Dialog(Dialog::Clone {
                        url: String::new(),
                        parent: String::new(),
                    }));
                }
                if ui.add_sized(size, egui::Button::new("New repository…")).clicked() {
                    acts.push(Action::InitRepo);
                }
                if !self.settings.recent.is_empty() {
                    ui.add_space(24.0);
                    ui.label(RichText::new("Recent").strong());
                    ui.add_space(4.0);
                    for path in &self.settings.recent {
                        let name = path
                            .file_name()
                            .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
                        if ui.link(name).on_hover_text(path.display().to_string()).clicked() {
                            acts.push(Action::OpenRepo(path.clone()));
                        }
                    }
                }
            });
        });
    }
}

impl eframe::App for GitMe {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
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
        if let Some(repo) = &mut self.repo {
            let busy = repo.busy.is_some();
            Self::state_banner(ui, &repo.snap, &mut acts);
            egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(220.0)
                .show(ui, |ui| sidebar::show(ui, repo, &mut acts));
            egui::Panel::right("details")
                .resizable(true)
                .default_size(340.0)
                .min_size(260.0)
                .show(ui, |ui| {
                    details::show(ui, repo, busy, ai_ready, &self.avatars, &mut acts)
                });
            egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(ui.style()).inner_margin(0))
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
            &self.settings.recent,
            self.found.as_deref(),
            &mut acts,
        );

        for action in acts {
            self.apply(&ctx, action);
        }
    }
}
