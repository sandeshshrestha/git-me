use std::borrow::Cow;
use std::collections::BTreeSet;

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, pos2, vec2};

use super::details::status_color;
use super::{Action, Dialog, Repo, git_action, icons};
use crate::git::{Conflicts, Diff, DiffLine, DiffTarget, LineKind, RepoState};
use crate::i18n::{tr, trf};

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
            text: tr("Discard the selected changes from your working copy? This can't be undone.").into(),
            args: args(DISCARD),
            input: Some(patch),
        }),
        (Mode::Unstage, false) => Action::Patch(args(UNSTAGE), patch),
        _ => Action::Patch(args(STAGE), patch),
    })
}

pub fn show(ui: &mut egui::Ui, repo: &mut Repo, split: bool, acts: &mut Vec<Action>) {
    let Repo {
        diff: open,
        picked,
        anchor,
        snap,
        busy,
        path: repo_path,
        ..
    } = repo;
    let busy = busy.is_some();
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
        .inner_margin(egui::Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.scope(|ui| {
                        if icons::button(ui, true, icons::close)
                            .on_hover_text(tr("Close  (Esc)"))
                            .clicked()
                        {
                            acts.push(Action::CloseDiff);
                        }
                        let image = matches!(diff, Some(Ok(d)) if d.images.is_some());
                        let can_split = matches!(diff, Some(Ok(d)) if !d.combined && d.images.is_none());
                        if can_split {
                            let tip = if split {
                                tr("Show changes in one column")
                            } else {
                                tr("Show old and new side by side")
                            };
                            let icon = |p: &egui::Painter, c, color| icons::columns(p, c, color, !split);
                            if icons::button(ui, true, icon).on_hover_text(tip).clicked() {
                                acts.push(Action::SetSplit(!split));
                            }
                        }
                        if let (Some(Ok(diff)), false) = (diff, picked.is_empty())
                            && diff.conflicts.is_none()
                        {
                            let n = picked.len();
                            let count = n.to_string();
                            let count = [("count", count.as_str())];
                            let lines = |one: &str, many: String| if n == 1 { one.to_string() } else { many };
                            if ui.button(tr("Clear")).clicked() {
                                picked.clear();
                            }
                            if mode == Mode::Stage
                                && ui
                                    .button(lines(tr("Discard 1 line"), trf("Discard {count} lines", &count)))
                                    .clicked()
                            {
                                acts.extend(patch_action(diff, picked, mode, true));
                            }
                            let label = if mode == Mode::Unstage {
                                lines(tr("Unstage 1 line"), trf("Unstage {count} lines", &count))
                            } else {
                                lines(tr("Stage 1 line"), trf("Stage {count} lines", &count))
                            };
                            if ui.button(label).clicked() {
                                acts.extend(patch_action(diff, picked, mode, false));
                            }
                            return;
                        }
                        match target {
                            DiffTarget::Unstaged(f) if f.code == 'U' => {
                                let path = f.path.as_str();
                                if ui
                                    .button(tr("Mark resolved"))
                                    .on_hover_text(tr("Stage the file as resolved"))
                                    .clicked()
                                {
                                    acts.push(git_action(&["add", "--", path]));
                                }
                                if ui
                                    .button(tr("Use theirs"))
                                    .on_hover_text(if rebasing {
                                        tr("Keep the version from your commit being replayed")
                                    } else {
                                        tr("Take the incoming version")
                                    })
                                    .clicked()
                                {
                                    acts.push(git_action(&["checkout", "--theirs", "--", path]));
                                }
                                if ui
                                    .button(tr("Use ours"))
                                    .on_hover_text(if rebasing {
                                        tr("Keep the version from the branch you're rebasing onto")
                                    } else {
                                        tr("Keep the current branch's version")
                                    })
                                    .clicked()
                                {
                                    acts.push(git_action(&["checkout", "--ours", "--", path]));
                                }
                            }
                            DiffTarget::Unstaged(f) if ui.button(tr("Stage file")).clicked() => {
                                acts.push(git_action(&["add", "--", &f.path]));
                            }
                            DiffTarget::Staged(f) if ui.button(tr("Unstage file")).clicked() => {
                                let mut args = vec!["reset", "-q", "--"];
                                args.extend(f.old_path.as_deref());
                                args.push(&f.path);
                                acts.push(git_action(&args));
                            }
                            _ => {}
                        }
                        let module = snap.submodules.iter().find(|m| m.path == file.path);
                        match module {
                            Some(m) if m.ready => {
                                if icons::button(ui, true, icons::open_tab)
                                    .on_hover_text(tr("Open in new tab"))
                                    .clicked()
                                {
                                    acts.push(Action::OpenRepo(repo_path.join(&m.path)));
                                }
                            }
                            Some(m) => {
                                if ui.button(tr("Initialize")).clicked() {
                                    acts.push(git_action(&["submodule", "update", "--init", "--", &m.path]));
                                }
                            }
                            None => {
                                if icons::button(ui, true, icons::file)
                                    .on_hover_text(tr("Open file"))
                                    .clicked()
                                {
                                    acts.push(Action::OpenFile(file.path.clone()));
                                }
                            }
                        }
                        if file.code != '?' {
                            if module.is_none()
                                && file.code != 'D'
                                && !image
                                && icons::button(ui, true, icons::blame)
                                    .on_hover_text(tr("Blame"))
                                    .clicked()
                            {
                                let rev = match target {
                                    DiffTarget::Commit { hash, .. } | DiffTarget::Range { to: hash, .. } => {
                                        Some(hash.clone())
                                    }
                                    _ => None,
                                };
                                acts.push(Action::Blame(file.path.clone(), rev));
                            }
                            if icons::button(ui, true, icons::clock)
                                .on_hover_text(tr("History"))
                                .clicked()
                            {
                                acts.push(Action::FileHistory(file.path.clone()));
                            }
                        }
                    });
                    match target {
                        DiffTarget::Commit { .. } => {}
                        DiffTarget::Range { from, to, .. } => {
                            ui.weak(trf(
                                "{from} to {to}",
                                &[("from", super::short(from)), ("to", super::short(to))],
                            ));
                        }
                        DiffTarget::Staged(_) => {
                            ui.weak(tr("staged"));
                        }
                        DiffTarget::Unstaged(_) => {
                            ui.weak(tr("unstaged"));
                        }
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(file.code.to_string())
                                .monospace()
                                .strong()
                                .color(status_color(file.code)),
                        );
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let room = ui.available_width();
                        let fits = |text: &str| {
                            ui.painter()
                                .layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER)
                                .size()
                                .x
                                <= room
                        };
                        let path = if fits(&file.path) {
                            file.path.clone()
                        } else {
                            file.path
                                .match_indices('/')
                                .map(|(i, _)| format!("…{}", &file.path[i..]))
                                .find(|p| fits(p))
                                .unwrap_or_else(|| format!("…/{}", file.path.rsplit('/').next().unwrap_or_default()))
                        };
                        ui.label(RichText::new(path).strong()).on_hover_text(&file.path);
                    });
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
        Some(Ok(diff)) => match &diff.conflicts {
            Some(conflicts) => conflict_body(ui, conflicts, &file.path, busy, picked, anchor, acts),
            None => body(ui, diff, mode, split, picked, anchor, acts),
        },
    }
}

