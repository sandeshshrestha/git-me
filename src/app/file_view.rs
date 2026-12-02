use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, pos2, vec2};

use super::{Action, FileView, Repo, Selection, short};
use crate::git::DiffTarget;
use crate::i18n::{tr, trf};

const ROW: f32 = 26.0;
const LINE: f32 = 18.0;

pub fn show(ui: &mut egui::Ui, repo: &Repo, acts: &mut Vec<Action>) {
    let Some(view) = &repo.file_view else { return };
    let (title, path) = match view {
        FileView::History { path, .. } => (tr("History of"), path.clone()),
        FileView::Blame { path, .. } => (tr("Blame of"), path.clone()),
        FileView::Compare { from, to, .. } => (
            tr("Changes from"),
            trf("{from} to {to}", &[("from", short(from)), ("to", short(to))]),
        ),
    };
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.weak(title);
                ui.label(RichText::new(path).strong());
                if let FileView::Blame { rev, .. } = view {
                    match rev {
                        Some(rev) => {
                            let link = ui.link(trf("at {commit}", &[("commit", short(rev))]));
                            if link.on_hover_text(tr("Show in the graph")).clicked() {
                                acts.push(Action::Jump(rev.clone()));
                            }
                        }
                        None => {
                            ui.weak(tr("in the working copy"));
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Close")).on_hover_text("Esc").clicked() {
                        acts.push(Action::CloseFileView);
                    }
                    match view {
                        FileView::History { path, .. } if ui.button(tr("Blame")).clicked() => {
                            acts.push(Action::Blame(path.clone(), None));
                        }
                        FileView::Blame { path, .. } if ui.button(tr("History")).clicked() => {
                            acts.push(Action::FileHistory(path.clone()));
                        }
                        FileView::Compare { from, to, .. } if ui.button(tr("Swap")).clicked() => {
                            acts.push(Action::Compare(to.clone(), from.clone()));
                        }
                        _ => {}
                    }
                });
            });
        });
    ui.separator();

    match view {
        FileView::History { commits, .. } => match commits {
            None => {
                ui.centered_and_justified(|ui| ui.spinner());
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Some(Ok(commits)) => history(ui, repo, commits, acts),
        },
        FileView::Compare { from, to, files } => match files {
            None => {
                ui.centered_and_justified(|ui| ui.spinner());
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Some(Ok(files)) if files.is_empty() => {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| ui.weak(tr("No differences")));
            }
            Some(Ok(files)) => {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.weak(format!(
                        "  {}",
                        trf("{count} changed files", &[("count", &files.len().to_string())])
                    ));
                    for file in files {
                        let (resp, _) = super::details::file_row(ui, file, false, None);
                        if resp.clicked() {
                            acts.push(Action::Diff(DiffTarget::Range {
                                from: from.clone(),
                                to: to.clone(),
                                file: file.clone(),
                            }));
                        }
                    }
                });
            }
        },
        FileView::Blame { lines, .. } => match lines {
            None => {
                ui.centered_and_justified(|ui| ui.spinner());
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Some(Ok(lines)) => blame(ui, repo, lines, acts),
        },
    }
}

fn history(ui: &mut egui::Ui, repo: &Repo, commits: &[crate::git::FileCommit], acts: &mut Vec<Action>) {
    if commits.is_empty() {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| ui.weak(tr("No commits touch this file")));
        return;
    }
    let selected = match &repo.selection {
        Selection::Commit(hash) => Some(hash.as_str()),
        Selection::Wip | Selection::Nothing => None,
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .id_salt("file-history")
        .show_rows(ui, ROW, commits.len(), |ui, range| {
            for commit in &commits[range] {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                let painter = ui.painter_at(rect);
                let visuals = ui.visuals();
                if selected == Some(commit.hash.as_str()) {
                    painter.rect_filled(rect, 0.0, visuals.selection.bg_fill);
                } else if resp.hovered() {
                    painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
                }
                let cy = rect.center().y;
                let weak = visuals.weak_text_color();
                let font = FontId::proportional(13.0);
                let hash = painter.text(
                    pos2(rect.left() + 10.0, cy),
                    Align2::LEFT_CENTER,
                    short(&commit.hash),
                    FontId::monospace(12.0),
                    visuals.hyperlink_color,
                );
                let on_hash = hash_hovered(ui, &painter, hash);
                let message = Rect::from_min_max(
                    pos2(rect.left() + 80.0, rect.top()),
                    pos2(rect.right() - 300.0, rect.bottom()),
                );
                painter.with_clip_rect(message).text(
                    pos2(message.left(), cy),
                    Align2::LEFT_CENTER,
                    &commit.subject,
                    font.clone(),
                    visuals.strong_text_color(),
                );
                let author = Rect::from_min_max(
                    pos2(rect.right() - 290.0, rect.top()),
                    pos2(rect.right() - 130.0, rect.bottom()),
                );
                painter.with_clip_rect(author).text(
                    pos2(author.left(), cy),
                    Align2::LEFT_CENTER,
                    &commit.author,
                    font.clone(),
                    weak,
                );
                painter.text(
                    pos2(rect.right() - 10.0, cy),
                    Align2::RIGHT_CENTER,
                    &commit.date,
                    font,
                    weak,
                );
                if resp.clicked() {
                    acts.push(if on_hash {
                        Action::Jump(commit.hash.clone())
                    } else {
                        Action::Select(Selection::Commit(commit.hash.clone()))
                    });
                }
                resp.on_hover_text(if on_hash {
                    tr("Show in the graph")
                } else {
                    tr("Click to see the commit in the sidebar")
                });
            }
        });
}

