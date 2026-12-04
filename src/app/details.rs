use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, Rect, RichText, Sense, pos2, vec2};

use super::{Action, Dialog, Repo, Selection, confirm, git_action, icons, theme};
use crate::avatar::Avatars;
use crate::git::{DiffTarget, FileChange, RepoState};
use crate::i18n::{tr, trf};

pub fn status_color(code: char) -> Color32 {
    match code {
        'A' | '?' => Color32::from_rgb(108, 192, 112),
        'D' | 'U' => Color32::from_rgb(240, 112, 106),
        'R' | 'C' => Color32::from_rgb(106, 169, 240),
        _ => Color32::from_rgb(229, 181, 103),
    }
}

fn status_letter(code: char) -> char {
    match code {
        '?' => 'A',
        'U' => '!',
        c => c,
    }
}

pub(super) fn file_row(
    ui: &mut egui::Ui,
    file: &FileChange,
    selected: bool,
    button: Option<&str>,
) -> (egui::Response, bool) {
    let (text, weak) = {
        let v = ui.visuals();
        if selected {
            (v.selection.stroke.color, v.selection.stroke.color)
        } else {
            (v.text_color(), v.weak_text_color())
        }
    };
    let font = FontId::proportional(13.0);
    let format = |color| egui::TextFormat::simple(font.clone(), color);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ui.available_width() - 36.0;
    job.wrap.break_anywhere = true;
    if let Some(old) = &file.old_path {
        job.append(&format!("{old} › "), 0.0, format(weak));
    }
    match file.path.rsplit_once('/') {
        Some((dir, name)) => {
            job.append(&format!("{dir}/"), 0.0, format(weak));
            job.append(name, 0.0, format(text));
        }
        None => job.append(&file.path, 0.0, format(text)),
    }
    let galley = ui.painter().layout_job(job);

    let height = (galley.size().y + 9.0).max(26.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 6.0, ui.visuals().selection.bg_fill);
    } else if hovered {
        painter.rect_filled(rect, 6.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let color = status_color(file.code);
    let badge = Rect::from_center_size(pos2(rect.left() + 15.0, rect.top() + 13.0), vec2(18.0, 18.0));
    painter.rect_filled(badge, 5.0, color.gamma_multiply(0.18));
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        status_letter(file.code),
        FontId::new(11.0, egui::FontFamily::Name("semibold".into())),
        color,
    );

    let show_button = hovered && button.is_some();
    let clip = rect.with_max_x(rect.right() - if show_button { 78.0 } else { 4.0 });
    painter.with_clip_rect(clip).galley(
        pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text,
    );

    let mut clicked = false;
    if show_button && let Some(label) = button {
        let area = Rect::from_min_max(
            pos2(rect.right() - 74.0, rect.top() + 2.0),
            pos2(rect.right() - 4.0, rect.top() + 24.0),
        );
        clicked = ui
            .place(area, egui::Button::new(RichText::new(label).size(12.0)))
            .clicked();
    }
    (resp, clicked)
}

fn section_header(
    ui: &mut egui::Ui,
    title: &str,
    count: usize,
    button: &str,
    up: bool,
    enabled: bool,
    discard: bool,
) -> (bool, bool) {
    let (mut clicked, mut discarded) = (false, false);
    ui.horizontal(|ui| {
        ui.label(theme::semibold(title).strong());
        ui.weak(count.to_string());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            clicked = icons::button(ui, enabled, |p, c, color| icons::bar_arrow(p, c, color, up))
                .on_hover_text(button)
                .clicked();
            if discard {
                discarded = icons::button(ui, enabled, icons::trash)
                    .on_hover_text(tr("Discard all…"))
                    .clicked();
            }
        });
    });
    (clicked, discarded)
}

pub fn show(ui: &mut egui::Ui, repo: &mut Repo, busy: bool, ai_ready: bool, avatars: &Avatars, acts: &mut Vec<Action>) {
    match repo.selection.clone() {
        Selection::Commit(hash) => commit(ui, repo, &hash, busy, avatars, acts),
        _ => working_tree(ui, repo, busy, ai_ready, acts),
    }
}

