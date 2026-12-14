use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Rect, RichText, Sense, collapsing_header::CollapsingState, pos2, vec2,
};

use super::details::status_color;
use super::{Action, Dialog, Repo, Selection, confirm, git_action, icons, reset_menu, theme};
use crate::git::{self, Ref, RefKind, Snapshot, Stash};
use crate::i18n::{tr, trf};

pub fn ahead_behind(track: &str) -> (usize, usize) {
    let (mut ahead, mut behind) = (0, 0);
    for part in track.trim_matches(['[', ']']).split(", ") {
        if let Some(n) = part.strip_prefix("ahead ") {
            ahead = n.parse().unwrap_or(0);
        } else if let Some(n) = part.strip_prefix("behind ") {
            behind = n.parse().unwrap_or(0);
        }
    }
    (ahead, behind)
}

fn paint_track(painter: &Painter, right: f32, cy: f32, ahead: usize, behind: usize, color: Color32) -> f32 {
    let mut x = right;
    for (count, up) in [(behind, false), (ahead, true)] {
        if count == 0 {
            continue;
        }
        let text = painter.text(
            pos2(x, cy),
            Align2::RIGHT_CENTER,
            count.to_string(),
            FontId::proportional(12.0),
            color,
        );
        icons::arrow(painter, pos2(text.left() - 5.0, cy), color, up);
        x = text.left() - 13.0;
    }
    x
}

pub fn track(ui: &mut egui::Ui, ahead: usize, behind: usize) {
    if ahead == 0 && behind == 0 {
        return;
    }
    let digits = |n: usize| {
        if n == 0 {
            0.0
        } else {
            n.to_string().len() as f32 * 7.0 + 13.0
        }
    };
    let width = digits(ahead) + digits(behind);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
    paint_track(
        ui.painter(),
        rect.right(),
        rect.center().y,
        ahead,
        behind,
        theme::ahead(ui.visuals()),
    );
}

struct Item<'a> {
    text: &'a str,
    current: bool,
    selected: bool,
    eye: Option<bool>,
    track: (usize, usize),
    mark: Option<(icons::Draw, Color32)>,
}

fn item(ui: &mut egui::Ui, it: Item) -> (egui::Response, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let hidden = it.eye == Some(true);
    let v = ui.visuals();
    let text_color = if it.selected {
        v.selection.stroke.color
    } else if hidden {
        v.weak_text_color().gamma_multiply(0.7)
    } else if it.current {
        v.strong_text_color()
    } else {
        v.text_color()
    };
    let weak = if it.selected { text_color } else { v.weak_text_color() };
    let fill = if it.selected {
        Some(v.selection.bg_fill)
    } else if hovered {
        Some(v.widgets.hovered.weak_bg_fill)
    } else if it.current {
        Some(v.widgets.inactive.weak_bg_fill)
    } else {
        None
    };
    let track = if it.selected { text_color } else { theme::ahead(v) };

    let painter = ui.painter_at(rect);
    if let Some(fill) = fill {
        painter.rect_filled(rect, 6.0, fill);
    }
    let cy = rect.center().y;
    let mut left = rect.left() + 8.0;
    if let Some((draw, color)) = it.mark {
        draw(&painter, pos2(left + 6.0, cy), color);
        left += 20.0;
    }

    let show_eye = it.eye.is_some() && (hovered || hidden);
    let eye_rect = Rect::from_center_size(pos2(rect.right() - 12.0, cy), vec2(20.0, 20.0));
    let mut right = if it.eye.is_some() {
        eye_rect.left() - 2.0
    } else {
        rect.right() - 4.0
    };
    right = paint_track(&painter, right, cy, it.track.0, it.track.1, track) - 4.0;

    let font = if it.current {
        FontId::proportional(13.5)
    } else {
        FontId::proportional(13.0)
    };
    let clip = Rect::from_min_max(pos2(left, rect.top()), pos2(right, rect.bottom()));
    painter
        .with_clip_rect(clip)
        .text(pos2(left, cy), Align2::LEFT_CENTER, it.text, font, text_color);

    let mut toggled = false;
    if show_eye {
        let eye = ui.interact(eye_rect, resp.id.with("eye"), Sense::click());
        let color = if eye.hovered() {
            ui.visuals().strong_text_color()
        } else {
            weak
        };
        icons::eye(&painter, eye_rect.center(), color, hidden);
        toggled = eye
            .on_hover_text(if hidden {
                tr("Show in graph")
            } else {
                tr("Hide from graph")
            })
            .clicked();
    }
    (resp, toggled)
}

