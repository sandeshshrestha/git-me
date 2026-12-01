use std::borrow::Cow;
use std::collections::BTreeSet;

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, pos2, vec2};

use super::details::status_color;
use super::{Action, Dialog, Repo, git_action};
use crate::git::{Diff, DiffTarget, LineKind, RepoState};

const LINE: f32 = 18.0;
const STAGE: &[&str] = &["apply", "--cached", "--recount", "--whitespace=nowarn", "-"];
const UNSTAGE: &[&str] = &[
    "apply",
    "--cached",
    "--reverse",
    "--recount",
    "--whitespace=nowarn",
    "-",
];
const DISCARD: &[&str] = &["apply", "--reverse", "--recount", "--whitespace=nowarn", "-"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Stage,
    Unstage,
    ReadOnly,
}

fn patch_action(diff: &Diff, picked: &BTreeSet<usize>, mode: Mode, discard: bool) -> Option<Action> {
    let reverse = discard || mode == Mode::Unstage;
    let patch = diff.patch(|i| picked.contains(&i), reverse)?;
    let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Some(match (mode, discard) {
        (_, true) => Action::Dialog(Dialog::Confirm {
            text: "Discard the selected changes from your working copy? This can't be undone.".into(),
            args: args(DISCARD),
            input: Some(patch),
        }),
        (Mode::Unstage, false) => Action::Patch(args(UNSTAGE), patch),
        _ => Action::Patch(args(STAGE), patch),
    })
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "line" } else { "lines" }
}

pub fn show(ui: &mut egui::Ui, repo: &mut Repo, acts: &mut Vec<Action>) {
    let Repo {
        diff: open,
        picked,
        anchor,
        snap,
        ..
    } = repo;
    let rebasing = snap.state == RepoState::Rebasing;
    let Some((target, diff)) = open.as_ref() else { return };
    let file = target.file();
    let patchable = matches!(diff, Some(Ok(d)) if d.patchable);
    let mode = match target {
        DiffTarget::Unstaged(f) if patchable && f.code != '?' && f.code != 'U' => Mode::Stage,
        DiffTarget::Staged(f) if patchable && f.old_path.is_none() => Mode::Unstage,
        _ => Mode::ReadOnly,
    };

    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(file.code.to_string())
                        .monospace()
                        .strong()
                        .color(status_color(file.code)),
                );
                ui.label(RichText::new(&file.path).strong());
                ui.weak(match target {
                    DiffTarget::Commit { hash, .. } => super::short(hash).to_string(),
                    DiffTarget::Staged(_) => "staged".into(),
                    DiffTarget::Unstaged(_) => "unstaged".into(),
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").on_hover_text("Esc").clicked() {
                        acts.push(Action::CloseDiff);
                    }
                    if let (Some(Ok(diff)), false) = (diff, picked.is_empty()) {
                        let n = picked.len();
                        if ui.button("Clear").clicked() {
                            picked.clear();
                        }
                        if mode == Mode::Stage && ui.button(format!("Discard {n} {}", plural(n))).clicked() {
                            acts.extend(patch_action(diff, picked, mode, true));
                        }
                        let label = if mode == Mode::Unstage { "Unstage" } else { "Stage" };
                        if ui.button(format!("{label} {n} {}", plural(n))).clicked() {
                            acts.extend(patch_action(diff, picked, mode, false));
                        }
                        return;
                    }
                    match target {
                        DiffTarget::Unstaged(f) if f.code == 'U' => {
                            let path = f.path.as_str();
                            if ui
                                .button("Mark resolved")
                                .on_hover_text("Stage the file as resolved")
                                .clicked()
                            {
                                acts.push(git_action(&["add", "--", path]));
                            }
                            if ui
                                .button("Use theirs")
                                .on_hover_text(if rebasing {
                                    "Keep the version from your commit being replayed"
                                } else {
                                    "Take the incoming version"
                                })
                                .clicked()
                            {
                                acts.push(git_action(&["checkout", "--theirs", "--", path]));
                            }
                            if ui
                                .button("Use ours")
                                .on_hover_text(if rebasing {
                                    "Keep the version from the branch you're rebasing onto"
                                } else {
                                    "Keep the current branch's version"
                                })
                                .clicked()
                            {
                                acts.push(git_action(&["checkout", "--ours", "--", path]));
                            }
                        }
                        DiffTarget::Unstaged(f) if ui.button("Stage file").clicked() => {
                            acts.push(git_action(&["add", "--", &f.path]));
                        }
                        DiffTarget::Staged(f) if ui.button("Unstage file").clicked() => {
                            let mut args = vec!["reset", "-q", "--"];
                            args.extend(f.old_path.as_deref());
                            args.push(&f.path);
                            acts.push(git_action(&args));
                        }
                        _ => {}
                    }
                    if ui.button("Open file").clicked() {
                        acts.push(Action::OpenFile(file.path.clone()));
                    }
                    if file.code != '?' {
                        if file.code != 'D' && ui.button("Blame").clicked() {
                            let rev = match target {
                                DiffTarget::Commit { hash, .. } => Some(hash.clone()),
                                _ => None,
                            };
                            acts.push(Action::Blame(file.path.clone(), rev));
                        }
                        if ui.button("History").clicked() {
                            acts.push(Action::FileHistory(file.path.clone()));
                        }
                    }
                });
            });
        });
    ui.separator();

    match diff {
        None => {
            ui.centered_and_justified(|ui| ui.spinner());
        }
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        Some(Ok(diff)) => body(ui, diff, mode, picked, anchor, acts),
    }
}

