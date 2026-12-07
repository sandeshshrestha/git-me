use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

use super::{Busy, Dialog, FileView, GitMe, PAGE, Palette, Search, Selection, apply_theme};
use crate::git::{self, DiffTarget, Oid, RefKind};
use crate::i18n::{tr, trf};
use crate::settings::{Ai, GraphColumns, Hidden, Theme, Trust};
use crate::worker::Msg;
use crate::{ai, launch, scan, update};

pub(super) enum Action {
    Git(Vec<String>),
    Patch(Vec<String>, String),
    Resolve(String, String),
    Confirm(String, Vec<String>),
    Dialog(Dialog),
    Select(Selection),
    Jump(String),
    Diff(DiffTarget),
    CloseDiff,
    Commit,
    PrefillAmend,
    Push(String),
    OpenLink(String),
    ForcePush(String),
    LoadMore,
    Refresh,
    OpenFile(String),
    Ignore(String),
    OpenRepo(PathBuf),
    PickRepo,
    InitRepo,
    CloseTab(usize),
    CloseOtherTabs(usize),
    CloseAllTabs,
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
    SetLanguage(crate::i18n::Language),
    Palette,
    ToggleSidebar,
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
    PlanCleanup,
    OpenSettings,
    TestAi(Ai),
    SaveAi(Ai),
    FileHistory(String),
    Compare(String, String),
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

pub(super) fn git_action(args: &[&str]) -> Action {
    Action::Git(args.iter().map(|s| s.to_string()).collect())
}

pub(super) fn confirm(text: impl Into<String>, args: &[&str]) -> Action {
    Action::Confirm(text.into(), args.iter().map(|s| s.to_string()).collect())
}

pub(super) fn reset_menu(
    ui: &mut egui::Ui,
    label: String,
    head: &str,
    target: &str,
    name: &str,
    acts: &mut Vec<Action>,
) {
    ui.menu_button(label, |ui| {
        if ui.button(tr("Soft: keep changes staged")).clicked() {
            acts.push(git_action(&["reset", "--soft", target]));
        }
        if ui.button(tr("Mixed: keep changes unstaged")).clicked() {
            acts.push(git_action(&["reset", "--mixed", target]));
        }
        if ui.button(tr("Hard: discard all changes…")).clicked() {
            acts.push(confirm(
                trf(
                    "Reset {head} to {commit} and discard all uncommitted changes?",
                    &[("head", head), ("commit", name)],
                ),
                &["reset", "--hard", target],
            ));
        }
    });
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
        .ok_or(tr(
            "This repository has no remote to push to. Right-click Remote in the sidebar to add one.",
        ))?;
    Ok(vec!["push".into(), "-u".into(), remote.clone(), branch.into()])
}

impl GitMe {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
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
            if i.consume_shortcut(&command(Key::B)) {
                acts.push(Action::ToggleSidebar);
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

    pub(super) fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Git(args) => self.git(args, None),
            Action::Patch(args, patch) => self.git(args, Some(patch)),
            Action::Resolve(file, content) => {
                let Some(repo) = &mut self.repo else { return };
                if repo.busy.is_some() {
                    return;
                }
                repo.busy = Some(Busy::new(trf("Resolving {file}", &[("file", &file)])));
                let path = repo.path.clone();
                self.worker
                    .spawn(move || Msg::Done(path.clone(), git::write_resolution(&path, &file, &content)));
            }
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
                let Some(repo) = &mut self.repo else { return };
                repo.diff = None;
                repo.file_view = None;
                let loaded = repo.snap.commits.iter().position(|c| c.hash == hash);
                match loaded {
                    Some(i) => repo.scroll_to = Some((i + repo.wip_rows(), true)),
                    None => repo.seek = Some(hash.clone()),
                }
                self.select(Selection::Commit(hash));
                if loaded.is_none() {
                    self.apply(ctx, Action::LoadMore);
                }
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
                let ctx = ctx.clone();
                self.worker.spawn(move || {
                    let mut diff = git::diff(&path, &target);
                    if let Ok(diff) = &mut diff
                        && let Some(versions) = diff.image_bytes.take()
                    {
                        let mut side = 0;
                        diff.images = Some(versions.map(|bytes| {
                            side += 1;
                            let image = crate::avatar::decode(&bytes?)?;
                            Some(ctx.load_texture(format!("diff-image-{side}"), image, Default::default()))
                        }));
                    }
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
                    } else if repo.search.is_some() {
                        repo.search = None;
                    } else if repo.selection != Selection::Nothing {
                        self.select(Selection::Nothing);
                    }
                }
            }
            Action::Compare(from, to) => {
                let Some(repo) = &mut self.repo else { return };
                repo.diff = None;
                repo.file_view = Some(FileView::Compare {
                    from: from.clone(),
                    to: to.clone(),
                    files: None,
                });
                let path = repo.path.clone();
                self.worker.spawn(move || {
                    let files = git::compare(&path, &from, &to);
                    Msg::Compared(path, from, to, files)
                });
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
                repo.busy = Some(Busy::new(tr("Editing commit message").into()));
                let path = repo.path.clone();
                self.worker.spawn(move || {
                    let result = git::reword(&path, &hash, &message);
                    Msg::Reworded(path, result)
                });
            }
            Action::PlanCleanup => {
                let Some(repo) = &self.repo else { return };
                let path = repo.path.clone();
                self.worker
                    .spawn(move || Msg::Merged(path.clone(), git::merged_branches(&path)));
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
            Action::ToggleSidebar => {
                self.settings.sidebar_hidden = !self.settings.sidebar_hidden;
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
                    tr("Your changes from that commit stay staged.")
                } else {
                    tr("Uncommitted changes are kept; git refuses if they would be overwritten.")
                };
                self.dialog = Some(Dialog::Confirm {
                    text: trf(
                        "Undo \"{change}\"? {keeps}",
                        &[("change", &undo.what), ("keeps", keeps)],
                    ),
                    args: undo.args.clone(),
                    input: None,
                });
            }
            Action::OpenSettings => {
                self.dialog = Some(Dialog::Settings {
                    section: 0,
                    theme: self.settings.theme,
                    ai: self.settings.ai.clone(),
                    show_key: false,
                    gravatar: self.settings.author_pictures,
                    editor: self.settings.editor.clone(),
                    terminal: self.settings.terminal.clone(),
                    fetch_minutes: self.settings.fetch_minutes,
                    language: self.settings.language,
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
            Action::ForcePush(branch) => {
                let Some(repo) = &self.repo else { return };
                match push_args(&repo.snap, &branch) {
                    Ok(mut args) => {
                        args.splice(
                            1..1,
                            ["--force-with-lease".into(), "--recurse-submodules=on-demand".into()],
                        );
                        self.dialog = Some(Dialog::Confirm {
                            text: trf(
                                "Force push {branch}? The remote branch is replaced with yours, dropping commits on \
                                 it you haven't pulled. Git refuses if it changed since your last fetch.",
                                &[("branch", &branch)],
                            ),
                            args,
                            input: None,
                        });
                    }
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
            Action::Ignore(pattern) => {
                let Some(repo) = &self.repo else { return };
                let file = repo.path.join(".gitignore");
                let mut text = std::fs::read_to_string(&file).unwrap_or_default();
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&pattern);
                text.push('\n');
                match std::fs::write(&file, text) {
                    Ok(()) => self.refresh_status(),
                    Err(e) => {
                        self.error = Some(trf(
                            "Could not update .gitignore: {error}",
                            &[("error", &e.to_string())],
                        ))
                    }
                }
            }
            Action::OpenRepo(path) => self.open(ctx, path),
            Action::PickRepo => {
                if let Some(path) = rfd::FileDialog::new().set_title(tr("Open repository")).pick_folder() {
                    self.open(ctx, path);
                }
            }
            Action::InitRepo => {
                let Some(path) = rfd::FileDialog::new().set_title(tr("New repository")).pick_folder() else {
                    return;
                };
                match git::run(&path, &["init"]) {
                    Ok(_) => self.open(ctx, path),
                    Err(e) => self.error = Some(e),
                }
            }
            Action::CloseTab(index) => self.close_tab(ctx, index),
            Action::CloseOtherTabs(index) => self.close_other_tabs(ctx, index),
            Action::CloseAllTabs => self.close_all_tabs(ctx),
            Action::SwitchTab(index) => self.switch_tab(ctx, index),
            Action::Clone(url, dest) => {
                if self.cloning.is_some() {
                    return;
                }
                self.cloning = Some(Busy::new(trf("Cloning {url}", &[("url", &url)])));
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
            Action::SetLanguage(language) => {
                self.settings.language = language;
                self.settings.save();
                crate::i18n::set(language);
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
            Action::OpenLink(url) => {
                if let Err(e) = launch::open_file(Path::new(&url)) {
                    self.error = Some(e);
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
                let recent = self.settings.recent.len();
                self.settings.recent.retain(|p| p.exists());
                if self.settings.recent.len() != recent {
                    self.settings.save();
                }
                if !self.scanning {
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

    pub(super) fn toggle_hidden(&mut self, list: impl Fn(&mut Hidden) -> &mut Vec<String>, name: String) {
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
}