struct Colors {
    add: Color32,
    del: Color32,
    hunk: Color32,
    hunk_fg: Color32,
    ours: Color32,
    theirs: Color32,
    marker: Color32,
    marker_fg: Color32,
    strong_add: Color32,
    strong_del: Color32,
    text: Color32,
    weak: Color32,
    empty: Color32,
}

impl Colors {
    fn new(ui: &egui::Ui) -> Self {
        let dark = ui.visuals().dark_mode;
        let pick = |dark_color: Color32, light: Color32| if dark { dark_color } else { light };
        Self {
            add: pick(
                Color32::from_rgba_unmultiplied(46, 160, 67, 40),
                Color32::from_rgb(220, 245, 220),
            ),
            del: pick(
                Color32::from_rgba_unmultiplied(248, 81, 73, 40),
                Color32::from_rgb(252, 225, 225),
            ),
            hunk: pick(
                Color32::from_rgba_unmultiplied(106, 169, 240, 18),
                Color32::from_rgb(232, 240, 252),
            ),
            hunk_fg: Color32::from_rgb(106, 169, 240),
            ours: Color32::from_rgb(94, 174, 255).gamma_multiply(if dark { 0.16 } else { 0.22 }),
            theirs: Color32::from_rgb(166, 128, 255).gamma_multiply(if dark { 0.16 } else { 0.22 }),
            marker: Color32::from_rgb(255, 159, 67).gamma_multiply(if dark { 0.14 } else { 0.25 }),
            marker_fg: pick(Color32::from_rgb(255, 190, 120), Color32::from_rgb(160, 80, 0)),
            strong_add: Color32::from_rgb(46, 160, 67),
            strong_del: Color32::from_rgb(248, 81, 73),
            text: ui.visuals().text_color(),
            weak: ui.visuals().weak_text_color(),
            empty: ui.visuals().faint_bg_color,
        }
    }