fn body(
    ui: &mut egui::Ui,
    diff: &Diff,
    mode: Mode,
    picked: &mut BTreeSet<usize>,
    anchor: &mut Option<usize>,
    acts: &mut Vec<Action>,
) {
    if let Some(note) = &diff.note
        && diff.lines.is_empty()
    {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| ui.weak(note));
        return;
    }
    let font = FontId::monospace(12.5);
    let char_w = ui
        .painter()
        .layout_no_wrap("0000000000".into(), font.clone(), Color32::WHITE)
        .size()
        .x
        / 10.0;
    let gutter = char_w * 12.0 + 24.0;
    let width = (gutter + (diff.width as f32 + 2.0) * char_w).max(ui.available_width());

    let dark = ui.visuals().dark_mode;
    let add_bg = if dark {
        Color32::from_rgba_unmultiplied(46, 160, 67, 40)
    } else {
        Color32::from_rgb(220, 245, 220)
    };
    let del_bg = if dark {
        Color32::from_rgba_unmultiplied(248, 81, 73, 40)
    } else {
        Color32::from_rgb(252, 225, 225)
    };
    let hunk_bg = if dark {
        Color32::from_rgba_unmultiplied(106, 169, 240, 18)
    } else {
        Color32::from_rgb(232, 240, 252)
    };
    let hunk_fg = Color32::from_rgb(106, 169, 240);
    let ours_bg = Color32::from_rgb(94, 174, 255).gamma_multiply(if dark { 0.16 } else { 0.22 });
    let theirs_bg = Color32::from_rgb(166, 128, 255).gamma_multiply(if dark { 0.16 } else { 0.22 });
    let marker_bg = Color32::from_rgb(255, 159, 67).gamma_multiply(if dark { 0.14 } else { 0.25 });
    let marker_fg = if dark {
        Color32::from_rgb(255, 190, 120)
    } else {
        Color32::from_rgb(160, 80, 0)
    };
    let picked_add = Color32::from_rgb(46, 160, 67);
    let picked_del = Color32::from_rgb(248, 81, 73);
    let text = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();

    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .auto_shrink(false)
        .id_salt("diff")
        .show_rows(ui, LINE, diff.lines.len(), |ui, range| {
            for i in range {
                let line = &diff.lines[i];
                let selectable = mode != Mode::ReadOnly && matches!(line.kind, LineKind::Add | LineKind::Del);
                let sense = if selectable { Sense::click() } else { Sense::hover() };
                let (rect, resp) = ui.allocate_exact_size(vec2(width, LINE), sense);
                let is_picked = picked.contains(&i);
                let painter = ui.painter_at(rect);
                let (bg, sign, color) = match line.kind {
                    LineKind::Add => (Some(add_bg), "+", text),
                    LineKind::Del => (Some(del_bg), "-", text),
                    LineKind::Hunk => (Some(hunk_bg), "", hunk_fg),
                    LineKind::Note => (None, "", weak),
                    LineKind::Context => (None, "", text),
                    LineKind::Ours => (Some(ours_bg), "", text),
                    LineKind::Theirs => (Some(theirs_bg), "", text),
                    LineKind::Marker => (Some(marker_bg), "", marker_fg),
                };
                if let Some(bg) = bg {
                    painter.rect_filled(rect, 0.0, bg);
                }
                if is_picked || (selectable && resp.hovered()) {
                    let accent = if line.kind == LineKind::Add {
                        picked_add
                    } else {
                        picked_del
                    };
                    let alpha = if is_picked { 0.35 } else { 0.12 };
                    painter.rect_filled(rect, 0.0, accent.gamma_multiply(alpha));
                    if is_picked {
                        painter.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, LINE)), 0.0, accent);
                    }
                }
                let cy = rect.center().y;
                let number = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
                painter.text(
                    pos2(rect.left() + char_w * 5.0, cy),
                    Align2::RIGHT_CENTER,
                    number(line.old),
                    font.clone(),
                    weak,
                );
                painter.text(
                    pos2(rect.left() + char_w * 11.0, cy),
                    Align2::RIGHT_CENTER,
                    number(line.new),
                    font.clone(),
                    weak,
                );
                painter.text(
                    pos2(rect.left() + char_w * 12.0 + 6.0, cy),
                    Align2::LEFT_CENTER,
                    sign,
                    font.clone(),
                    weak,
                );
                let content = line.text();
                let content: Cow<str> = if content.contains('\t') {
                    content.replace('\t', "    ").into()
                } else {
                    content.into()
                };
                let text_rect = Rect::from_min_max(pos2(rect.left() + gutter, rect.top()), rect.max);
                painter.with_clip_rect(text_rect).text(
                    pos2(text_rect.left(), cy),
                    Align2::LEFT_CENTER,
                    content,
                    font.clone(),
                    color,
                );

                let resp = if selectable {
                    resp.on_hover_text("Click to select this line, Shift-click to select a range")
                } else {
                    resp
                };
                if selectable && resp.clicked() {
                    let shift = ui.input(|input| input.modifiers.shift);
                    match *anchor {
                        Some(start) if shift => {
                            let (a, b) = (start.min(i), start.max(i));
                            picked.extend(
                                (a..=b).filter(|&j| matches!(diff.lines[j].kind, LineKind::Add | LineKind::Del)),
                            );
                        }
                        _ => {
                            if !picked.remove(&i) {
                                picked.insert(i);
                            }
                        }
                    }
                    *anchor = Some(i);
                }

                if line.kind == LineKind::Hunk && mode != Mode::ReadOnly {
                    let end = diff.lines[i + 1..]
                        .iter()
                        .position(|l| l.kind == LineKind::Hunk)
                        .map_or(diff.lines.len(), |p| i + 1 + p);
                    let hunk: BTreeSet<usize> = (i + 1..end).collect();
                    let mut right = ui.clip_rect().right() - 6.0;
                    let mut button = |ui: &mut egui::Ui, label: &str| {
                        let rect =
                            Rect::from_min_max(pos2(right - 96.0, rect.top() + 1.0), pos2(right, rect.bottom() - 1.0));
                        right -= 102.0;
                        ui.put(rect, egui::Button::new(RichText::new(label).size(11.5)))
                            .clicked()
                    };
                    let label = if mode == Mode::Unstage {
                        "Unstage hunk"
                    } else {
                        "Stage hunk"
                    };
                    if button(ui, label) {
                        acts.extend(patch_action(diff, &hunk, mode, false));
                    }
                    if mode == Mode::Stage && button(ui, "Discard hunk") {
                        acts.extend(patch_action(diff, &hunk, mode, true));
                    }
                }
            }
        });
}