fn commit(ui: &mut egui::Ui, repo: &mut Repo, hash: &str, busy: bool, avatars: &Avatars, acts: &mut Vec<Action>) {
    let Repo {
        detail, editing, diff, ..
    } = repo;
    let Some(detail) = detail.as_ref().filter(|d| d.hash == hash || d.hash.starts_with(hash)) else {
        ui.centered_and_justified(|ui| ui.spinner());
        return;
    };
    let open = diff.as_ref().map(|(t, _)| t);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(6.0);
        let (subject, body) = detail.message.split_once('\n').unwrap_or((&detail.message, ""));
        let mut cancel = false;
        if let Some((new_subject, description)) = editing.as_mut() {
            if let Ok(Some(later)) = detail.editable {
                let warning = if later == 0 {
                    tr("Already pushed. Saving rewrites this commit, so the branch then needs a force push.").into()
                } else {
                    trf(
                        "Already pushed. Saving rewrites this commit and {count} after it, so the branch then needs a force push.",
                        &[("count", &later.to_string())],
                    )
                };
                ui.add(egui::Label::new(RichText::new(warning).color(ui.visuals().warn_fg_color)).wrap());
                ui.add_space(4.0);
            }
            ui.label(RichText::new(tr("Subject")).weak());
            ui.add(egui::TextEdit::singleline(new_subject).desired_width(f32::INFINITY));
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Description")).weak());
            ui.add(
                egui::TextEdit::multiline(description)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let ready = !busy && !new_subject.trim().is_empty();
                if ui.add_enabled(ready, egui::Button::new(tr("Save"))).clicked() {
                    let mut message = new_subject.trim().to_string();
                    if !description.trim().is_empty() {
                        message = format!("{message}\n\n{}", description.trim());
                    }
                    acts.push(Action::Reword(detail.hash.clone(), message));
                }
                cancel = ui.button(tr("Cancel")).clicked();
            });
        } else {
            ui.horizontal_top(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if icons::button(ui, true, icons::close)
                        .on_hover_text(tr("Close  (Esc)"))
                        .clicked()
                    {
                        acts.push(Action::Select(Selection::Nothing));
                    }
                });
            });
            let title = egui::Label::new(RichText::new(subject).strong().size(15.0));
            if !busy && detail.editable.is_ok() {
                let bg = ui.painter().add(egui::Shape::Noop);
                let resp = ui
                    .add(title.selectable(false).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::Text)
                    .on_hover_text(tr("Change the subject and description of this commit"));
                if resp.hovered() {
                    let fill = ui.visuals().widgets.hovered.weak_bg_fill;
                    ui.painter()
                        .set(bg, egui::Shape::rect_filled(resp.rect.expand(3.0), 5.0, fill));
                }
                if resp.clicked() {
                    *editing = Some((subject.to_string(), body.trim().to_string()));
                }
            } else {
                ui.add(title);
            }
            if !body.trim().is_empty() {
                ui.add_space(4.0);
                ui.label(body.trim());
            }
        }
        if cancel {
            *editing = None;
        }
        ui.add_space(8.0);
        let keys = [tr("Commit"), tr("Author"), tr("Date"), tr("Signature"), tr("Parents")];
        let key_width = keys
            .iter()
            .map(|k| {
                ui.painter()
                    .layout_no_wrap(k.to_string(), FontId::proportional(13.0), Color32::PLACEHOLDER)
                    .size()
                    .x
            })
            .fold(0.0, f32::max);
        let meta = |ui: &mut egui::Ui, key: &str, value: &mut dyn FnMut(&mut egui::Ui)| {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(key_width, 18.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(key_width);
                        ui.weak(key);
                    },
                );
                ui.add_space(4.0);
                value(ui);
            });
            ui.add_space(4.0);
        };
        meta(ui, tr("Commit"), &mut |ui| {
            let hash = RichText::new(detail.hash.get(..10).unwrap_or(&detail.hash)).monospace();
            if ui.link(hash).on_hover_text(tr("Show in the graph")).clicked() {
                acts.push(Action::Jump(detail.hash.clone()));
            }
            if ui.small_button(tr("Copy")).clicked() {
                ui.ctx().copy_text(detail.hash.clone());
            }
        });
        meta(ui, tr("Author"), &mut |ui| {
            let email = detail
                .author
                .rsplit_once('<')
                .map_or("", |(_, e)| e.trim_end_matches('>'));
            if let Some(picture) = avatars.get(email) {
                ui.add(egui::Image::new((picture.id(), vec2(20.0, 20.0))).corner_radius(5.0));
            }
            ui.add(egui::Label::new(&detail.author).wrap());
        });
        meta(ui, tr("Date"), &mut |ui| {
            ui.add(egui::Label::new(&detail.date).wrap());
        });
        if let Some((status, signer)) = &detail.signature {
            meta(ui, tr("Signature"), &mut |ui| {
                let visuals = ui.visuals();
                let (text, color) = match status {
                    'G' => (tr("Verified"), Color32::from_rgb(63, 185, 80)),
                    'U' => (tr("Signed, key not trusted"), visuals.warn_fg_color),
                    'X' | 'Y' => (tr("Signed, expired"), visuals.warn_fg_color),
                    'R' => (tr("Signed with a revoked key"), visuals.error_fg_color),
                    'B' => (tr("Bad signature"), visuals.error_fg_color),
                    _ => (tr("Signed, can't be checked"), visuals.weak_text_color()),
                };
                let text = RichText::new(format!("{text}  {signer}").trim_end()).color(color);
                let label = ui.add(egui::Label::new(text).wrap());
                if *status == 'E' {
                    label.on_hover_text(tr(
                        "Git couldn't check this signature: the signer's key isn't available, or for SSH \
                         signatures gpg.ssh.allowedSignersFile isn't set up.",
                    ));
                }
            });
        }
        if !detail.parents.is_empty() {
            meta(ui, tr("Parents"), &mut |ui| {
                ui.horizontal_wrapped(|ui| {
                    for parent in &detail.parents {
                        if ui
                            .link(RichText::new(super::short(parent)).monospace())
                            .on_hover_text(tr("Show in the graph"))
                            .clicked()
                        {
                            acts.push(Action::Jump(parent.clone()));
                        }
                    }
                });
            });
        }
        ui.add_space(6.0);
        ui.separator();
        ui.label(
            RichText::new(trf(
                "{count} changed files",
                &[("count", &detail.files.len().to_string())],
            ))
            .strong(),
        );
        ui.add_space(2.0);
        for file in &detail.files {
            let target = DiffTarget::Commit {
                hash: detail.hash.clone(),
                file: file.clone(),
            };
            let (resp, _) = file_row(ui, file, open == Some(&target), None);
            if resp.clicked() {
                acts.push(Action::Diff(target));
            }
            resp.context_menu(|ui| {
                if ui.button(tr("File history")).clicked() {
                    acts.push(Action::FileHistory(file.path.clone()));
                }
                if file.code != 'D' && ui.button(tr("Blame at this commit")).clicked() {
                    acts.push(Action::Blame(file.path.clone(), Some(detail.hash.clone())));
                }
                ui.separator();
                if ui.button(tr("Open file")).clicked() {
                    acts.push(Action::OpenFile(file.path.clone()));
                }
                if ui.button(tr("Copy path")).clicked() {
                    ui.ctx().copy_text(file.path.clone());
                }
            });
        }
    });
}

