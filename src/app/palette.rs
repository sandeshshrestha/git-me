use std::path::PathBuf;

use eframe::egui::{self, Align2, Key, Modifiers, RichText, Sense, vec2};

use super::sidebar::{checkout_remote, remote_of};
use super::{Action, Palette, git_action, tilde};
use crate::git::{Ref, RefKind, Snapshot};
use crate::i18n::{tr, trf};

fn matches(text: &str, terms: &[String]) -> bool {
    let text = text.to_lowercase();
    terms.iter().all(|t| text.contains(t.as_str()))
}

enum Choice<'a> {
    Branch(&'a Ref),
    Repo(&'a PathBuf, bool),
}

pub fn show(
    ctx: &egui::Context,
    palette: &mut Option<Palette>,
    snap: Option<&Snapshot>,
    recent: &[PathBuf],
    found: Option<&[PathBuf]>,
    acts: &mut Vec<Action>,
) {
    let Some(state) = palette else { return };
    let terms: Vec<String> = state.query.split_whitespace().map(str::to_lowercase).collect();
    let mut items: Vec<Choice> = Vec::new();
    if let Some(snap) = snap {
        let local = |name: &str| snap.refs.iter().any(|r| r.kind == RefKind::Local && r.name == name);
        let branches = snap.refs.iter().filter(|r| match r.kind {
            RefKind::Local => snap.branch.as_deref() != Some(r.name.as_str()),
            RefKind::Remote => remote_of(snap, r).is_some_and(|m| !local(&r.name[m.len() + 1..])),
            RefKind::Tag => false,
        });
        items.extend(
            branches
                .filter(|r| matches(&r.name, &terms))
                .take(8)
                .map(Choice::Branch),
        );
    }
    let repos = recent
        .iter()
        .map(|p| (p, true))
        .chain(
            found
                .unwrap_or_default()
                .iter()
                .filter(|p| !recent.contains(p))
                .map(|p| (p, false)),
        )
        .filter(|(p, _)| matches(&tilde(p), &terms));
    items.extend(repos.take(8).map(|(p, r)| Choice::Repo(p, r)));
    let browse = items.len();
    state.selected = state.selected.min(browse);

    let (up, down, enter) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::Enter),
        )
    });
    if up {
        state.selected = state.selected.saturating_sub(1);
    }
    if down && state.selected < browse {
        state.selected += 1;
    }
    let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    let choose = |choice: &Choice| match (choice, snap) {
        (Choice::Branch(r), Some(snap)) if r.kind == RefKind::Remote => {
            let remote = remote_of(snap, r).unwrap_or_default();
            vec![
                Action::Jump(r.target.clone()),
                checkout_remote(snap, r, &format!("{remote}/")),
            ]
        }
        (Choice::Branch(r), _) => vec![Action::Jump(r.target.clone()), git_action(&["switch", &r.name])],
        (Choice::Repo(path, _), _) => vec![Action::OpenRepo((*path).clone())],
    };
    let mut chosen = enter.then(|| items.get(state.selected).map_or(vec![Action::PickRepo], choose));

    let id = egui::Id::unique("palette");
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, 80.0));
    let resp = egui::Modal::new(id).area(area).show(ctx, |ui| {
        ui.set_width(560.0);
        ui.style_mut().interaction.selectable_labels = false;
        let input = ui.add(
            egui::TextEdit::singleline(&mut state.query)
                .hint_text(if snap.is_some() {
                    tr("Search branches and repositories")
                } else {
                    tr("Search repositories")
                })
                .desired_width(f32::INFINITY)
                .font(egui::TextStyle::Heading),
        );
        if !input.has_focus() {
            input.request_focus();
        }
        ui.add_space(6.0);
        for (i, choice) in items.iter().enumerate() {
            let (name, location, tag) = match choice {
                Choice::Branch(r) => (
                    r.name.clone(),
                    String::new(),
                    if r.kind == RefKind::Local {
                        tr("branch")
                    } else {
                        tr("remote branch")
                    },
                ),
                Choice::Repo(path, recent) => (
                    path.file_name()
                        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into()),
                    tilde(path),
                    if *recent { tr("recent") } else { "" },
                ),
            };
            let selected = i == state.selected;
            let resp = ui
                .horizontal(|ui| {
                    ui.set_min_width(ui.available_width());
                    let mut title = RichText::new(name).strong();
                    let mut location = RichText::new(location).size(12.0);
                    if selected {
                        title = title.color(ui.visuals().selection.stroke.color);
                        location = location.color(ui.visuals().selection.stroke.color);
                    } else {
                        location = location.color(ui.visuals().weak_text_color());
                    }
                    ui.label(title);
                    ui.label(location);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak(tag);
                    });
                })
                .response
                .interact(Sense::click());
            if selected {
                ui.painter().rect_filled(
                    resp.rect.expand(3.0),
                    3.0,
                    ui.visuals().selection.bg_fill.gamma_multiply(0.5),
                );
            }
            if moved && resp.hovered() {
                state.selected = i;
            }
            if resp.clicked() {
                chosen = Some(choose(choice));
            }
        }
        let selected = state.selected == browse;
        let resp = ui
            .horizontal(|ui| {
                ui.set_min_width(ui.available_width());
                let mut text = RichText::new(tr("Browse for a folder…"));
                if selected {
                    text = text.color(ui.visuals().selection.stroke.color);
                }
                ui.label(text);
                ui.weak(tr("for repositories outside your home folder or deeper than 4 levels"));
            })
            .response
            .interact(Sense::click());
        if selected {
            ui.painter().rect_filled(
                resp.rect.expand(3.0),
                3.0,
                ui.visuals().selection.bg_fill.gamma_multiply(0.5),
            );
        }
        if moved && resp.hovered() {
            state.selected = browse;
        }
        if resp.clicked() {
            chosen = Some(vec![Action::PickRepo]);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.weak(tr("Up/Down select · Enter open · Esc close"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match found {
                Some(found) => ui.weak(trf(
                    "Found {count} repositories",
                    &[("count", &found.len().to_string())],
                )),
                None => {
                    ui.spinner();
                    ui.weak(tr("Searching your home folder…"))
                }
            });
        });
    });

    if let Some(actions) = chosen {
        acts.extend(actions);
        *palette = None;
    } else if resp.should_close() {
        *palette = None;
    }
}