    fn style(&self, kind: LineKind) -> (Option<Color32>, &'static str, Color32) {
        match kind {
            LineKind::Add => (Some(self.add), "+", self.text),
            LineKind::Del => (Some(self.del), "-", self.text),
            LineKind::Hunk => (Some(self.hunk), "", self.hunk_fg),
            LineKind::Note => (None, "", self.weak),
            LineKind::Context => (None, "", self.text),
            LineKind::Ours => (Some(self.ours), "", self.text),
            LineKind::Theirs => (Some(self.theirs), "", self.text),
            LineKind::Marker => (Some(self.marker), "", self.marker_fg),
        }
    }

    fn accent(&self, kind: LineKind) -> Color32 {
        if kind == LineKind::Add {
            self.strong_add
        } else {
            self.strong_del
        }
    }
}

fn expand(text: &str) -> Cow<'_, str> {
    if text.contains('\t') {
        text.replace('\t', "    ").into()
    } else {
        text.into()
    }
}

fn draw_text(painter: &egui::Painter, x: f32, cy: f32, line: &DiffLine, font: &FontId, color: Color32, emph: Color32) {
    let text = line.text();
    let Some((start, end)) = line.changed else {
        painter.text(pos2(x, cy), Align2::LEFT_CENTER, expand(text), font.clone(), color);
        return;
    };
    let chars: Vec<char> = text.chars().collect();
    let parts = [(0, start, false), (start, end, true), (end, chars.len(), false)];
    let mut x = x;
    for (from, to, strong) in parts {
        let part: String = chars[from..to].iter().collect();
        let galley = painter.layout_no_wrap(expand(&part).into_owned(), font.clone(), color);
        let size = galley.size();
        if strong && size.x > 0.0 {
            let area = Rect::from_min_size(pos2(x, cy - LINE / 2.0 + 1.0), vec2(size.x, LINE - 2.0));
            painter.rect_filled(area, 2.0, emph);
        }
        painter.galley(pos2(x, cy - size.y / 2.0), galley, color);
        x += size.x;
    }
}

fn pick_line(ui: &egui::Ui, diff: &Diff, i: usize, picked: &mut BTreeSet<usize>, anchor: &mut Option<usize>) {
    let shift = ui.input(|input| input.modifiers.shift);
    match *anchor {
        Some(start) if shift => {
            let (a, b) = (start.min(i), start.max(i));
            picked.extend((a..=b).filter(|&j| matches!(diff.lines[j].kind, LineKind::Add | LineKind::Del)));
        }
        _ => {
            if !picked.remove(&i) {
                picked.insert(i);
            }
        }
    }
    *anchor = Some(i);
}