fn working_tree(ui: &mut egui::Ui, repo: &mut Repo, busy: bool, ai_ready: bool, acts: &mut Vec<Action>) {
    let staged = repo.snap.status.staged.len();
    if staged > 0 || repo.amend || !repo.message.is_empty() || repo.snap.state != RepoState::Clean {
        egui::Panel::bottom("commit_box").show(ui, |ui| {
            ui.add_space(6.0);
            if repo.snap.state == RepoState::Merging && repo.message.is_empty() {
                ui.weak(tr(
                    "Finishing a merge: leave the message empty and press Continue above to use the default message.",
                ));
            }
            let editor = ui.add_enabled(
                !repo.generating,
                egui::TextEdit::multiline(&mut repo.message)
                    .hint_text(tr("Commit message"))
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin {
                        left: 6,
                        right: 32,
                        top: 4,
                        bottom: 4,
                    }),
            );
            let spot = Rect::from_min_size(
                pos2(editor.rect.right() - 29.0, editor.rect.top() + 3.0),
                vec2(26.0, 26.0),
            );
            egui::Area::new(egui::Id::unique("generate"))
                .order(egui::Order::Middle)
                .fixed_pos(spot.min)
                .show(ui.ctx(), |ui| {
                    if repo.generating {
                        ui.add_sized(spot.size(), egui::Spinner::new());
                        return;
                    }
                    let (rect, button) = ui.allocate_exact_size(spot.size(), Sense::click());
                    let enabled = staged > 0 || !ai_ready;
                    let violet = if ui.visuals().dark_mode {
                        Color32::from_rgb(166, 128, 255)
                    } else {
                        Color32::from_rgb(112, 76, 214)
                    };
                    if enabled && button.hovered() {
                        ui.painter().rect_filled(rect, 6.0, violet.gamma_multiply(0.18));
                    }
                    let color = if enabled { violet } else { violet.gamma_multiply(0.4) };
                    icons::sparkle(ui.painter(), rect.center(), color);
                    let tip = match (ai_ready, enabled) {
                        (false, _) => tr("Generate commit messages with AI: set up an endpoint in Settings"),
                        (true, true) => tr("Generate a commit message from the staged changes with AI"),
                        (true, false) => tr("Stage some changes first, then generate a commit message with AI"),
                    };
                    let button = button.on_hover_text(tip);
                    if enabled && button.clicked() {
                        acts.push(if ai_ready {
                            Action::Generate
                        } else {
                            Action::OpenSettings
                        });
                    }
                });
            ui.horizontal(|ui| {
                if ui.checkbox(&mut repo.amend, tr("Amend")).changed() && repo.amend && repo.message.trim().is_empty() {
                    acts.push(Action::PrefillAmend);
                }
                let can_commit = !busy && !repo.message.trim().is_empty() && (repo.amend || staged > 0);
                let label = match (repo.amend, staged) {
                    (true, _) => tr("Amend commit").to_string(),
                    (false, 1) => tr("Commit 1 file").to_string(),
                    (false, n) => trf("Commit {count} files", &[("count", &n.to_string())]),
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ink = Color32::from_rgb(12, 20, 36);
                    let galley = ui.painter().layout_no_wrap(
                        label,
                        FontId::new(13.0, egui::FontFamily::Name("semibold".into())),
                        ink,
                    );
                    let sense = if can_commit { Sense::click() } else { Sense::hover() };
                    let (rect, button) = ui.allocate_exact_size(vec2(galley.size().x + 49.0, 32.0), sense);
                    let fill = match (can_commit, button.hovered()) {
                        (false, _) => theme::ACCENT.gamma_multiply(0.35),
                        (true, true) => theme::ACCENT.gamma_multiply(1.15),
                        (true, false) => theme::ACCENT,
                    };
                    ui.painter().rect_filled(rect, 7.0, fill);
                    icons::check(ui.painter(), pos2(rect.left() + 21.0, rect.center().y), ink);
                    ui.painter().galley(
                        pos2(rect.left() + 33.0, rect.center().y - galley.size().y / 2.0),
                        galley,
                        ink,
                    );
                    let button = button.on_hover_text(tr("Ctrl+Enter"));
                    let shortcut = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
                    if button.clicked() || (shortcut && can_commit) {
                        acts.push(Action::Commit);
                    }
                });
            });
            ui.add_space(6.0);
        });
    }

    let open = repo.diff.as_ref().map(|(t, _)| t);
    let status = &repo.snap.status;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if icons::button(ui, true, icons::close)
                    .on_hover_text(tr("Close  (Esc)"))
                    .clicked()
                {
                    acts.push(Action::Select(Selection::Nothing));
                }
            });
        });
        let row = |ui: &mut egui::Ui, file: &FileChange, acts: &mut Vec<Action>| {
            let target = DiffTarget::Unstaged(file.clone());
            let button = if file.code == 'U' { tr("Resolved") } else { tr("Stage") };
            let (resp, stage) = file_row(ui, file, open == Some(&target), Some(button));
            if stage {
                acts.push(git_action(&["add", "--", &file.path]));
            } else if resp.clicked() {
                acts.push(Action::Diff(target));
            }
            resp.context_menu(|ui| unstaged_menu(ui, file, acts));
        };
        let (conflicted, unstaged): (Vec<_>, Vec<_>) = status.unstaged.iter().partition(|f| f.code == 'U');
        if !conflicted.is_empty() {
            if section_header(
                ui,
                tr("Conflicted"),
                conflicted.len(),
                tr("Mark all resolved"),
                false,
                !busy,
                false,
            )
            .0
            {
                let mut args = vec!["add", "--"];
                args.extend(conflicted.iter().map(|f| f.path.as_str()));
                acts.push(git_action(&args));
            }
            for file in &conflicted {
                row(ui, file, acts);
            }
            ui.add_space(12.0);
        }
        let (stage, discard) = section_header(
            ui,
            tr("Unstaged"),
            unstaged.len(),
            tr("Stage all"),
            false,
            !busy && !unstaged.is_empty(),
            true,
        );
        if stage {
            acts.push(git_action(&["add", "-A"]));
        }
        if discard {
            acts.push(Action::Dialog(Dialog::DiscardAll(unstaged.len())));
        }
        for file in &unstaged {
            row(ui, file, acts);
        }

        ui.add_space(12.0);
        if section_header(
            ui,
            tr("Staged"),
            status.staged.len(),
            tr("Unstage all"),
            true,
            !busy && !status.staged.is_empty(),
            false,
        )
        .0
        {
            acts.push(git_action(&["reset", "-q"]));
        }
        for file in &status.staged {
            let target = DiffTarget::Staged(file.clone());
            let (resp, unstage) = file_row(ui, file, open == Some(&target), Some(tr("Unstage")));
            let mut paths = vec!["reset", "-q", "--"];
            paths.extend(file.old_path.as_deref());
            paths.push(&file.path);
            if unstage {
                acts.push(git_action(&paths));
            } else if resp.clicked() {
                acts.push(Action::Diff(target));
            }
            resp.context_menu(|ui| {
                if ui.button(tr("Unstage")).clicked() {
                    acts.push(git_action(&paths));
                }
                if ui.button(tr("File history")).clicked() {
                    acts.push(Action::FileHistory(file.path.clone()));
                }
                if ui.button(tr("Open file")).clicked() {
                    acts.push(Action::OpenFile(file.path.clone()));
                }
                if ui.button(tr("Copy path")).clicked() {
                    ui.ctx().copy_text(file.path.clone());
                }
            });
        }
    });
}

