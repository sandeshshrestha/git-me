use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, pos2, vec2};

use super::details::status_color;
use super::{Action, Repo, git_action};
use crate::git::{Diff, DiffTarget, LineKind};

const LINE: f32 = 18.0;

pub fn show(ui: &mut egui::Ui, repo: &Repo, acts: &mut Vec<Action>) {
    let Some((target, diff)) = &repo.diff else { return };
    let file = target.file();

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
                                .on_hover_text("Take the incoming version")
                                .clicked()
                            {
                                acts.push(git_action(&["checkout", "--theirs", "--", path]));
                            }
                            if ui
                                .button("Use ours")
                                .on_hover_text("Keep the current branch's version")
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
        Some(Ok(diff)) => body(ui, diff),
    }
}

fn body(ui: &mut egui::Ui, diff: &Diff) {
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
    let text = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();

    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .auto_shrink(false)
        .id_salt("diff")
        .show_rows(ui, LINE, diff.lines.len(), |ui, range| {
            for line in &diff.lines[range] {
                let (rect, _) = ui.allocate_exact_size(vec2(width, LINE), Sense::hover());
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
                let text_rect = Rect::from_min_max(pos2(rect.left() + gutter, rect.top()), rect.max);
                painter.with_clip_rect(text_rect).text(
                    pos2(text_rect.left(), cy),
                    Align2::LEFT_CENTER,
                    &line.text,
                    font.clone(),
                    color,
                );
            }
        });
}
