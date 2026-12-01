use std::collections::VecDeque;
use std::path::PathBuf;

use eframe::egui::{self, Key, RichText};

use super::{Action, Dialog, icons, short};
use crate::askpass::Request;
use crate::git::{Step, rebase_todo};
use crate::i18n::{self, Language, tr, trf};
use crate::settings::Theme;

const TESTING: &str = "Testing…";

fn buttons(ui: &mut egui::Ui, ok: &str, enabled: bool) -> Option<bool> {
    let mut result = None;
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        if ui.add_enabled(enabled, egui::Button::new(ok)).clicked() || (enabled && enter) {
            result = Some(true);
        }
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if ui.button(tr("Cancel")).clicked() || escape {
            result = Some(false);
        }
    });
    result
}

fn name_input(ui: &mut egui::Ui, value: &mut String, hint: &str) {
    let resp = ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
    if ui.memory(|m| m.focused().is_none()) && !resp.lost_focus() {
        resp.request_focus();
    }
}

fn label_for(at: &str) -> String {
    if at.len() == 40 {
        short(at).to_string()
    } else {
        at.to_string()
    }
}

fn clone_name(url: &str) -> &str {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    let name = url.rsplit(['/', ':', '\\']).next().unwrap_or_default();
    if name == "." || name == ".." { "" } else { name }
}