pub fn show(ui: &mut egui::Ui, repo: &Repo, acts: &mut Vec<Action>) {
    let snap = &repo.snap;
    let hidden = &repo.hidden;
    let selected = match &repo.selection {
        Selection::Commit(hash) => Some(hash.as_str()),
        Selection::Wip | Selection::Nothing => None,
    };
    let of_kind = |kind| snap.refs.iter().filter(move |r: &&Ref| r.kind == kind);

    egui::Panel::bottom("sidebar_foot")
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let hide = icons::button(ui, true, |p, c, color| icons::sidebar_toggle(p, c, color, false));
                if hide.on_hover_text(tr("Hide sidebar  (Ctrl+B)")).clicked() {
                    acts.push(Action::ToggleSidebar);
                }
            });
        });
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let (mut state, head) = section(ui, ui.make_persistent_id("local"), true, |ui| {
            section_header(ui, icons::laptop, tr("Local"), of_kind(RefKind::Local).count(), None);
        });
        state.show_body_indented(&head.response, ui, |ui| {
            for r in of_kind(RefKind::Local) {
                let current = snap.branch.as_deref() == Some(r.name.as_str());
                let (resp, toggled) = item(
                    ui,
                    Item {
                        text: &r.name,
                        current,
                        selected: selected == Some(r.target.as_str()),
                        eye: Some(hidden.hides_local(&r.name)),
                        track: ahead_behind(&r.track),
                        mark: None,
                    },
                );
                if toggled {
                    acts.push(Action::ToggleLocal(r.name.clone()));
                } else if resp.double_clicked() && !current {
                    acts.push(git_action(&["switch", &r.name]));
                } else if resp.clicked() {
                    acts.push(Action::Jump(r.target.clone()));
                }
                resp.on_hover_text(&r.name)
                    .context_menu(|ui| local_menu(ui, snap, r, current, acts));
            }
        });

        let (mut state, head) = section(ui, ui.make_persistent_id("remote"), true, |ui| {
            section_header(ui, icons::remote, tr("Remote"), snap.remotes.len(), None);
        });
        state.show_body_indented(&head.response, ui, |ui| {
            for remote in &snap.remotes {
                remote_group(ui, repo, remote, selected, acts);
            }
        });
        let label = head
            .response
            .rect
            .with_min_x(head.response.rect.left() + ui.spacing().indent);
        ui.interact(label, head.response.id.with("menu"), Sense::click())
            .context_menu(|ui| {
                if ui.button(tr("Add remote…")).clicked() {
                    acts.push(Action::Dialog(Dialog::Remote {
                        old: None,
                        name: if snap.remotes.is_empty() {
                            "origin".into()
                        } else {
                            String::new()
                        },
                        url: String::new(),
                    }));
                }
            });

        let tags_hidden = hidden.hides_tag("*");
        let tag_count = of_kind(RefKind::Tag).count();
        let (mut state, head) = section(ui, ui.make_persistent_id("tags"), false, |ui| {
            if section_header(ui, icons::tag, tr("Tags"), tag_count, Some((tags_hidden, tr("tags")))) {
                acts.push(Action::ToggleTag("*".into()));
            }
        });
        state.show_body_indented(&head.response, ui, |ui| {
            for r in of_kind(RefKind::Tag) {
                let (resp, toggled) = item(
                    ui,
                    Item {
                        text: &r.name,
                        current: false,
                        selected: selected == Some(r.target.as_str()),
                        eye: Some(hidden.hides_tag(&r.name)),
                        track: (0, 0),
                        mark: None,
                    },
                );
                if toggled {
                    acts.push(Action::ToggleTag(if tags_hidden { "*".into() } else { r.name.clone() }));
                } else if resp.clicked() {
                    acts.push(Action::Jump(r.target.clone()));
                }
                resp.context_menu(|ui| tag_menu(ui, snap, r, acts));
            }
        });

        if !snap.submodules.is_empty() {
            let moved = &snap.status.moved_submodules;
            let (mut state, head) = section(ui, ui.make_persistent_id("submodules"), true, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons::folder(ui.painter(), rect.center(), ui.visuals().weak_text_color());
                ui.add_space(2.0);
                ui.label(theme::semibold(tr("Submodules")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(snap.submodules.len().to_string());
                    if !moved.is_empty() {
                        let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                        let color = if resp.hovered() {
                            ui.visuals().strong_text_color()
                        } else {
                            status_color('M')
                        };
                        icons::sync(ui.painter(), rect.center(), color);
                        if resp
                            .on_hover_text(tr("Check out the recorded commit in every submodule"))
                            .clicked()
                        {
                            acts.push(git_action(&["submodule", "update"]));
                        }
                    }
                });
            });
            state.show_body_indented(&head.response, ui, |ui| {
                for module in &snap.submodules {
                    let text = if module.ready {
                        module.path.clone()
                    } else {
                        format!("{}  ({})", module.path, tr("not initialized"))
                    };
                    let is_moved = moved.contains(&module.path);
                    let mark: icons::Draw = if is_moved { icons::sync } else { icons::check };
                    let (resp, _) = item(
                        ui,
                        Item {
                            text: &text,
                            current: false,
                            selected: false,
                            eye: None,
                            track: (0, 0),
                            mark: module
                                .ready
                                .then(|| (mark, status_color(if is_moved { 'M' } else { 'A' }))),
                        },
                    );
                    let path = repo.path.join(&module.path);
                    let update = || git_action(&["submodule", "update", "--init", "--", &module.path]);
                    if resp.double_clicked() {
                        acts.push(if module.ready {
                            Action::OpenRepo(path.clone())
                        } else {
                            update()
                        });
                    }
                    let tip = if is_moved {
                        tr("Checked out on another commit than the one recorded here")
                    } else if module.ready {
                        tr("Double-click to open in a new tab")
                    } else {
                        tr("Double-click to initialize")
                    };
                    resp.on_hover_text(tip).context_menu(|ui| {
                        let name = [("path", module.path.as_str())];
                        if is_moved {
                            if ui.button(tr("Discard submodule changes…")).clicked() {
                                acts.push(confirm(
                                    trf(
                                        "Check out the recorded commit in {path}? Uncommitted changes in it will be lost.",
                                        &name,
                                    ),
                                    &["submodule", "update", "--force", "--", &module.path],
                                ));
                            }
                            if ui.button(tr("Commit changes")).clicked() {
                                acts.push(git_action(&["add", "--", &module.path]));
                                acts.push(Action::Select(Selection::Wip));
                            }
                            ui.separator();
                        }
                        let label = if module.ready {
                            trf("Update {path}", &name)
                        } else {
                            tr("Initialize").to_string()
                        };
                        if ui.button(label).clicked() {
                            acts.push(update());
                        }
                        ui.separator();
                        if ui.button(tr("Edit .gitmodules")).clicked() {
                            acts.push(Action::OpenFile(".gitmodules".into()));
                        }
                        if module.ready && ui.button(tr("Open in new tab")).clicked() {
                            acts.push(Action::OpenRepo(path.clone()));
                        }
                        if ui.button(tr("Copy path")).clicked() {
                            ui.ctx().copy_text(module.path.clone());
                        }
                        ui.separator();
                        if ui.button(tr("Delete submodule…")).clicked() {
                            acts.push(confirm(
                                trf("Remove the submodule {path}? The removal is staged for you to commit.", &name),
                                &["rm", "-q", "--", &module.path],
                            ));
                        }
                    });
                }
            });
        }

        let stashes_hidden = hidden.hides_stash("*");
        let (mut state, head) = section(ui, ui.make_persistent_id("stashes"), true, |ui| {
            if section_header(
                ui,
                |p, c, color| icons::stash(p, c, color, false),
                tr("Stashes"),
                snap.stashes.len(),
                Some((stashes_hidden, tr("stashes"))),
            ) {
                acts.push(Action::ToggleStash("*".into()));
            }
        });
        state.show_body_indented(&head.response, ui, |ui| {
            for stash in &snap.stashes {
                let (resp, toggled) = item(
                    ui,
                    Item {
                        text: &stash.subject,
                        current: false,
                        selected: selected == Some(stash.hash.as_str()),
                        eye: Some(hidden.hides_stash(&stash.hash)),
                        track: (0, 0),
                        mark: None,
                    },
                );
                if toggled {
                    acts.push(Action::ToggleStash(if stashes_hidden {
                        "*".into()
                    } else {
                        stash.hash.clone()
                    }));
                } else if resp.clicked() {
                    acts.push(Action::Jump(stash.hash.clone()));
                }
                resp.on_hover_text(format!("{}\n{}", stash.name, stash.subject))
                    .context_menu(|ui| stash_menu(ui, stash, acts));
            }
        });
    });
}