fn unstaged_menu(ui: &mut egui::Ui, file: &FileChange, acts: &mut Vec<Action>) {
    let path = file.path.as_str();
    if file.code == 'U' {
        if ui.button(tr("Mark as resolved")).clicked() {
            acts.push(git_action(&["add", "--", path]));
        }
        if ui.button(tr("Use ours")).clicked() {
            acts.push(git_action(&["checkout", "--ours", "--", path]));
        }
        if ui.button(tr("Use theirs")).clicked() {
            acts.push(git_action(&["checkout", "--theirs", "--", path]));
        }
    } else {
        if ui.button(tr("Stage")).clicked() {
            acts.push(git_action(&["add", "--", path]));
        }
        if ui.button(tr("Discard changes…")).clicked() {
            acts.push(if file.code == '?' {
                confirm(
                    trf("Delete the untracked file {path}?", &[("path", path)]),
                    &["clean", "-f", "--", path],
                )
            } else {
                confirm(
                    trf("Discard all unstaged changes to {path}?", &[("path", path)]),
                    &["checkout", "--", path],
                )
            });
        }
    }
    ui.separator();
    if file.code == '?' {
        let escaped: String = path
            .chars()
            .flat_map(|c| {
                matches!(c, '*' | '?' | '[' | '\\')
                    .then_some('\\')
                    .into_iter()
                    .chain([c])
            })
            .collect();
        let name = path.rsplit('/').next().unwrap_or(path);
        if ui.button(trf("Ignore {file}", &[("file", name)])).clicked() {
            acts.push(Action::Ignore(format!("/{escaped}")));
        }
        if let Some((stem, ext)) = name.rsplit_once('.')
            && !stem.is_empty()
            && !ext.contains(['*', '?', '[', '\\'])
            && ui
                .button(trf("Ignore all *.{extension} files", &[("extension", ext)]))
                .clicked()
        {
            acts.push(Action::Ignore(format!("*.{ext}")));
        }
        if let Some((dir, _)) = escaped.rsplit_once('/')
            && ui
                .button(trf(
                    "Ignore the folder {folder}/",
                    &[("folder", path.rsplit_once('/').map_or("", |(d, _)| d))],
                ))
                .clicked()
        {
            acts.push(Action::Ignore(format!("/{dir}/")));
        }
        ui.separator();
    } else {
        if ui.button(tr("File history")).clicked() {
            acts.push(Action::FileHistory(path.to_string()));
        }
        if file.code != 'D' && ui.button(tr("Blame")).clicked() {
            acts.push(Action::Blame(path.to_string(), None));
        }
    }
    if ui.button(tr("Open file")).clicked() {
        acts.push(Action::OpenFile(path.to_string()));
    }
    if ui.button(tr("Copy path")).clicked() {
        ui.ctx().copy_text(path.to_string());
    }
}
