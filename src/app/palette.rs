use std::path::PathBuf;

use eframe::egui::{self, Align2, Key, Modifiers, RichText, Sense, vec2};

use super::sidebar::{checkout_remote, remote_of};
use super::{Action, Palette, git_action, tilde};
use crate::git::{Ref, RefKind, Snapshot};
use crate::i18n::{tr, trf};

fn cost(text: &str, terms: &[Vec<char>]) -> Option<usize> {
    let text: Vec<char> = text.to_lowercase().chars().collect();
    terms.iter().map(|term| term_cost(&text, term)).sum()
}

fn term_cost(text: &[char], term: &[char]) -> Option<usize> {
    let mut found = None;
    for (at, window) in text.windows(term.len()).enumerate() {
        if window == term {
            if at == 0 || !text[at - 1].is_alphanumeric() {
                return Some(0);
            }
            found = Some(1);
        }
    }
    if found.is_some() {
        return found;
    }
    let mut runs = 0;
    let mut at = 0;
    let mut last = None;
    for &c in term {
        let Some(offset) = text[at..].iter().position(|&t| t == c) else {
            runs = 0;
            break;
        };
        let hit = at + offset;
        if last.is_none_or(|l| l + 1 != hit) {
            runs += 1;
        }
        last = Some(hit);
        at = hit + 1;
    }
    if runs > 0 {
        return Some(1 + runs);
    }
    let allowed = match term.len() {
        0..4 => return None,
        4..8 => 1,
        _ => 2,
    };
    // Edit distance of the term to the closest part of the text, counting a swap of two letters as one
    // edit and skipping separators in the text for free.
    let n = term.len();
    let mut before: Vec<usize> = (0..=n).collect();
    let mut prev = before.clone();
    let mut best = n;
    for j in 1..=text.len() {
        let mut col = vec![0; n + 1];
        for i in 1..=n {
            col[i] = (prev[i] + usize::from(text[j - 1].is_alphanumeric()))
                .min(col[i - 1] + 1)
                .min(prev[i - 1] + usize::from(term[i - 1] != text[j - 1]));
            if i > 1 && j > 1 && term[i - 1] == text[j - 2] && term[i - 2] == text[j - 1] {
                col[i] = col[i].min(before[i - 2] + 1);
            }
        }
        best = best.min(col[n]);
        before = std::mem::replace(&mut prev, col);
    }
    (best <= allowed).then_some(100 + best)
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
    let terms: Vec<Vec<char>> = state
        .query
        .split_whitespace()
        .map(|t| t.to_lowercase().chars().collect())
        .collect();
    let mut items: Vec<(usize, Choice)> = Vec::new();
    if let Some(snap) = snap {
        let local = |name: &str| snap.refs.iter().any(|r| r.kind == RefKind::Local && r.name == name);
        let branches = snap.refs.iter().filter(|r| match r.kind {
            RefKind::Local => snap.branch.as_deref() != Some(r.name.as_str()),
            RefKind::Remote => remote_of(snap, r).is_some_and(|m| !local(&r.name[m.len() + 1..])),
            RefKind::Tag => false,
        });
        let mut branches: Vec<(usize, Choice)> = branches
            .filter_map(|r| Some((cost(&r.name, &terms)?, Choice::Branch(r))))
            .collect();
        branches.sort_by_key(|(cost, _)| *cost);
        items.extend(branches.into_iter().take(8));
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
        .filter_map(|(p, r)| {
            let name = p.file_name().map(|n| cost(&n.to_string_lossy(), &terms));
            let path = cost(&tilde(p), &terms).map(|c| c + 1);
            let best = name.flatten().into_iter().chain(path).min()?;
            Some((best, Choice::Repo(p, r)))
        });
    let mut repos: Vec<(usize, Choice)> = repos.collect();
    repos.sort_by_key(|(cost, _)| *cost);
    items.extend(repos.into_iter().take(8));
    items.sort_by_key(|(cost, _)| *cost);
    let items: Vec<Choice> = items.into_iter().map(|(_, choice)| choice).collect();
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
        if input.changed() {
            state.selected = 0;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(query: &str, text: &str) -> Option<usize> {
        let terms: Vec<Vec<char>> = query.split_whitespace().map(|t| t.chars().collect()).collect();
        cost(text, &terms)
    }

    #[test]
    fn closer_matches_rank_higher_and_small_typos_still_match() {
        assert_eq!(rank("inv", "inventory"), Some(0));
        assert_eq!(rank("vent", "inventory"), Some(1));
        assert_eq!(rank("gitme", "git-me"), Some(3));
        assert_eq!(rank("invnto", "inventory"), Some(3));
        assert_eq!(rank("wshsts shrd", "wshsim-wshsts-shared"), Some(4));
        assert_eq!(rank("ivn", "inventory"), Some(4));
        assert_eq!(rank("ivnentory", "inventory"), Some(101));
        assert_eq!(rank("invetnory", "inventory"), Some(101));
        assert_eq!(rank("cart", "inventory"), None);
    }
}