fn section<R>(
    ui: &mut egui::Ui,
    id: egui::Id,
    open: bool,
    add_header: impl FnOnce(&mut egui::Ui) -> R,
) -> (CollapsingState, egui::InnerResponse<R>) {
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, open);
    let head = ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.x = 0.0;
        state.show_toggle_button(ui, chevron);
        ui.spacing_mut().item_spacing = spacing;
        add_header(ui)
    });
    (state, head)
}

fn chevron(ui: &mut egui::Ui, openness: f32, resp: &egui::Response) {
    let c = resp.rect.center();
    let turn = egui::emath::Rot2::from_angle((openness - 1.0) * std::f32::consts::FRAC_PI_2);
    let points = [vec2(-3.5, -1.5), vec2(0.0, 2.0), vec2(3.5, -1.5)].map(|v| c + turn * v);
    let color = ui.style().interact(resp).fg_stroke.color.gamma_multiply(0.7);
    ui.painter()
        .add(egui::Shape::line(points.to_vec(), egui::Stroke::new(1.5, color)));
}

fn section_header(ui: &mut egui::Ui, draw: icons::Draw, title: &str, count: usize, eye: Option<(bool, &str)>) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    draw(ui.painter(), rect.center(), ui.visuals().weak_text_color());
    ui.add_space(2.0);
    ui.label(theme::semibold(title).strong());
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.weak(count.to_string());
        eye.is_some_and(|(hidden, what)| header_eye(ui, hidden, what))
    })
    .inner
}

