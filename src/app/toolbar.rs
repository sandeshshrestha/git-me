use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::{Action, Dialog, GitMe, Repo, confirm, git_action, hint, sidebar, tilde};
use crate::git::{self, RefKind, RepoState, Snapshot};
use crate::update;

impl GitMe {
    pub(super) fn toolbar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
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
                            &format!(
                                "Fetch the upstream of {branch} and bring its new commits into your working copy.\nRight-click to choose merge or rebase."
                            ),
                            Some("git pull"),
                        );
                        if pull.clicked() {
                            acts.push(git_action(&["pull"]));
                        }
                        pull.context_menu(|ui| {
                            if ui.button("Pull with merge").clicked() {
                                acts.push(git_action(&["pull", "--no-rebase"]));
                            }
                            if ui.button("Pull with rebase").clicked() {
                                acts.push(git_action(&["pull", "--rebase"]));
                            }
                        });
                        let push_text = match upstream.and_then(|r| r.upstream.as_deref()) {
                            Some(up) => format!("Upload your commits on {branch} to {up}.\nRight-click to force push."),
                            None => format!("Publish {branch} to the remote and set it as the upstream.\nRight-click to force push."),
                        };
                        let push = hint(
                            ui.add_enabled(snap.branch.is_some(), egui::Button::new("Push")),
                            "Push",
                            &push_text,
                            Some("git push"),
                        )
                        .on_disabled_hover_text("Check out a branch to push.");
                        if let Some(branch) = &snap.branch {
                            if push.clicked() {
                                acts.push(Action::Push(branch.clone()));
                            }
                            push.context_menu(|ui| {
                                if ui.button("Force push…").clicked() {
                                    acts.push(Action::ForcePush(branch.clone()));
                                }
                            });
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
                            "Save uncommitted changes, including new files, and clean the working tree. You can pick which files.\nBring them back later with Pop.",
                            Some("git stash push --include-untracked"),
                        );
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

    pub(super) fn repo_menu(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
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

    pub(super) fn status_bar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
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

    pub(super) fn state_banner(ui: &mut egui::Ui, snap: &Snapshot, acts: &mut Vec<Action>) {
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

    pub(super) fn welcome(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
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