fn hunk_buttons(ui: &mut egui::Ui, rect: Rect, diff: &Diff, i: usize, mode: Mode, acts: &mut Vec<Action>) -> f32 {
    let mut right = ui.clip_rect().right() - 6.0;
    if mode == Mode::ReadOnly {
        return right;
    }
    let end = diff.lines[i + 1..]
        .iter()
        .position(|l| l.kind == LineKind::Hunk)
        .map_or(diff.lines.len(), |p| i + 1 + p);
    let hunk: BTreeSet<usize> = (i + 1..end).collect();
    let mut button = |ui: &mut egui::Ui, label: &str| {
        let area = Rect::from_min_max(pos2(right - 96.0, rect.top() + 1.0), pos2(right, rect.bottom() - 1.0));
        right -= 102.0;
        ui.put(area, egui::Button::new(RichText::new(label).size(11.5)))
            .clicked()
    };
    let label = if mode == Mode::Unstage {
        tr("Unstage hunk")
    } else {
        tr("Stage hunk")
    };
    if button(ui, label) {
        acts.extend(patch_action(diff, &hunk, mode, false));
    }
    if mode == Mode::Stage && button(ui, tr("Discard hunk")) {
        acts.extend(patch_action(diff, &hunk, mode, true));
    }
    right
}

fn char_width(ui: &egui::Ui, font: &FontId) -> f32 {
    ui.painter()
        .layout_no_wrap("0000000000".into(), font.clone(), Color32::WHITE)
        .size()
        .x
        / 10.0
}

fn image_pair(ui: &mut egui::Ui, images: &[Option<egui::TextureHandle>; 2]) {
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(10.0);
        ui.columns(2, |columns| {
            for (ui, (title, image)) in columns.iter_mut().zip([tr("Before"), tr("After")].iter().zip(images)) {
                ui.vertical_centered(|ui| {
                    ui.weak(*title);
                    ui.add_space(6.0);
                    let Some(texture) = image else {
                        ui.weak(tr("Not in this version"));
                        return;
                    };
                    let size = texture.resolution_vec2();
                    let scale = ((ui.available_width() - 20.0) / size.x).min(1.0);
                    let (rect, _) = ui.allocate_exact_size(size * scale, egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                    egui::Image::new(texture).paint_at(ui, rect);
                    ui.add_space(4.0);
                    ui.weak(format!("{} x {} px", size.x, size.y));
                });
            }
        });
    });
}

enum ConflictRow {
    Gap,
    Head(usize),
    Side(usize, LineKind),
    Line(usize, LineKind),
}

fn conflict_rows(conflicts: &Conflicts) -> Vec<ConflictRow> {
    let blocks = &conflicts.blocks;
    let mut rows = Vec::new();
    let mut shown = 0;
    for (k, b) in blocks.iter().enumerate() {
        let from = b.start.saturating_sub(3).max(shown);
        if from > shown {
            rows.push(ConflictRow::Gap);
        }
        rows.extend((from..b.start).map(|i| ConflictRow::Line(i, LineKind::Context)));
        rows.push(ConflictRow::Head(k));
        rows.push(ConflictRow::Side(b.start, LineKind::Ours));
        rows.extend(b.ours().map(|i| ConflictRow::Line(i, LineKind::Ours)));
        if let Some(base) = b.base {
            rows.push(ConflictRow::Side(base, LineKind::Context));
            rows.extend((base + 1..b.mid).map(|i| ConflictRow::Line(i, LineKind::Note)));
        }
        rows.push(ConflictRow::Side(b.end, LineKind::Theirs));
        rows.extend(b.theirs().map(|i| ConflictRow::Line(i, LineKind::Theirs)));
        let next = blocks.get(k + 1).map_or(conflicts.lines.len(), |n| n.start);
        shown = (b.end + 4).min(next);
        rows.extend((b.end + 1..shown).map(|i| ConflictRow::Line(i, LineKind::Context)));
    }
    if shown < conflicts.lines.len() {
        rows.push(ConflictRow::Gap);
    }
    rows
}

