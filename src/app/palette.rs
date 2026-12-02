use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Key, Modifiers, RichText, Sense, vec2};

use super::{Action, Palette, tilde};
use crate::i18n::{tr, trf};

fn matches(path: &Path, terms: &[String]) -> bool {
    let text = tilde(path).to_lowercase();
    terms.iter().all(|t| text.contains(t.as_str()))
}

pub fn show(
    ctx: &egui::Context,
    palette: &mut Option<Palette>,
    recent: &[PathBuf],
    found: Option<&[PathBuf]>,
    acts: &mut Vec<Action>,
) {
    let Some(state) = palette else { return };
    let terms: Vec<String> = state.query.split_whitespace().map(str::to_lowercase).collect();
    let mut items: Vec<(&PathBuf, bool)> = recent
        .iter()
        .filter(|p| matches(p, &terms))
        .map(|p| (p, true))
        .collect();
    for path in found.unwrap_or_default() {
        if !recent.contains(path) && matches(path, &terms) {
            items.push((path, false));
        }
    }
    let shown = items.len().min(12);
    let browse = shown;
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
    let mut chosen = enter.then(|| match items.get(state.selected) {
        Some((path, _)) if state.selected < browse => Action::OpenRepo((*path).clone()),
        _ => Action::PickRepo,
    });

    let id = egui::Id::unique("palette");
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, 80.0));
    let resp = egui::Modal::new(id).area(area).show(ctx, |ui| {
        ui.set_width(560.0);
        ui.style_mut().interaction.selectable_labels = false;
        let input = ui.add(
            egui::TextEdit::singleline(&mut state.query)
                .hint_text(tr("Search repositories"))
                .desired_width(f32::INFINITY)
                .font(egui::TextStyle::Heading),
        );
        if !input.has_focus() {
            input.request_focus();
        }
        ui.add_space(6.0);
        for (i, (path, is_recent)) in items.iter().take(shown).enumerate() {
            let name = path
                .file_name()
                .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
            let selected = i == state.selected;
            let resp = ui
                .horizontal(|ui| {
                    ui.set_min_width(ui.available_width());
                    let mut title = RichText::new(name).strong();
                    let mut location = RichText::new(tilde(path)).size(12.0);
                    if selected {
                        title = title.color(ui.visuals().selection.stroke.color);
                        location = location.color(ui.visuals().selection.stroke.color);
                    } else {
                        location = location.color(ui.visuals().weak_text_color());
                    }
                    ui.label(title);
                    ui.label(location);
                    if *is_recent {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(tr("recent"));
                        });
                    }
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
                chosen = Some(Action::OpenRepo((*path).clone()));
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
            chosen = Some(Action::PickRepo);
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

    if let Some(action) = chosen {
        acts.push(action);
        *palette = None;
    } else if resp.should_close() {
        *palette = None;
    }
}