fn valid_ref_name(name: &str) -> bool {
    !name.is_empty()
        && name != "@"
        && !name.starts_with(['-', '.', '/'])
        && !name.ends_with(['.', '/'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && !name.chars().any(|c| c.is_control() || " ~^:?*[\\".contains(c))
}

fn name_check(ui: &mut egui::Ui, name: &str) -> bool {
    let valid = valid_ref_name(name);
    if !name.is_empty() && !valid {
        ui.colored_label(
            ui.visuals().error_fg_color,
            tr("Not a valid name: no spaces, no ~ ^ : ? * [ \\, and it can't start with - or ."),
        );
    }
    valid
}

fn move_button(ui: &mut egui::Ui, enabled: bool, up: bool) -> bool {
    let resp = ui.add_enabled(enabled, egui::Button::new("").min_size(egui::vec2(20.0, 18.0)));
    let color = if enabled {
        ui.style().interact(&resp).fg_stroke.color
    } else {
        ui.visuals().weak_text_color()
    };
    icons::arrow(ui.painter(), resp.rect.center(), color, up);
    resp.clicked()
}

pub fn show(ctx: &egui::Context, dialog: &mut Option<Dialog>, acts: &mut Vec<Action>) {
    let Some(current) = dialog else { return };
    let mut done = None;
    let resp = egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| {
        ui.set_width(420.0);
        match current {
            Dialog::Confirm { text, args, input } => {
                ui.label(RichText::new(tr("Are you sure?")).strong().size(15.0));
                ui.add_space(6.0);
                ui.label(text.as_str());
                done = buttons(ui, tr("Yes"), true).map(|ok| {
                    ok.then(|| match input {
                        Some(input) => Action::Patch(args.clone(), input.clone()),
                        None => Action::Git(args.clone()),
                    })
                });
            }
            Dialog::Branch { at, name, checkout } => {
                ui.label(
                    RichText::new(trf("New branch at {commit}", &[("commit", &label_for(at))]))
                        .strong()
                        .size(15.0),
                );
                ui.add_space(6.0);
                name_input(ui, name, "branch-name");
                ui.checkbox(checkout, tr("Check out the new branch"));
                let name = name.trim().to_string();
                let valid = name_check(ui, &name);
                done = buttons(ui, tr("Create branch"), valid).map(|ok| {
                    ok.then(|| {
                        let args = if *checkout {
                            vec!["switch".into(), "-c".into(), name, at.clone()]
                        } else {
                            vec!["branch".into(), name, at.clone()]
                        };
                        Action::Git(args)
                    })
                });
            }
            Dialog::Tag { at, name } => {
                ui.label(
                    RichText::new(trf("New tag at {commit}", &[("commit", &label_for(at))]))
                        .strong()
                        .size(15.0),
                );
                ui.add_space(6.0);
                name_input(ui, name, "v1.0.0");
                let name = name.trim().to_string();
                let valid = name_check(ui, &name);
                done = buttons(ui, tr("Create tag"), valid)
                    .map(|ok| ok.then(|| Action::Git(vec!["tag".into(), name, at.clone()])));
            }
            Dialog::Rename { from, name } => {
                ui.label(RichText::new(trf("Rename {branch}", &[("branch", from)])).strong().size(15.0));
                ui.add_space(6.0);
                name_input(ui, name, "new-name");
                let name = name.trim().to_string();
                let valid = name_check(ui, &name) && name != *from;
                done = buttons(ui, tr("Rename"), valid)
                    .map(|ok| ok.then(|| Action::Git(vec!["branch".into(), "-m".into(), from.clone(), name])));
            }
            Dialog::Upstream {
                branch,
                choice,
                options,
            } => {
                ui.label(RichText::new(trf("Upstream of {branch}", &[("branch", branch)])).strong().size(15.0));
                ui.weak(tr("Pull and Push use this remote branch, and the sidebar shows how far apart they are."));
                ui.add_space(6.0);
                egui::ComboBox::from_id_salt("upstream")
                    .selected_text(choice.as_str())
                    .width(300.0)
                    .show_ui(ui, |ui| {
                        for option in options.iter() {
                            ui.selectable_value(choice, option.clone(), option);
                        }
                    });
                done = buttons(ui, tr("Set upstream"), !choice.is_empty()).map(|ok| {
                    ok.then(|| {
                        Action::Git(vec![
                            "branch".into(),
                            format!("--set-upstream-to={choice}"),
                            branch.clone(),
                        ])
                    })
                });
            }
            Dialog::Remote { old, name, url } => {
                let title = match old {
                    Some((old_name, _)) => trf("Edit remote {remote}", &[("remote", old_name)]),
                    None => tr("Add remote").into(),
                };
                ui.label(RichText::new(title).strong().size(15.0));
                ui.add_space(6.0);
                ui.label(tr("Name"));
                name_input(ui, name, "origin");
                ui.add_space(4.0);
                ui.label(tr("URL"));
                ui.add(
                    egui::TextEdit::singleline(url)
                        .hint_text("https://github.com/user/project.git")
                        .desired_width(f32::INFINITY),
                );
                let (name, url) = (name.trim().to_string(), url.trim().to_string());
                let valid = name_check(ui, &name) && !url.is_empty();
                done = buttons(ui, if old.is_some() { tr("Save") } else { "Add remote" }, valid).map(|ok| {
                    ok.then(|| match old {
                        None => Some(Action::Git(vec!["remote".into(), "add".into(), name, url])),
                        Some((old_name, old_url)) => {
                            if name != *old_name {
                                acts.push(Action::Git(vec![
                                    "remote".into(),
                                    "rename".into(),
                                    old_name.clone(),
                                    name.clone(),
                                ]));
                            }
                            (url != *old_url)
                                .then(|| Action::Git(vec!["remote".into(), "set-url".into(), name, url]))
                        }
                    })
                    .flatten()
                });
            }
            Dialog::Stash {
                message,
                keep_staged,
                files,
            } => {
                ui.label(RichText::new(tr("Stash changes")).strong().size(15.0));
                ui.weak(tr("Saves the chosen changes, including new files, and removes them from the working tree."));
                ui.add_space(6.0);
                name_input(ui, message, tr("Message (optional)"));
                ui.add_space(4.0);
                ui.checkbox(keep_staged, tr("Keep staged changes in the working tree too"));
                ui.add_space(4.0);
                let all = files.iter().all(|(_, on)| *on);
                let mut toggle = all;
                if ui.checkbox(&mut toggle, tr("All files")).changed() {
                    for (_, on) in files.iter_mut() {
                        *on = toggle;
                    }
                }
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for (path, on) in files.iter_mut() {
                        ui.checkbox(on, path.as_str());
                    }
                });
                let chosen: Vec<String> = files.iter().filter(|(_, on)| *on).map(|(p, _)| p.clone()).collect();
                done = buttons(ui, tr("Stash"), !chosen.is_empty()).map(|ok| {
                    ok.then(|| {
                        let mut args = vec!["stash".into(), "push".into(), "--include-untracked".into()];
                        if *keep_staged {
                            args.push("--keep-index".into());
                        }
                        if !message.trim().is_empty() {
                            args.push("-m".into());
                            args.push(message.trim().to_string());
                        }
                        if !all {
                            args.push("--".into());
                            args.extend(chosen.into_iter().map(|p| format!(":(literal){p}")));
                        }
                        Action::Git(args)
                    })
                });
            }
            Dialog::Rebase(plan) => {
                ui.set_width(560.0);
                ui.label(
                    RichText::new(trf("Interactive rebase onto {commit}", &[("commit", short(&plan.base))]))
                        .strong()
                        .size(15.0),
                );
                ui.weak(tr("Oldest commit first. Squash and fixup fold a commit into the one above it."));
                if plan.pushed {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr("Some of these commits are already pushed: rebasing rewrites history others may have."),
                    );
                }
                ui.add_space(6.0);
                let count = plan.steps.len();
                let mut swap = None;
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (i, row) in plan.steps.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            if move_button(ui, i > 0, true) {
                                swap = Some(i - 1);
                            }
                            if move_button(ui, i + 1 < count, false) {
                                swap = Some(i);
                            }
                            egui::ComboBox::from_id_salt(("step", i))
                                .width(80.0)
                                .selected_text(row.step.word())
                                .show_ui(ui, |ui| {
                                    for step in Step::ALL {
                                        ui.selectable_value(&mut row.step, step, step.word());
                                    }
                                });
                            ui.monospace(short(&row.hash));
                            let subject = RichText::new(&row.subject);
                            ui.label(if row.step == Step::Drop {
                                subject.strikethrough().weak()
                            } else {
                                subject
                            });
                        });
                    }
                });
                if let Some(i) = swap {
                    plan.steps.swap(i, i + 1);
                    ui.ctx().request_repaint();
                }
                let first = plan.steps.iter().find(|s| s.step != Step::Drop);
                let valid = !first.is_some_and(|s| matches!(s.step, Step::Squash | Step::Fixup));
                if !valid {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        tr("The first commit can't be squashed: there is nothing above it to fold into."),
                    );
                }
                done = buttons(ui, tr("Start rebase"), valid).map(|ok| {
                    ok.then(|| {
                        Action::Patch(
                            vec!["rebase".into(), "-i".into(), plan.base.clone()],
                            rebase_todo(&plan.steps),
                        )
                    })
                });
            }
            Dialog::Settings {
                theme,
                ai,
                show_key,
                test,
                models,
                gravatar,
                editor,
                terminal,
                fetch_minutes,
                language,
                check_updates,
                columns,
            } => {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Settings")).strong().size(15.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak(concat!("GitMe ", env!("CARGO_PKG_VERSION")));
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() - 140.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new(tr("Language")).strong());
                        let label = |choice: Language| match choice {
                            Language::System => format!("{} ({})", tr("System"), i18n::system().name()),
                            other => other.name().to_string(),
                        };
                        egui::ComboBox::from_id_salt("language")
                            .selected_text(label(*language))
                            .width(180.0)
                            .show_ui(ui, |ui| {
                                for choice in Language::ALL {
                                    if ui.selectable_label(*language == choice, label(choice)).clicked()
                                        && *language != choice
                                    {
                                        *language = choice;
                                        acts.push(Action::SetLanguage(choice));
                                    }
                                }
                            });
                        ui.add_space(14.0);
                ui.label(RichText::new(tr("Theme")).strong());
                ui.horizontal(|ui| {
                    for (choice, label) in [
                        (Theme::System, tr("System")),
                        (Theme::Light, tr("Light")),
                        (Theme::Dark, tr("Dark")),
                    ] {
                        if ui.radio(*theme == choice, label).clicked() && *theme != choice {
                            *theme = choice;
                            acts.push(Action::Theme(choice));
                        }
                    }
                });
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Size")).strong());
                ui.horizontal(|ui| {
                    let zoom = ui.ctx().zoom_factor();
                    egui::ComboBox::from_id_salt("zoom")
                        .selected_text(format!("{:.0}%", zoom * 100.0))
                        .width(90.0)
                        .show_ui(ui, |ui| {
                            for percent in [80, 90, 100, 110, 125, 150, 175, 200] {
                                let choice = percent as f32 / 100.0;
                                if ui
                                    .selectable_label((zoom - choice).abs() < 0.01, format!("{percent}%"))
                                    .clicked()
                                {
                                    acts.push(Action::Zoom(choice));
                                }
                            }
                        });
                    ui.weak(trf(
                        "Also {key}+Plus, {key}+Minus and {key}+0 anywhere in the app.",
                        &[("key", if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" })],
                    ));
                });
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Graph columns")).strong());
                ui.horizontal(|ui| {
                    let before = *columns;
                    ui.checkbox(&mut columns.author, tr("Author"));
                    ui.checkbox(&mut columns.date, tr("Date"));
                    ui.checkbox(&mut columns.sha, tr("SHA"));
                    if *columns != before {
                        acts.push(Action::SetColumns(*columns));
                    }
                });
                ui.weak(tr("You can also right-click the graph's header to choose them."));
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Editor")).strong());
                ui.horizontal(|ui| {
                    let editors = [
                        ("VS Code", "code"),
                        ("VSCodium", "codium"),
                        ("Cursor", "cursor"),
                        ("Zed", "zed"),
                        ("Sublime Text", "subl"),
                        ("IntelliJ IDEA", "idea"),
                        ("Fleet", "fleet"),
                    ];
                    let current = editors
                        .iter()
                        .find(|(_, c)| *c == editor.trim())
                        .map_or(tr("Other"), |(name, _)| *name);
                    egui::ComboBox::from_id_salt("editor")
                        .selected_text(current)
                        .width(140.0)
                        .show_ui(ui, |ui| {
                            for (name, command) in editors {
                                if ui.selectable_label(editor.trim() == command, name).clicked() {
                                    *editor = command.to_string();
                                }
                            }
                        });
                    ui.add(
                        egui::TextEdit::singleline(editor)
                            .hint_text("code")
                            .desired_width(240.0),
                    );
                });
                ui.weak(trf(
                    "{key}+O opens the repository and Open file opens a file with this command; the path is passed as the last argument.",
                    &[("key", if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" })],
                ));
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Terminal")).strong());
                let examples = if cfg!(target_os = "macos") {
                    "open -a iTerm"
                } else if cfg!(windows) {
                    "wt -d"
                } else {
                    "kitty --directory"
                };
                ui.add(
                    egui::TextEdit::singleline(terminal)
                        .hint_text(tr("Automatic"))
                        .desired_width(240.0),
                );
                ui.weak(trf(
                    "{key}+T opens the repository in this terminal; the folder is passed as the last argument, for example \
                     {example}. Leave it empty to use the system's terminal.",
                    &[("key", if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" }), ("example", examples)],
                ));
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Fetch automatically")).strong());
                let every = |minutes: u64| match minutes {
                    0 => tr("Off").to_string(),
                    60 => tr("Every hour").to_string(),
                    m => trf("Every {count} minutes", &[("count", &m.to_string())]),
                };
                egui::ComboBox::from_id_salt("fetch")
                    .selected_text(every(*fetch_minutes))
                    .width(160.0)
                    .show_ui(ui, |ui| {
                        for minutes in [0, 5, 15, 30, 60] {
                            if ui.selectable_label(*fetch_minutes == minutes, every(minutes)).clicked()
                                && *fetch_minutes != minutes
                            {
                                *fetch_minutes = minutes;
                                acts.push(Action::SetFetch(minutes));
                            }
                        }
                    });
                ui.weak(
                    tr("Fetches the open repository in the background when you open it and then on this schedule. \
                     Remotes that would ask for a password are skipped."),
                );
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Updates")).strong());
                if ui.checkbox(check_updates, tr("Tell me when a new version of GitMe is out")).changed() {
                    acts.push(Action::SetUpdateCheck(*check_updates));
                }
                ui.weak(tr("Asks GitHub for the latest release at most once a day. Nothing about you or your repositories is sent."));
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Author pictures")).strong());
                if ui.checkbox(gravatar, tr("Show author pictures from Gravatar")).changed() {
                    acts.push(Action::SetGravatar(*gravatar));
                }
                ui.weak(
                    tr("Sends a SHA-256 hash of each visible author's email address to gravatar.com. Pictures are cached \
                     for a week, and authors without one keep their initials."),
                );
                ui.add_space(14.0);
                ui.label(RichText::new(tr("AI commit messages")).strong());
                ui.weak(
                    tr("Optional. Works with any OpenAI-compatible API. When you click the sparkle button in the \
                     commit box, the staged diff is sent to this endpoint; nothing is sent otherwise."),
                );
                ui.add_space(6.0);
                egui::Grid::new("ai")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr("API endpoint URL"));
                        ui.add(
                            egui::TextEdit::singleline(&mut ai.endpoint)
                                .hint_text("https://api.openai.com/v1")
                                .desired_width(380.0),
                        );
                        ui.end_row();
                        ui.label(tr("Model"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut ai.model)
                                    .hint_text(tr("Optional: the endpoint's first model is used"))
                                    .desired_width(if models.is_empty() { 380.0 } else { 270.0 }),
                            );
                            if !models.is_empty() {
                                egui::ComboBox::from_id_salt("models")
                                    .selected_text(tr("Choose"))
                                    .width(100.0)
                                    .show_ui(ui, |ui| {
                                        for model in models.iter() {
                                            ui.selectable_value(&mut ai.model, model.clone(), model);
                                        }
                                    });
                            }
                        });
                        ui.end_row();
                        ui.label(tr("Max input tokens"));
                        ui.add(
                            egui::DragValue::new(&mut ai.max_tokens)
                                .range(1_000..=1_000_000)
                                .speed(100),
                        );
                        ui.end_row();
                        ui.label(tr("API key"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut ai.api_key)
                                    .password(!*show_key)
                                    .hint_text(tr("Leave empty for local models"))
                                    .desired_width(340.0),
                            );
                            let (rect, eye) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::click());
                            icons::eye(ui.painter(), rect.center(), ui.visuals().text_color(), !*show_key);
                            if eye
                                .on_hover_text(if *show_key { tr("Hide key") } else { tr("Show key") })
                                .clicked()
                            {
                                *show_key = !*show_key;
                            }
                        });
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.weak(tr("Stored only in GitMe's settings file, readable by your user account alone."));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let testing = matches!(test, Some(Ok(t)) if t == TESTING);
                    let ready = !ai.endpoint.trim().is_empty() && !testing;
                    if ui.add_enabled(ready, egui::Button::new(tr("Test connection"))).clicked() {
                        *test = Some(Ok(TESTING.into()));
                        acts.push(Action::TestAi(ai.clone()));
                    }
                    match test {
                        Some(Ok(t)) if t == TESTING => {
                            ui.spinner();
                        }
                        Some(Ok(message)) => {
                            ui.colored_label(egui::Color32::from_rgb(108, 192, 112), message.as_str());
                        }
                        Some(Err(e)) => {
                            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                        }
                        None => {}
                    }
                });
                ui.add_space(14.0);
                ui.label(RichText::new(tr("Keyboard shortcuts")).strong());
                ui.add_space(4.0);
                let key = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
                let shortcuts = [
                    (format!("{key}+P"), tr("Find and open a repository")),
                    (format!("{key}+T"), tr("Open a terminal in the repository")),
                    (format!("{key}+O"), tr("Open the repository in your editor")),
                    (format!("F5  or  {key}+R"), tr("Refresh")),
                    (format!("{key}+F"), tr("Search history")),
                    ("Enter  /  Shift+Enter".into(), tr("Next / previous search match")),
                    (format!("{key}+Tab  /  {key}+Shift+Tab"), tr("Next / previous tab")),
                    (format!("{key}+W"), tr("Close the tab")),
                    (format!("{key}+Z"), tr("Undo the last change on the branch")),
                    (format!("{key}+Enter"), tr("Commit")),
                    ("Up  /  Down".into(), tr("Move through commits")),
                    ("Esc".into(), tr("Close the diff, file view, search or dialog")),
                    (format!("{key}+Plus  /  Minus  /  0"), tr("Zoom in, out, reset")),
                ];
                egui::Grid::new("shortcuts")
                    .num_columns(2)
                    .spacing([18.0, 5.0])
                    .show(ui, |ui| {
                        for (keys, action) in &shortcuts {
                            ui.label(RichText::new(keys).monospace());
                            ui.label(*action);
                            ui.end_row();
                        }
                    });
                    });
                ui.add_space(12.0);
                if ui.button(tr("Close")).clicked() {
                    done = Some(None);
                }
            }
            Dialog::Untrusted { path, risks } => {
                ui.label(
                    RichText::new(tr("This repository can make git run programs"))
                        .strong()
                        .size(15.0),
                );
                ui.add_space(6.0);
                let name = path
                    .file_name()
                    .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
                ui.label(trf(
                    "{repository} has settings or hooks that git runs automatically, even while GitMe only reads the \
                     repository:",
                    &[("repository", &name)],
                ));
                ui.add_space(4.0);
                for risk in risks.iter() {
                    ui.label(RichText::new(risk).monospace());
                }
                ui.add_space(6.0);
                ui.label(
                    tr("If you didn't set these up yourself, for example because the repository came from an \
                     archive or another person, open it safely. GitMe then runs git with them turned off."),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(tr("Open safely")).strong()).clicked() {
                        done = Some(Some(Action::Trust(path.clone(), risks.clone(), true)));
                    }
                    if ui
                        .button(tr("Open anyway"))
                        .on_hover_text(tr("Only for repositories you trust"))
                        .clicked()
                    {
                        done = Some(Some(Action::Trust(path.clone(), risks.clone(), false)));
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        done = Some(None);
                    }
                });
            }
            Dialog::Clone { url, parent } => {
                ui.label(RichText::new(tr("Clone repository")).strong().size(15.0));
                ui.add_space(6.0);
                ui.label(tr("Repository URL"));
                name_input(ui, url, "https://github.com/user/project.git");
                ui.add_space(4.0);
                ui.label(tr("Into folder"));
                ui.horizontal(|ui| {
                    if ui.button(tr("Browse…")).clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        *parent = dir.display().to_string();
                    }
                    ui.add(egui::TextEdit::singleline(parent).desired_width(f32::INFINITY));
                });
                let name = clone_name(url);
                let dest = PathBuf::from(parent.trim()).join(name);
                if !name.is_empty() && !parent.trim().is_empty() {
                    ui.weak(trf("Will clone into {folder}", &[("folder", &dest.display().to_string())]));
                }
                let ready = !name.is_empty() && !parent.trim().is_empty();
                let url = url.trim().to_string();
                done = buttons(ui, tr("Clone"), ready).map(|ok| ok.then_some(Action::Clone(url, dest)));
            }
        }
    });
    if resp.should_close() && done.is_none() {
        done = Some(None);
    }
    if let Some(action) = done {
        if let Some(Dialog::Settings {
            ai, editor, terminal, ..
        }) = dialog.as_ref()
        {
            acts.push(Action::SaveAi(ai.clone()));
            acts.push(Action::SetEditor(editor.clone()));
            acts.push(Action::SetTerminal(terminal.clone()));
        }
        acts.extend(action);
        *dialog = None;
    }
}