fn conflict_body(
    ui: &mut egui::Ui,
    conflicts: &Conflicts,
    file: &str,
    busy: bool,
    picked: &mut BTreeSet<usize>,
    anchor: &mut Option<usize>,
    acts: &mut Vec<Action>,
) {
    let rows = conflict_rows(conflicts);
    let font = FontId::monospace(12.5);
    let char_w = char_width(ui, &font);
    let gutter = char_w * 6.0 + 16.0;
    let longest = conflicts.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let width = (gutter + (longest as f32 + 2.0) * char_w).max(ui.available_width());
    let colors = Colors::new(ui);
    let total = conflicts.blocks.len().to_string();
    let block_of = |i: usize| conflicts.blocks.iter().position(|b| (b.start..=b.end).contains(&i));

    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .auto_shrink(false)
        .id_salt("conflicts")
        .show_rows(ui, LINE, rows.len(), |ui, range| {
            for row in &rows[range] {
                let selectable = matches!(row, ConflictRow::Line(_, LineKind::Ours | LineKind::Theirs));
                let sense = if selectable { Sense::click() } else { Sense::hover() };
                let (rect, resp) = ui.allocate_exact_size(vec2(width, LINE), sense);
                let painter = ui.painter_at(rect);
                let cy = rect.center().y;
                let text_x = rect.left() + gutter;
                match *row {
                    ConflictRow::Gap => {
                        painter.text(pos2(text_x, cy), Align2::LEFT_CENTER, "⋯", font.clone(), colors.weak);
                    }
                    ConflictRow::Head(k) => {
                        let b = &conflicts.blocks[k];
                        painter.rect_filled(rect, 0.0, colors.hunk);
                        let mut right = ui.clip_rect().right() - 6.0;
                        let any_picked = picked.iter().any(|&i| b.ours().contains(&i) || b.theirs().contains(&i));
                        let choices: [(&str, bool); 4] = [
                            (tr("Use selected lines"), any_picked),
                            (tr("Use both"), true),
                            (tr("Use theirs"), true),
                            (tr("Use ours"), true),
                        ];
                        for (n, (label, enabled)) in choices.into_iter().enumerate() {
                            let text = RichText::new(label).size(11.5);
                            let w = ui
                                .painter()
                                .layout_no_wrap(label.to_string(), FontId::proportional(11.5), Color32::PLACEHOLDER)
                                .size()
                                .x
                                + 16.0;
                            let area =
                                Rect::from_min_max(pos2(right - w, rect.top() + 1.0), pos2(right, rect.bottom() - 1.0));
                            right -= w + 6.0;
                            let button =
                                ui.add_enabled_ui(enabled && !busy, |ui| ui.put(area, egui::Button::new(text)));
                            if button.inner.clicked() {
                                let content = match n {
                                    0 => conflicts.resolve(k, |i| picked.contains(&i)),
                                    1 => conflicts.resolve(k, |_| true),
                                    2 => conflicts.resolve(k, |i| b.theirs().contains(&i)),
                                    _ => conflicts.resolve(k, |i| b.ours().contains(&i)),
                                };
                                acts.push(Action::Resolve(file.to_string(), content));
                            }
                        }
                        let title = trf(
                            "Conflict {n} of {total}",
                            &[("n", &(k + 1).to_string()), ("total", &total)],
                        );
                        painter.with_clip_rect(rect.with_max_x(right)).text(
                            pos2(text_x, cy),
                            Align2::LEFT_CENTER,
                            title,
                            font.clone(),
                            colors.hunk_fg,
                        );
                    }
                    ConflictRow::Side(marker, kind) => {
                        let (side, line) = match kind {
                            LineKind::Ours => (tr("Ours"), marker),
                            LineKind::Theirs => (tr("Theirs"), marker),
                            _ => (tr("Common ancestor"), marker),
                        };
                        let label = conflicts.label(line);
                        let text = if label.is_empty() {
                            side.to_string()
                        } else {
                            format!("{side} · {label}")
                        };
                        painter.rect_filled(rect, 0.0, colors.marker);
                        painter.text(
                            pos2(text_x, cy),
                            Align2::LEFT_CENTER,
                            text,
                            font.clone(),
                            colors.marker_fg,
                        );
                    }
                    ConflictRow::Line(i, kind) => {
                        let (bg, _, color) = colors.style(kind);
                        if let Some(bg) = bg {
                            painter.rect_filled(rect, 0.0, bg);
                        }
                        let is_picked = picked.contains(&i);
                        if is_picked || (selectable && resp.hovered()) {
                            let accent = colors.strong_add;
                            painter.rect_filled(rect, 0.0, accent.gamma_multiply(if is_picked { 0.35 } else { 0.12 }));
                            if is_picked {
                                painter.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, LINE)), 0.0, accent);
                            }
                        }
                        painter.text(
                            pos2(rect.left() + char_w * 6.0, cy),
                            Align2::RIGHT_CENTER,
                            (i + 1).to_string(),
                            font.clone(),
                            colors.weak,
                        );
                        let text = conflicts.lines[i].trim_end_matches(['\r', '\n']);
                        painter.text(pos2(text_x, cy), Align2::LEFT_CENTER, expand(text), font.clone(), color);
                        let resp = if selectable {
                            resp.on_hover_text(tr("Click to keep this line, Shift-click to keep a range"))
                        } else {
                            resp
                        };
                        if resp.clicked() {
                            let shift = ui.input(|input| input.modifiers.shift);
                            match *anchor {
                                Some(start) if shift && block_of(start) == block_of(i) => {
                                    let b = &conflicts.blocks[block_of(i).unwrap_or_default()];
                                    let (a, z) = (start.min(i), start.max(i));
                                    picked.extend((a..=z).filter(|j| b.ours().contains(j) || b.theirs().contains(j)));
                                }
                                _ => {
                                    if !picked.remove(&i) {
                                        picked.insert(i);
                                    }
                                }
                            }
                            *anchor = Some(i);
                        }
                    }
                }
            }
        });
}