fn header_eye(ui: &mut egui::Ui, hidden: bool, what: &str) -> bool {
    let row = ui.max_rect();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
        if hidden || ui.rect_contains_pointer(row.union(rect)) {
            let visuals = ui.visuals();
            let color = if resp.hovered() {
                visuals.strong_text_color()
            } else {
                visuals.weak_text_color()
            };
            icons::eye(ui.painter(), rect.center(), color, hidden);
        }
        let tip = if hidden {
            trf("Show all {what} in graph", &[("what", what)])
        } else {
            trf("Hide all {what} from graph", &[("what", what)])
        };
        resp.on_hover_text(tip).clicked()
    })
    .inner
}

pub fn rail(ui: &mut egui::Ui, repo: &Repo, acts: &mut Vec<Action>) {
    let snap = &repo.snap;
    let count = |kind| snap.refs.iter().filter(|r| r.kind == kind).count();
    let sections: [(&str, usize, icons::Draw); 4] = [
        (tr("Local"), count(RefKind::Local), icons::laptop),
        (tr("Remote"), snap.remotes.len(), icons::remote),
        (tr("Tags"), count(RefKind::Tag), icons::tag),
        (tr("Stashes"), snap.stashes.len(), |p, c, color| {
            icons::stash(p, c, color, false)
        }),
    ];
    egui::Panel::bottom("rail_foot")
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                let show = icons::button(ui, true, |p, c, color| icons::sidebar_toggle(p, c, color, true));
                if show.on_hover_text(tr("Show sidebar  (Ctrl+B)")).clicked() {
                    acts.push(Action::ToggleSidebar);
                }
            });
        });
    ui.vertical_centered(|ui| {
        ui.add_space(4.0);
        for (name, n, draw) in sections {
            if icons::button(ui, true, draw)
                .on_hover_text(format!("{name}  {n}"))
                .clicked()
            {
                acts.push(Action::ToggleSidebar);
            }
        }
    });
}

