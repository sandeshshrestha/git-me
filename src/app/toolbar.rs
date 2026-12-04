use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::{Action, Dialog, GitMe, Repo, confirm, git_action, hint, icons, sidebar, theme, tilde};
use crate::git::{self, RefKind, RepoState, Snapshot};
use crate::i18n::{tr, trf};
use crate::update;

impl GitMe {
    pub(super) fn toolbar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if self.repo.is_none() {
            return;
        }
        egui::Panel::top("toolbar")
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(8, 6)))
            .show(ui, |ui| {
                let row = egui::vec2(ui.available_width(), 32.0);
                ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let Some(repo) = &self.repo else { return };
                    let snap = &repo.snap;
                    let idle = repo.busy.is_none();
                    let upstream = snap.branch.as_ref().and_then(|b| {
                        snap.refs.iter().find(|r| r.kind == RefKind::Local && &r.name == b)
                    });
                    let (ahead, behind) = upstream.map_or((0, 0), |r| sidebar::ahead_behind(&r.track));
                    let chip = egui::Frame::new()
                        .fill(ui.visuals().widgets.inactive.weak_bg_fill)
                        .stroke(egui::Stroke::new(1.0, ui.visuals().widgets.inactive.bg_fill))
                        .corner_radius(7)
                        .inner_margin(egui::Margin::symmetric(10, 0))
                        .show(ui, |ui| {
                            ui.set_height(30.0);
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                            icons::branch(ui.painter(), rect.center(), theme::ACCENT);
                            match &snap.branch {
                                Some(branch) => ui.label(theme::semibold(branch)),
                                None => ui.label(RichText::new(tr("detached HEAD")).italics()),
                            };
                            sidebar::track(ui, ahead, behind);
                        })
                        .response;
                    let chip = ui.interact(chip.rect, chip.id.with("branch"), egui::Sense::hover());
                    match upstream.and_then(|r| r.upstream.as_deref()) {
                        Some(up) => hint(
                            chip,
                            tr("Current branch"),
                            &trf(
                                "Tracking {upstream}\n{ahead} commit(s) to push, {behind} commit(s) to pull",
                                &[("upstream", up), ("ahead", &ahead.to_string()), ("behind", &behind.to_string())],
                            ),
                            None,
                        ),
                        None if snap.branch.is_some() => hint(
                            chip,
                            tr("Current branch"),
                            tr("This branch has no upstream yet. Push it to publish it."),
                            None,
                        ),
                        None => hint(chip, tr("Not on a branch"), tr("Create a branch here to keep new commits."), None),
                    };
                    ui.add_space(2.0);
                    let branch = snap.branch.as_deref().unwrap_or("HEAD");
                    let group = egui::Frame::new()
                        .fill(ui.visuals().widgets.inactive.weak_bg_fill)
                        .corner_radius(8)
                        .inner_margin(2);
                    let dot = |ui: &egui::Ui, resp: &egui::Response| {
                        let at = resp.rect.right_top() + egui::vec2(-6.0, 6.0);
                        ui.painter().circle_filled(at, 5.0, ui.visuals().widgets.inactive.weak_bg_fill);
                        ui.painter().circle_filled(at, 3.5, theme::ACCENT);
                    };
                    ui.add_enabled_ui(idle, |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        group.show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let fetch = hint(
                            icons::button(ui, true, icons::fetch),
                            tr("Fetch"),
                            tr("Download new commits, branches and tags from every remote.\nYour files and branches are not changed."),
                            Some("git fetch --all --prune"),
                        );
                        if fetch.clicked() {
                            acts.push(git_action(&["fetch", "--all", "--prune"]));
                        }
                        let pull = hint(
                            icons::button(ui, true, |p, c, color| icons::bar_arrow(p, c, color, false)),
                            tr("Pull"),
                            &trf(
                                "Fetch the upstream of {branch} and bring its new commits into your working copy.\nRight-click to choose merge or rebase.",
                                &[("branch", branch)],
                            ),
                            Some("git pull"),
                        );
                        if behind > 0 {
                            dot(ui, &pull);
                        }
                        if pull.clicked() {
                            acts.push(git_action(&["pull"]));
                        }
                        pull.context_menu(|ui| {
                            if ui.button(tr("Pull with merge")).clicked() {
                                acts.push(git_action(&["pull", "--no-rebase"]));
                            }
                            if ui.button(tr("Pull with rebase")).clicked() {
                                acts.push(git_action(&["pull", "--rebase"]));
                            }
                        });
                        let push_text = match upstream.and_then(|r| r.upstream.as_deref()) {
                            Some(up) => trf(
                                "Upload your commits on {branch} to {upstream}.\nRight-click to force push.",
                                &[("branch", branch), ("upstream", up)],
                            ),
                            None => trf(
                                "Publish {branch} to the remote and set it as the upstream.\nRight-click to force push.",
                                &[("branch", branch)],
                            ),
                        };
                        let push = hint(
                            icons::button(ui, snap.branch.is_some(), |p, c, color| icons::bar_arrow(p, c, color, true)),
                            tr("Push"),
                            &push_text,
                            Some("git push"),
                        )
                        .on_disabled_hover_text(tr("Check out a branch to push."));
                        if ahead > 0 {
                            dot(ui, &push);
                        }
                        if let Some(branch) = &snap.branch {
                            if push.clicked() {
                                acts.push(Action::Push(branch.clone()));
                            }
                            push.context_menu(|ui| {
                                if ui.button(tr("Force push…")).clicked() {
                                    acts.push(Action::ForcePush(branch.clone()));
                                }
                            });
                        }
                        });
                        group.show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let new_branch = hint(
                            icons::button(ui, true, icons::new_branch),
                            tr("New branch"),
                            tr("Create a branch from the current commit and check it out."),
                            Some("git switch -c <name>"),
                        );
                        if new_branch.clicked() {
                            acts.push(Action::Dialog(Dialog::Branch {
                                at: "HEAD".into(),
                                name: String::new(),
                                checkout: true,
                            }));
                        }
                        let cleanup = hint(
                            icons::button(ui, true, icons::broom),
                            tr("Clean up branches"),
                            tr("Remove remote branches deleted on the remote, and local branches already merged into the main branch. You see the list first."),
                            Some("git remote prune · git branch -D"),
                        );
                        if cleanup.clicked() {
                            acts.push(Action::PlanCleanup);
                        }
                        let stash = hint(
                            icons::button(ui, !snap.status.is_empty(), |p, c, color| icons::stash(p, c, color, false)),
                            tr("Stash"),
                            tr("Save uncommitted changes, including new files, and clean the working tree. You can pick which files.\nBring them back later with Pop."),
                            Some("git stash push --include-untracked"),
                        )
                        .on_disabled_hover_text(tr("There are no changes to stash."));
                        if stash.clicked() {
                            let mut files: Vec<(String, bool)> = Vec::new();
                            for file in snap.status.staged.iter().chain(&snap.status.unstaged) {
                                if !files.iter().any(|(path, _)| *path == file.path) {
                                    files.push((file.path.clone(), true));
                                }
                            }
                            acts.push(Action::Dialog(Dialog::Stash {
                                message: String::new(),
                                keep_staged: false,
                                files,
                            }));
                        }
                        let pop = hint(
                            icons::button(ui, !snap.stashes.is_empty(), |p, c, color| icons::stash(p, c, color, true)),
                            tr("Pop"),
                            tr("Restore the most recent stash and remove it from the stash list."),
                            Some("git stash pop"),
                        )
                        .on_disabled_hover_text(tr("There are no stashes to restore."));
                        if pop.clicked() {
                            acts.push(git_action(&["stash", "pop"]));
                        }
                        });
                        let undo = snap.undo.as_ref();
                        let ready = undo.is_some_and(|u| u.blocked.is_none());
                        let text = match undo {
                            Some(u) => trf("Undo the last change on this branch: {change}", &[("change", &u.what)]),
                            None => tr("Nothing to undo on this branch.").to_string(),
                        };
                        let button = hint(
                            icons::button(ui, ready, icons::undo),
                            tr("Undo  (Ctrl+Z)"),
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
                        } else {
                            ui.weak(tr("Hover an icon for what it does"));
                        }
                    });
                });
            });
    }

    pub(super) fn repo_menu(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if hint(
            icons::button(ui, true, icons::gear),
            tr("Settings"),
            tr("Theme, AI commit messages and keyboard shortcuts."),
            None,
        )
        .clicked()
        {
            acts.push(Action::OpenSettings);
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 18.0), egui::Sense::hover());
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter().vline(rect.center().x, rect.y_range(), stroke);
        if hint(
            icons::button(ui, true, icons::new_repo),
            tr("New repository"),
            tr("Create an empty Git repository in a folder."),
            Some("git init"),
        )
        .clicked()
        {
            acts.push(Action::InitRepo);
        }
        if hint(
            icons::button(ui, true, icons::clone),
            tr("Clone repository"),
            tr("Download a repository from a URL."),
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
            icons::button(ui, true, icons::folder),
            tr("Open repository"),
            tr("Pick a folder to open in a new tab. Ctrl+P finds repositories for you."),
            None,
        )
        .clicked()
        {
            acts.push(Action::PickRepo);
        }
    }

    pub(super) fn status_bar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if let Some(repo) = &self.repo {
                    ui.weak(tilde(&repo.path));
                    let more = if repo.snap.history.more { "+" } else { "" };
                    let count = format!("{}{more}", repo.snap.commits.len());
                    ui.weak(trf("{count} commits", &[("count", &count)]));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match self.git_version.as_deref() {
                        Some(version) => ui.weak(version.replacen("git version", "git", 1)),
                        None => ui.weak(tr("git not found")),
                    };
                    if let Some(latest) = self.update() {
                        let link = ui.link(trf("Update to {version}", &[("version", latest)]));
                        if link.on_hover_text(update::PAGE).clicked() {
                            acts.push(Action::Download);
                        }
                    }
                    ui.weak(concat!("GitMe ", env!("CARGO_PKG_VERSION")));
                });
            });
        });
    }

    pub(super) fn update(&self) -> Option<&str> {
        let latest = self.settings.latest.as_str();
        (self.settings.check_updates && update::newer(latest, env!("CARGO_PKG_VERSION"))).then_some(latest)
    }

    pub(super) fn error_bar(&mut self, ui: &mut egui::Ui) {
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
                    if ui.button(tr("Dismiss")).clicked() {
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

    pub(super) fn busy_banner(&mut self, ui: &mut egui::Ui) {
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
                            let text = trf(
                                "Rebasing commit {done} of {total}",
                                &[("done", &done.to_string()), ("total", &total.to_string())],
                            );
                            ui.label(RichText::new(text).strong());
                            ui.add(egui::ProgressBar::new(done as f32 / total.max(1) as f32).desired_width(240.0));
                        }
                        None => match progress.and_then(|p| p.left) {
                            Some(left) => {
                                let text = trf("Applying commits, {left} left", &[("left", &left.to_string())]);
                                ui.label(RichText::new(text).strong());
                            }
                            None => {
                                ui.label(RichText::new(label.as_str()).strong());
                            }
                        },
                    }
                    ui.weak(tr(
                        "Working… you can keep browsing, actions are paused until it finishes.",
                    ));
                });
            });
    }

    pub(super) fn review_banner(ui: &mut egui::Ui, repo: &mut Repo, acts: &mut Vec<Action>) {
        let Some(link) = &repo.review else { return };
        let mut dismiss = false;
        egui::Panel::top("review")
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Open a merge or pull request for what you pushed:"));
                    if ui.link(link.as_str()).clicked() {
                        acts.push(Action::OpenLink(link.clone()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        dismiss = ui.button(tr("Dismiss")).clicked();
                    });
                });
            });
        if dismiss {
            repo.review = None;
        }
    }

    pub(super) fn rejected_banner(ui: &mut egui::Ui, repo: &mut Repo, acts: &mut Vec<Action>) {
        let Some(branch) = &repo.rejected else { return };
        let mut close = false;
        egui::Panel::top("rejected")
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(trf(
                        "The push of {branch} was rejected: the remote has commits you don't have.",
                        &[("branch", branch)],
                    ));
                    if repo.snap.branch.as_ref() == Some(branch) && ui.button(tr("Pull")).clicked() {
                        acts.push(git_action(&["pull"]));
                        close = true;
                    }
                    if ui
                        .button(tr("Force push…"))
                        .on_hover_text(tr("Replace the remote branch with yours"))
                        .clicked()
                    {
                        acts.push(Action::ForcePush(branch.clone()));
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close |= ui.button(tr("Dismiss")).clicked();
                    });
                });
            });
        if close {
            repo.rejected = None;
        }
    }

    pub(super) fn stash_conflict_banner(ui: &mut egui::Ui, snap: &Snapshot) {
        let conflicts = snap.status.unstaged.iter().filter(|f| f.code == 'U').count();
        if snap.state != RepoState::Clean || conflicts == 0 {
            return;
        }
        egui::Panel::top("stash_conflict")
            .frame(egui::Frame::new().fill(paused_fill(ui)).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Your stashed changes conflict with this branch.")).strong());
                    ui.label(conflict_steps(conflicts));
                    ui.weak(tr("A copy of your changes stays in the stash until you drop it."));
                });
            });
    }

    pub(super) fn state_banner(ui: &mut egui::Ui, snap: &Snapshot, acts: &mut Vec<Action>) {
        let (what, cont, skip, abort): (&str, &[&str], &[&str], &[&str]) = match snap.state {
            RepoState::Clean => return,
            RepoState::Merging => (tr("Merge"), &["commit", "--no-edit"], &[], &["merge", "--abort"]),
            RepoState::Rebasing => (
                tr("Rebase"),
                &["rebase", "--continue"],
                &["rebase", "--skip"],
                &["rebase", "--abort"],
            ),
            RepoState::CherryPicking => (
                tr("Cherry-pick"),
                &["cherry-pick", "--continue"],
                &["cherry-pick", "--skip"],
                &["cherry-pick", "--abort"],
            ),
            RepoState::Reverting => (
                tr("Revert"),
                &["revert", "--continue"],
                &["revert", "--skip"],
                &["revert", "--abort"],
            ),
        };
        let progress = snap.progress.as_ref();
        let mut title = trf("{action} paused", &[("action", what)]);
        if let Some((done, total)) = progress.and_then(|p| p.step) {
            title += &trf(
                " at commit {done} of {total}",
                &[("done", &done.to_string()), ("total", &total.to_string())],
            );
        }
        if let Some(hash) = progress.and_then(|p| p.stopped_at.as_deref()) {
            title += &format!(" ({hash})");
        }
        if let Some(more) = progress.and_then(|p| p.left).filter(|&left| left > 1) {
            title += &trf(", {count} more after this", &[("count", &(more - 1).to_string())]);
        }
        let conflicts = snap.status.unstaged.iter().filter(|f| f.code == 'U').count();
        let next = match conflicts {
            0 => tr("No conflicts left. Stage your changes and continue.").to_string(),
            n => conflict_steps(n),
        };
        egui::Panel::top("state")
            .frame(egui::Frame::new().fill(paused_fill(ui)).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong());
                    ui.label(next);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let abort_text = trf(
                            "Abort the {action} and go back to where you started?",
                            &[("action", &what.to_lowercase())],
                        );
                        if hint(
                            ui.button(tr("Abort")),
                            tr("Abort"),
                            tr("Undo everything done so far and return to the state before you started."),
                            Some(&abort.join(" ")),
                        )
                        .clicked()
                        {
                            acts.push(confirm(abort_text, abort));
                        }
                        if !skip.is_empty()
                            && hint(
                                ui.button(tr("Skip commit")),
                                tr("Skip commit"),
                                tr("Drop this commit and carry on with the next one."),
                                Some(&skip.join(" ")),
                            )
                            .clicked()
                        {
                            acts.push(confirm(tr("Skip this commit? Its changes will not be applied."), skip));
                        }
                        let ready = conflicts == 0;
                        let resp = ui.add_enabled(ready, egui::Button::new(tr("Continue")));
                        if hint(
                            resp,
                            tr("Continue"),
                            tr("Commit the resolved changes and carry on."),
                            Some(&cont.join(" ")),
                        )
                        .on_disabled_hover_text(tr("Resolve and mark every conflicted file first."))
                        .clicked()
                        {
                            acts.push(git_action(cont));
                        }
                    });
                });
            });
    }

    pub(super) fn welcome(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.12);
                ui.label(RichText::new("GitMe").size(32.0).strong());
                ui.weak(tr("Free, open source Git client"));
                ui.add_space(8.0);
                if self.git_version.is_none() {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        tr("GitMe needs Git, and it isn't installed yet."),
                    );
                    ui.add_space(6.0);
                    let how = if cfg!(target_os = "macos") {
                        tr(
                            "Install Git opens Apple's installer for the Command Line Tools, which include Git. Click \
                         Install there; GitMe picks Git up as soon as you come back.",
                        )
                    } else if cfg!(windows) {
                        tr("Install Git opens the Git for Windows download page. Run the installer, then come back.")
                    } else {
                        tr(
                            "Install it with your package manager, for example sudo apt install git, sudo dnf install \
                         git or sudo pacman -S git, then come back.",
                        )
                    };
                    ui.label(how);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 210.0).max(0.0) / 2.0);
                        if ui.button(tr("Install Git")).clicked() {
                            acts.push(Action::InstallGit);
                        }
                        if ui.button(tr("Check again")).clicked() {
                            acts.push(Action::CheckGit);
                        }
                    });
                }
                ui.add_space(16.0);
                let size = egui::vec2(220.0, 30.0);
                if ui.add_sized(size, egui::Button::new(tr("Open repository…"))).clicked() {
                    acts.push(Action::PickRepo);
                }
                if ui
                    .add_sized(size, egui::Button::new(tr("Find repository…  (Ctrl+P)")))
                    .clicked()
                {
                    acts.push(Action::Palette);
                }
                if ui.add_sized(size, egui::Button::new(tr("Clone repository…"))).clicked() {
                    acts.push(Action::Dialog(Dialog::Clone {
                        url: String::new(),
                        parent: String::new(),
                    }));
                }
                if ui.add_sized(size, egui::Button::new(tr("New repository…"))).clicked() {
                    acts.push(Action::InitRepo);
                }
                if !self.settings.recent.is_empty() {
                    ui.add_space(24.0);
                    ui.label(RichText::new(tr("Recent")).strong());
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

fn conflict_steps(count: usize) -> String {
    match count {
        1 => tr("1 conflicted file: open it, pick ours or theirs or edit it, then mark it resolved.").to_string(),
        n => trf(
            "{count} conflicted files: open each one, pick ours or theirs or edit it, then mark it resolved.",
            &[("count", &n.to_string())],
        ),
    }
}

fn paused_fill(ui: &egui::Ui) -> egui::Color32 {
    if ui.visuals().dark_mode {
        egui::Color32::from_rgb(80, 62, 20)
    } else {
        egui::Color32::from_rgb(255, 240, 200)
    }
}