fn body(
    ui: &mut egui::Ui,
    diff: &Diff,
    mode: Mode,
    split: bool,
    picked: &mut BTreeSet<usize>,
    anchor: &mut Option<usize>,
    acts: &mut Vec<Action>,
) {
    if let Some(images) = &diff.images {
        image_pair(ui, images);
        return;
    }
    if let Some(note) = &diff.note
        && diff.lines.is_empty()
    {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| ui.weak(note));
        return;
    }
    if split && !diff.combined {
        body_split(ui, diff, mode, picked, anchor, acts);
        return;
    }
    let font = FontId::monospace(12.5);
    let char_w = char_width(ui, &font);
    let gutter = char_w * 12.0 + 24.0;
    let width = (gutter + (diff.width as f32 + 2.0) * char_w).max(ui.available_width());
    let colors = Colors::new(ui);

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
                let (bg, sign, color) = colors.style(line.kind);
                if let Some(bg) = bg {
                    painter.rect_filled(rect, 0.0, bg);
                }
                if is_picked || (selectable && resp.hovered()) {
                    let accent = colors.accent(line.kind);
                    painter.rect_filled(rect, 0.0, accent.gamma_multiply(if is_picked { 0.35 } else { 0.12 }));
                    if is_picked {
                        painter.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, LINE)), 0.0, accent);
                    }
                }
                let cy = rect.center().y;
                let number = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
                let left = rect.left();
                painter.text(
                    pos2(left + char_w * 5.0, cy),
                    Align2::RIGHT_CENTER,
                    number(line.old),
                    font.clone(),
                    colors.weak,
                );
                painter.text(
                    pos2(left + char_w * 11.0, cy),
                    Align2::RIGHT_CENTER,
                    number(line.new),
                    font.clone(),
                    colors.weak,
                );
                painter.text(
                    pos2(left + char_w * 12.0 + 6.0, cy),
                    Align2::LEFT_CENTER,
                    sign,
                    font.clone(),
                    colors.weak,
                );
                let mut text_area = Rect::from_min_max(pos2(left + gutter, rect.top()), rect.max);
                if line.kind == LineKind::Hunk {
                    text_area.max.x = text_area.max.x.min(hunk_buttons(ui, rect, diff, i, mode, acts));
                }
                let emph = colors.accent(line.kind).gamma_multiply(0.35);
                draw_text(
                    &painter.with_clip_rect(text_area),
                    text_area.left(),
                    cy,
                    line,
                    &font,
                    color,
                    emph,
                );

                let resp = if selectable {
                    resp.on_hover_text(tr("Click to select this line, Shift-click to select a range"))
                } else {
                    resp
                };
                if selectable && resp.clicked() {
                    pick_line(ui, diff, i, picked, anchor);
                }
            }
        });
}