pub fn stash_menu(ui: &mut egui::Ui, stash: &Stash, acts: &mut Vec<Action>) {
    if ui.button(tr("Apply")).clicked() {
        acts.push(git_action(&["stash", "apply", &stash.name]));
    }
    if ui.button(tr("Pop")).clicked() {
        acts.push(git_action(&["stash", "pop", &stash.name]));
    }
    if ui.button(tr("Drop…")).clicked() {
        acts.push(confirm(
            trf("Delete {stash}? Its changes will be lost.", &[("stash", &stash.name)]),
            &["stash", "drop", &stash.name],
        ));
    }
}

fn remote_group(ui: &mut egui::Ui, repo: &Repo, remote: &str, selected: Option<&str>, acts: &mut Vec<Action>) {
    let snap = &repo.snap;
    let prefix = format!("{remote}/");
    let pattern = format!("{remote}/*");
    let group_hidden = repo.hidden.remote.contains(&pattern);
    let id = ui.make_persistent_id(("remote", remote));
    let (mut state, head) = section(ui, id, false, |ui| {
        let color = if group_hidden {
            ui.visuals().weak_text_color()
        } else {
            ui.visuals().text_color()
        };
        ui.label(RichText::new(remote).color(color)).context_menu(|ui| {
                if ui.button(trf("Fetch {remote}", &[("remote", remote)])).clicked() {
                    acts.push(git_action(&["fetch", "--prune", remote]));
                }
                if ui.button(tr("Edit…")).clicked() {
                    let url = git::run(&repo.path, &["remote", "get-url", remote]).unwrap_or_default();
                    acts.push(Action::Dialog(Dialog::Remote {
                        old: Some((remote.to_string(), url.trim().to_string())),
                        name: remote.to_string(),
                        url: url.trim().to_string(),
                    }));
                }
                ui.separator();
                if ui.button(tr("Remove…")).clicked() {
                    acts.push(confirm(
                        trf("Remove the remote {remote}? Its remote branches disappear from GitMe; nothing on the server changes.", &[("remote", remote)]),
                        &["remote", "remove", remote],
                    ));
                }
            });
        if header_eye(ui, group_hidden, &trf("branches of {remote}", &[("remote", remote)])) {
            acts.push(Action::ToggleRemote(pattern.clone()));
        }
    });
    state.show_body_indented(&head.response, ui, |ui| {
        for r in snap
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Remote && r.name.starts_with(&prefix))
        {
            let (resp, toggled) = item(
                ui,
                Item {
                    text: &r.name[prefix.len()..],
                    current: false,
                    selected: selected == Some(r.target.as_str()),
                    eye: Some(repo.hidden.hides_remote(&r.name)),
                    track: (0, 0),
                    mark: None,
                },
            );
            if toggled {
                acts.push(Action::ToggleRemote(if group_hidden {
                    pattern.clone()
                } else {
                    r.name.clone()
                }));
            } else if resp.double_clicked() {
                acts.push(checkout_remote(snap, r, &prefix));
            } else if resp.clicked() {
                acts.push(Action::Jump(r.target.clone()));
            }
            resp.on_hover_text(&r.name)
                .context_menu(|ui| remote_menu(ui, snap, r, remote, &prefix, acts));
        }
    });
}

pub fn remote_of<'a>(snap: &'a Snapshot, r: &Ref) -> Option<&'a str> {
    snap.remotes
        .iter()
        .filter(|m| r.name.strip_prefix(m.as_str()).is_some_and(|b| b.starts_with('/')))
        .max_by_key(|m| m.len())
        .map(String::as_str)
}