fn hash_hovered(ui: &egui::Ui, painter: &egui::Painter, hash: Rect) -> bool {
    if !ui.rect_contains_pointer(hash.expand(2.0)) {
        return false;
    }
    let color = ui.visuals().hyperlink_color;
    painter.line_segment([hash.left_bottom(), hash.right_bottom()], egui::Stroke::new(1.0, color));
    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    true
}

fn blame(ui: &mut egui::Ui, repo: &Repo, lines: &[crate::git::BlameLine], acts: &mut Vec<Action>) {
    let font = FontId::monospace(12.5);
    let char_w = ui
        .painter()
        .layout_no_wrap("0000000000".into(), font.clone(), Color32::WHITE)
        .size()
        .x
        / 10.0;
    let gutter = 230.0;
    let numbers = char_w * 6.0;
    let selected = match &repo.selection {
        Selection::Commit(hash) => Some(hash.as_str()),
        Selection::Wip | Selection::Nothing => None,
    };
    let shade = ui.visuals().faint_bg_color;
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .auto_shrink(false)
        .id_salt("blame")
        .show_rows(ui, LINE, lines.len(), |ui, range| {
            let mut group = range.start.checked_sub(1).map(|i| lines[i].hash.as_str());
            let mut odd = lines[..range.start]
                .windows(2)
                .filter(|w| w[0].hash != w[1].hash)
                .count()
                % 2
                == 1;
            for (offset, line) in lines[range.clone()].iter().enumerate() {
                let number = range.start + offset + 1;
                let starts_group = group != Some(line.hash.as_str());
                if starts_group && group.is_some() {
                    odd = !odd;
                }
                group = Some(line.hash.as_str());
                let width = ui
                    .available_width()
                    .max(gutter + numbers + 40.0 + line.text.len() as f32 * char_w);
                let (rect, resp) = ui.allocate_exact_size(vec2(width, LINE), Sense::click());
                let painter = ui.painter_at(rect);
                let visuals = ui.visuals();
                let gutter_rect = Rect::from_min_size(rect.min, vec2(gutter, LINE));
                if selected == Some(line.hash.as_str()) {
                    painter.rect_filled(rect, 0.0, visuals.selection.bg_fill.gamma_multiply(0.18));
                    painter.rect_filled(
                        Rect::from_min_size(rect.min, vec2(3.0, LINE)),
                        0.0,
                        visuals.selection.bg_fill,
                    );
                } else if odd {
                    painter.rect_filled(rect, 0.0, shade);
                }
                let cy = rect.center().y;
                let weak = visuals.weak_text_color();
                let uncommitted = line.hash.chars().all(|c| c == '0');
                let mut on_hash = false;
                if starts_group {
                    let gutter_painter = painter.with_clip_rect(gutter_rect.shrink2(vec2(8.0, 0.0)));
                    let start = pos2(rect.left() + 8.0, cy);
                    let small = FontId::proportional(12.0);
                    if uncommitted {
                        gutter_painter.text(
                            start,
                            Align2::LEFT_CENTER,
                            tr("Not committed yet"),
                            small,
                            visuals.text_color(),
                        );
                    } else {
                        let hash = gutter_painter.text(
                            start,
                            Align2::LEFT_CENTER,
                            short(&line.hash),
                            small.clone(),
                            visuals.hyperlink_color,
                        );
                        gutter_painter.text(
                            pos2(hash.right(), cy),
                            Align2::LEFT_CENTER,
                            format!("  {}  {}", line.date, line.author),
                            small,
                            visuals.text_color(),
                        );
                        on_hash = hash_hovered(ui, &painter, hash);
                    }
                }
                painter.text(
                    pos2(rect.left() + gutter + numbers, cy),
                    Align2::RIGHT_CENTER,
                    number.to_string(),
                    font.clone(),
                    weak,
                );
                let text = line.text.replace('\t', "    ");
                painter.text(
                    pos2(rect.left() + gutter + numbers + 16.0, cy),
                    Align2::LEFT_CENTER,
                    text,
                    font.clone(),
                    visuals.text_color(),
                );
                if resp.clicked() && !uncommitted {
                    acts.push(if on_hash {
                        Action::Jump(line.hash.clone())
                    } else {
                        Action::Select(Selection::Commit(line.hash.clone()))
                    });
                }
                if on_hash {
                    resp.on_hover_text(tr("Show in the graph"));
                } else if ui.rect_contains_pointer(gutter_rect) && !uncommitted {
                    resp.on_hover_text(format!("{}\n{} · {}", line.summary, line.author, line.date));
                }
            }
        });
}