pub fn credentials(ctx: &egui::Context, prompts: &mut VecDeque<Request>, secret: &mut String) {
    let Some(request) = prompts.front() else { return };
    let visible = request.prompt.trim_start().starts_with("Username");
    let mut answer = None;
    let resp = egui::Modal::new(egui::Id::unique("credentials")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.label(RichText::new(tr("Git needs your credentials")).strong().size(15.0));
        ui.add_space(6.0);
        ui.label(request.prompt.trim_end_matches([':', ' ']));
        ui.add_space(6.0);
        let input = ui.add(
            egui::TextEdit::singleline(secret)
                .password(!visible)
                .desired_width(f32::INFINITY),
        );
        if !input.has_focus() && !input.lost_focus() {
            input.request_focus();
        }
        ui.weak(tr("Sent only to git for this request and never saved by GitMe."));
        answer = buttons(ui, tr("OK"), true);
    });
    if resp.should_close() && answer.is_none() {
        answer = Some(false);
    }
    if let Some(ok) = answer {
        let request = prompts.pop_front().expect("a prompt is shown");
        let _ = request.reply.send(ok.then(|| std::mem::take(secret)));
        secret.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_names_git_would_read_as_options_or_refuse() {
        for bad in [
            "", "-f", "--force", ".hidden", "a..b", "a b", "a~1", "x^", "a:b", "a?", "a*", "a[", "a\\b", "x.lock",
            "a/", "a//b", "@", "a@{1}",
        ] {
            assert!(!valid_ref_name(bad), "{bad:?} should be rejected");
        }
        for good in ["main", "feature/search", "fix-1.2", "v1.0.0", "user@host"] {
            assert!(valid_ref_name(good), "{good:?} should be accepted");
        }
    }

    #[test]
    fn clone_name_never_escapes_the_parent_folder() {
        assert_eq!(clone_name("https://github.com/user/project.git"), "project");
        assert_eq!(clone_name("git@github.com:user/project"), "project");
        assert_eq!(clone_name("https://example.com/.."), "");
        assert_eq!(clone_name("."), "");
    }
}