pub fn checkout_remote(snap: &Snapshot, r: &Ref, prefix: &str) -> Action {
    let local = &r.name[prefix.len()..];
    if snap.refs.iter().any(|l| l.kind == RefKind::Local && l.name == local) {
        git_action(&["switch", local])
    } else {
        git_action(&["switch", "--track", &r.name])
    }
}

pub fn ref_menu(ui: &mut egui::Ui, snap: &Snapshot, r: &Ref, acts: &mut Vec<Action>) {
    match r.kind {
        RefKind::Local => local_menu(ui, snap, r, snap.branch.as_deref() == Some(r.name.as_str()), acts),
        RefKind::Remote => {
            if let Some(remote) = remote_of(snap, r) {
                remote_menu(ui, snap, r, remote, &format!("{remote}/"), acts);
            }
        }
        RefKind::Tag => tag_menu(ui, snap, r, acts),
    }
}

fn branch_reset(ui: &mut egui::Ui, head: &str, target: &str, name: &str, acts: &mut Vec<Action>) {
    let label = trf("Reset {head} to {branch}", &[("head", head), ("branch", name)]);
    reset_menu(ui, label, head, target, name, acts);
}

fn local_menu(ui: &mut egui::Ui, snap: &Snapshot, r: &Ref, current: bool, acts: &mut Vec<Action>) {
    let name = r.name.as_str();
    let head = snap.branch.as_deref().unwrap_or("HEAD");
    if !current {
        if ui.button(tr("Checkout")).clicked() {
            acts.push(git_action(&["switch", name]));
        }
        if ui
            .button(trf("Merge {branch} into {head}", &[("branch", name), ("head", head)]))
            .clicked()
        {
            acts.push(git_action(&["merge", name]));
        }
        if ui
            .button(trf("Rebase {head} onto {branch}", &[("branch", name), ("head", head)]))
            .clicked()
        {
            acts.push(git_action(&["rebase", name]));
        }
        if ui
            .button(trf("Compare {head} with {branch}", &[("branch", name), ("head", head)]))
            .clicked()
        {
            acts.push(Action::Compare(head.to_string(), name.to_string()));
        }
        branch_reset(ui, head, &format!("refs/heads/{name}"), name, acts);
        ui.separator();
    }
    if current && ui.button(tr("Pull")).clicked() {
        acts.push(git_action(&["pull"]));
    }
    if current && ui.button(tr("Pull with rebase")).clicked() {
        acts.push(git_action(&["pull", "--rebase"]));
    }
    if ui.button(tr("Push")).clicked() {
        acts.push(Action::Push(name.to_string()));
    }
    if ui
        .button(tr("Force push…"))
        .on_hover_text(tr(
            "After amending, rewording or rebasing commits that were already pushed",
        ))
        .clicked()
    {
        acts.push(Action::ForcePush(name.to_string()));
    }
    ui.separator();
    if ui.button(tr("New branch from here…")).clicked() {
        acts.push(Action::Dialog(Dialog::Branch {
            at: name.to_string(),
            name: String::new(),
            checkout: true,
        }));
    }
    if ui.button(tr("Set upstream…")).clicked() {
        let options: Vec<String> = snap
            .refs
            .iter()
            .filter(|o| o.kind == RefKind::Remote && !o.name.ends_with("/HEAD"))
            .map(|o| o.name.clone())
            .collect();
        let choice = r
            .upstream
            .clone()
            .or_else(|| {
                options
                    .iter()
                    .find(|o| o.split_once('/').is_some_and(|(_, b)| b == name))
                    .cloned()
            })
            .unwrap_or_default();
        acts.push(Action::Dialog(Dialog::Upstream {
            branch: name.to_string(),
            choice,
            options,
        }));
    }
    if let Some(upstream) = &r.upstream
        && ui
            .button(trf("Stop tracking {upstream}", &[("upstream", upstream)]))
            .clicked()
    {
        acts.push(git_action(&["branch", "--unset-upstream", name]));
    }
    if ui.button(tr("Rename…")).clicked() {
        acts.push(Action::Dialog(Dialog::Rename {
            from: name.to_string(),
            name: name.to_string(),
        }));
    }
    if ui.button(tr("Copy name")).clicked() {
        ui.ctx().copy_text(name.to_string());
    }
    if !current {
        ui.separator();
        if ui.button(trf("Delete {branch}…", &[("branch", name)])).clicked() {
            acts.push(confirm(
                trf("Delete branch {branch}?", &[("branch", name)]),
                &["branch", "-d", name],
            ));
        }
        if ui.button(trf("Force delete {branch}…", &[("branch", name)])).clicked() {
            acts.push(confirm(
                trf(
                    "Force delete branch {branch}? Commits not on any other branch will be lost.",
                    &[("branch", name)],
                ),
                &["branch", "-D", name],
            ));
        }
    }
}