fn body_split(
    ui: &mut egui::Ui,
    diff: &Diff,
    mode: Mode,
    picked: &mut BTreeSet<usize>,
    anchor: &mut Option<usize>,
    acts: &mut Vec<Action>,
) {
    let font = FontId::monospace(12.5);
    let char_w = char_width(ui, &font);
    let gutter = char_w * 6.0 + 18.0;
    let half = (ui.available_width() / 2.0).floor();
    let colors = Colors::new(ui);

    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .auto_shrink(false)
        .id_salt("diff-split")
        .scroll([false, true])
        .show_rows(ui, LINE, diff.rows.len(), |ui, range| {
            for row in range {
                let (left, right) = diff.rows[row];
                let (rect, _) = ui.allocate_exact_size(vec2(half * 2.0, LINE), Sense::hover());
                let painter = ui.painter_at(rect);
                let cy = rect.center().y;
                if let (Some(l), Some(r)) = (left, right)
                    && l == r
                    && diff.lines[l].kind == LineKind::Hunk
                {
                    let (bg, _, color) = colors.style(LineKind::Hunk);
                    painter.rect_filled(rect, 0.0, bg.unwrap_or_default());
                    let buttons = hunk_buttons(ui, rect, diff, l, mode, acts);
                    painter.with_clip_rect(rect.with_max_x(buttons)).text(
                        pos2(rect.left() + 8.0, cy),
                        Align2::LEFT_CENTER,
                        diff.lines[l].text(),
                        font.clone(),
                        color,
                    );
                    continue;
                }
                for (side, index) in [(0, left), (1, right)] {
                    let cell =
                        Rect::from_min_size(pos2(rect.left() + half * side as f32, rect.top()), vec2(half, LINE));
                    let cell_painter = painter.with_clip_rect(cell);
                    let Some(i) = index else {
                        cell_painter.rect_filled(cell, 0.0, colors.empty);
                        continue;
                    };
                    let line = &diff.lines[i];
                    let selectable = mode != Mode::ReadOnly && matches!(line.kind, LineKind::Add | LineKind::Del);
                    let sense = if selectable { Sense::click() } else { Sense::hover() };
                    let resp = ui.interact(cell, ui.scope_id().with(("split", row, side)), sense);
                    let (bg, _, color) = colors.style(line.kind);
                    if let Some(bg) = bg {
                        cell_painter.rect_filled(cell, 0.0, bg);
                    }
                    let is_picked = picked.contains(&i);
                    if is_picked || (selectable && resp.hovered()) {
                        let accent = colors.accent(line.kind);
                        cell_painter.rect_filled(cell, 0.0, accent.gamma_multiply(if is_picked { 0.35 } else { 0.12 }));
                        if is_picked {
                            cell_painter.rect_filled(Rect::from_min_size(cell.min, vec2(3.0, LINE)), 0.0, accent);
                        }
                    }
                    let number = if side == 0 { line.old } else { line.new };
                    cell_painter.text(
                        pos2(cell.left() + char_w * 5.0, cy),
                        Align2::RIGHT_CENTER,
                        number.map(|n| n.to_string()).unwrap_or_default(),
                        font.clone(),
                        colors.weak,
                    );
                    let text_area = Rect::from_min_max(pos2(cell.left() + gutter, cell.top()), cell.max);
                    let emph = colors.accent(line.kind).gamma_multiply(0.35);
                    draw_text(
                        &cell_painter.with_clip_rect(text_area),
                        text_area.left(),
                        cy,
                        line,
                        &font,
                        color,
                        emph,
                    );
                    if selectable && resp.clicked() {
                        pick_line(ui, diff, i, picked, anchor);
                    }
                }
                painter.line_segment(
                    [
                        pos2(rect.left() + half, rect.top()),
                        pos2(rect.left() + half, rect.bottom()),
                    ],
                    egui::Stroke::new(1.0, colors.empty),
                );
            }
        });
}
