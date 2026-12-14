use std::time::Instant;

use eframe::egui;

use super::{Action, Dialog, FileView, GitMe, Selection, now};
use crate::git::{self, DiffTarget, RepoState};
use crate::i18n::{tr, trf};
use crate::worker::Msg;

impl GitMe {
    pub(super) fn receive(&mut self, ctx: &egui::Context) {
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
                    let status = &repo.snap.status;
                    let index = match repo.diff.as_ref().map(|(t, _)| t) {
                        Some(DiffTarget::Unstaged(f)) => status.unstaged.iter().position(|u| u.path == f.path),
                        Some(DiffTarget::Staged(f)) => status.staged.iter().position(|s| s.path == f.path),
                        _ => None,
                    };
                    match result {
                        Ok(snap) => repo.set_snapshot(*snap),
                        Err(e) => self.error = Some(e),
                    }
                    if std::mem::take(&mut repo.reload_diff) {
                        let status = &repo.snap.status;
                        let same_or_next = |list: &[git::FileChange], path: &str| {
                            list.iter()
                                .find(|f| f.path == path)
                                .or_else(|| list.get(index?).or(list.last()))
                                .cloned()
                        };
                        reload = match repo.diff.as_ref().map(|(t, _)| t) {
                            Some(DiffTarget::Unstaged(f)) => same_or_next(&status.unstaged, &f.path)
                                .map(DiffTarget::Unstaged)
                                .or_else(|| status.staged.first().cloned().map(DiffTarget::Staged)),
                            Some(DiffTarget::Staged(f)) => {
                                same_or_next(&status.staged, &f.path).map(DiffTarget::Staged)
                            }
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
                            repo.reload_diff =
                                matches!(repo.diff, Some((DiffTarget::Staged(_) | DiffTarget::Unstaged(_), _)));
                            Self::load(&self.worker, repo);
                        }
                        Ok(fresh) => {
                            repo.snap.status = fresh.status;
                            repo.snap.state = fresh.state;
                            repo.snap.progress = fresh.progress;
                            if repo.snap.layout.wip != repo.snap.wip_parent() {
                                repo.snap.lay_out();
                            }
                            let status = &repo.snap.status;
                            match repo.diff.as_ref().map(|(t, _)| t) {
                                Some(DiffTarget::Unstaged(f)) => {
                                    reload = status
                                        .unstaged
                                        .iter()
                                        .find(|u| u.path == f.path)
                                        .cloned()
                                        .map(DiffTarget::Unstaged);
                                }
                                Some(DiffTarget::Staged(f)) => {
                                    reload = status
                                        .staged
                                        .iter()
                                        .find(|s| s.path == f.path)
                                        .cloned()
                                        .map(DiffTarget::Staged);
                                }
                                _ => continue,
                            }
                            if reload.is_none() {
                                repo.diff = None;
                            }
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
                        repo.rejected = None;
                        let committed = std::mem::take(&mut repo.committing);
                        if committed && result.is_ok() {
                            repo.message.clear();
                            repo.amend = false;
                        }
                        if std::mem::take(&mut repo.rewriting)
                            && let Ok(hashes) = &result
                        {
                            repo.marked = hashes.lines().filter_map(git::Oid::parse).collect();
                        }
                        repo.reload_diff =
                            matches!(repo.diff, Some((DiffTarget::Staged(_) | DiffTarget::Unstaged(_), _)));
                        if let Ok(output) = &result
                            && let Some(link) = git::review_link(output)
                        {
                            repo.review = Some(link);
                        }
                    }
                    let active = self.repo.as_ref().is_some_and(|r| r.path == path);
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path) {
                        let paused = git::repo_state(&repo.git_dir) != RepoState::Clean;
                        if let Err(e) = &result
                            && let Some(branch) = git::rejected_branch(e)
                        {
                            repo.rejected = Some(branch);
                        } else if let Err(e) = &result
                            && let Some(branch) = git::unmerged_branch(e)
                            && active
                        {
                            self.dialog = Some(Dialog::Confirm {
                                text: trf(
                                    "Branch {branch} is not fully merged. Force delete it? Commits not on any other branch will be lost.",
                                    &[("branch", branch)],
                                ),
                                args: vec!["branch".into(), "-D".into(), branch.into()],
                                input: None,
                            });
                        } else if let Err(e) = result
                            && !paused
                        {
                            let cancelled = e.contains("unable to read askpass response");
                            self.error = Some(if cancelled { tr("Sign-in cancelled.").into() } else { e });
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
                Msg::Merged(path, result) => {
                    if let Some(repo) = self.repo.as_ref().filter(|r| r.path == path) {
                        match result {
                            Ok((base, branches)) => {
                                self.dialog = Some(Dialog::Cleanup {
                                    base,
                                    remotes: repo.snap.remotes.clone(),
                                    branches: branches.into_iter().map(|b| (b, true)).collect(),
                                })
                            }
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
                Msg::Compared(path, from, to, result) => {
                    if let Some(repo) = Self::tab_mut(&mut self.repo, &mut self.others, &path)
                        && let Some(FileView::Compare { from: f, to: t, files }) = &mut repo.file_view
                        && (f.as_str(), t.as_str()) == (from.as_str(), to.as_str())
                    {
                        *files = Some(result);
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
                            let mut seek_more = false;
                            if let Some(hash) = repo.seek.take() {
                                match repo.snap.commits.iter().position(|c| c.hash == hash) {
                                    Some(i) => repo.scroll_to = Some((i + repo.wip_rows(), true)),
                                    None if more && active => {
                                        repo.seek = Some(hash);
                                        seek_more = true;
                                    }
                                    None => {}
                                }
                            }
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
                            if seek_more {
                                self.apply(ctx, Action::LoadMore);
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
}