fn remote_menu(ui: &mut egui::Ui, snap: &Snapshot, r: &Ref, remote: &str, prefix: &str, acts: &mut Vec<Action>) {
    let branch = &r.name[prefix.len()..];
    let head = snap.branch.as_deref().unwrap_or("HEAD");
    if ui.button(tr("Checkout")).clicked() {
        acts.push(checkout_remote(snap, r, prefix));
    }
    if ui
        .button(trf(
            "Merge {branch} into {head}",
            &[("branch", &r.name), ("head", head)],
        ))
        .clicked()
    {
        acts.push(git_action(&["merge", &r.name]));
    }
    if ui
        .button(trf(
            "Rebase {head} onto {branch}",
            &[("branch", &r.name), ("head", head)],
        ))
        .clicked()
    {
        acts.push(git_action(&["rebase", &r.name]));
    }
    if ui
        .button(trf(
            "Compare {head} with {branch}",
            &[("branch", &r.name), ("head", head)],
        ))
        .clicked()
    {
        acts.push(Action::Compare(head.to_string(), r.name.clone()));
    }
    branch_reset(ui, head, &format!("refs/remotes/{}", r.name), &r.name, acts);
    ui.separator();
    if ui.button(tr("Copy name")).clicked() {
        ui.ctx().copy_text(r.name.clone());
    }
    if ui.button(tr("Delete from remote…")).clicked() {
        acts.push(confirm(
            trf(
                "Delete branch {branch} from {remote}?",
                &[("branch", branch), ("remote", remote)],
            ),
            &["push", remote, "--delete", branch],
        ));
    }
}

fn tag_menu(ui: &mut egui::Ui, snap: &Snapshot, r: &Ref, acts: &mut Vec<Action>) {
    let name = r.name.as_str();
    if ui.button(tr("Checkout")).clicked() {
        acts.push(git_action(&["switch", "--detach", name]));
    }
    let head = snap.branch.as_deref().unwrap_or("HEAD");
    branch_reset(ui, head, &format!("refs/tags/{name}"), name, acts);
    let remote = snap.remotes.iter().find(|r| *r == "origin").or(snap.remotes.first());
    if let Some(remote) = remote {
        if ui.button(trf("Push to {remote}", &[("remote", remote)])).clicked() {
            acts.push(git_action(&["push", remote, &format!("refs/tags/{name}")]));
        }
        if ui
            .button(trf("Push all tags to {remote}", &[("remote", remote)]))
            .clicked()
        {
            acts.push(git_action(&["push", remote, "--tags"]));
        }
    }
    if ui.button(tr("Copy name")).clicked() {
        ui.ctx().copy_text(name.to_string());
    }
    ui.separator();
    if ui.button(tr("Delete…")).clicked() {
        acts.push(confirm(
            trf("Delete tag {tag}?", &[("tag", name)]),
            &["tag", "-d", name],
        ));
    }
    if let Some(remote) = remote
        && ui.button(trf("Delete from {remote}…", &[("remote", remote)])).clicked()
    {
        acts.push(confirm(
            trf(
                "Delete tag {tag} from {remote}? Your local tag is kept.",
                &[("tag", name), ("remote", remote)],
            ),
            &["push", remote, "--delete", &format!("refs/tags/{name}")],
        ));
    }
}
