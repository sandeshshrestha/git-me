use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Rect, RichText, Sense, UiBuilder, pos2,
    vec2,
};

use super::{Action, Dialog, icons, theme};
use crate::i18n::{self, Language, tr, trf};
use crate::settings::Theme;

const TESTING: &str = "Testing…";

fn row(ui: &mut egui::Ui, title: &str, help: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(14.0);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 0.0),
        Layout::right_to_left(Align::Min),
        |ui| {
            control(ui);
            ui.add_space(16.0);
            ui.vertical(|ui| heading(ui, title, help));
        },
    );
    ui.add_space(14.0);
}

fn heading(ui: &mut egui::Ui, title: &str, help: &str) {
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.label(RichText::new(title).color(ui.visuals().strong_text_color()));
    ui.label(RichText::new(help).size(12.0).color(ui.visuals().weak_text_color()));
}

fn divider(ui: &mut egui::Ui) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

fn switch(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let off = ui.visuals().widgets.active.weak_bg_fill;
    ui.painter()
        .rect_filled(rect, 10.0, off.lerp_to_gamma(theme::ACCENT, t));
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 7.0, Color32::WHITE);
    resp.clicked()
}

fn pills(ui: &mut egui::Ui, labels: &[String], on: impl Fn(usize) -> bool, grouped: bool) -> Option<usize> {
    let font = FontId::proportional(13.0);
    let galleys: Vec<_> = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap(l.clone(), font.clone(), Color32::PLACEHOLDER)
        })
        .collect();
    let gap = if grouped { 2.0 } else { 6.0 };
    let pad = if grouped { 2.0 } else { 0.0 };
    let check = if grouped { 0.0 } else { 16.0 };
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 20.0 + check).collect();
    let total = widths.iter().sum::<f32>() + gap * (widths.len() - 1) as f32 + 2.0 * pad;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 28.0 + 2.0 * pad), Sense::hover());
    let v = ui.visuals().clone();
    if grouped {
        ui.painter().rect_filled(rect, 8.0, v.widgets.inactive.weak_bg_fill);
    }
    let mut x = rect.left() + pad;
    let mut picked = None;
    for (i, (galley, width)) in galleys.into_iter().zip(widths).enumerate() {
        let pill = Rect::from_min_size(pos2(x, rect.top() + pad), vec2(width, 28.0));
        x += width + gap;
        let resp = ui.interact(pill, ui.scope_id().with(("pill", i)), Sense::click());
        let active = on(i);
        let (fill, color) = match (grouped, active) {
            (true, true) => (v.widgets.active.weak_bg_fill, v.strong_text_color()),
            (false, true) => (v.selection.bg_fill, v.strong_text_color()),
            _ if resp.hovered() => (v.widgets.hovered.weak_bg_fill, v.strong_text_color()),
            _ => (Color32::TRANSPARENT, v.weak_text_color()),
        };
        ui.painter().rect_filled(pill, 6.0, fill);
        if !grouped {
            let border = if active {
                theme::ACCENT.gamma_multiply(0.5)
            } else {
                v.widgets.inactive.bg_fill
            };
            ui.painter()
                .rect_stroke(pill, 6.0, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
            if active {
                icons::check(ui.painter(), pos2(pill.left() + 17.0, pill.center().y), color);
            }
        }
        let text_x = pill.left() + 12.0 + if active { check } else { check / 2.0 };
        ui.painter()
            .galley(pos2(text_x, pill.center().y - galley.size().y / 2.0), galley, color);
        if resp.clicked() {
            picked = Some(i);
        }
    }
    picked
}

fn keycaps(ui: &mut egui::Ui, keys: &str) {
    let v = ui.visuals().clone();
    for token in keys.split_whitespace().rev() {
        if token == "/" || token == "or" {
            ui.label(RichText::new("/").color(v.weak_text_color()));
            continue;
        }
        for cap in token.split('+').rev() {
            egui::Frame::new()
                .fill(v.widgets.inactive.weak_bg_fill)
                .stroke(egui::Stroke::new(1.0, v.widgets.active.weak_bg_fill))
                .corner_radius(5)
                .inner_margin(egui::Margin::symmetric(7, 3))
                .show(ui, |ui| ui.label(RichText::new(cap).size(11.5)));
        }
    }
}

pub fn show(ui: &mut egui::Ui, dialog: &mut Dialog, acts: &mut Vec<Action>) -> bool {
    let Dialog::Settings {
        section,
        theme: chosen,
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
    } = dialog
    else {
        return false;
    };
    let key = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
    let sections: [(&str, icons::Draw); 6] = [
        (tr("General"), icons::sliders),
        (tr("Appearance"), icons::contrast),
        (tr("Editor and terminal"), icons::terminal),
        (tr("Fetching"), icons::fetch),
        (tr("AI commit messages"), icons::sparkle),
        (tr("Keyboard shortcuts"), icons::keyboard),
    ];
    let v = ui.visuals().clone();
    let size = vec2(780.0, 580.0).min(ui.ctx().content_rect().size() - vec2(32.0, 32.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let nav = Rect::from_min_max(rect.min, pos2(rect.left() + 210.0, rect.bottom()));
    let corner = CornerRadius {
        nw: 12,
        sw: 12,
        ne: 0,
        se: 0,
    };
    let nav_fill = if v.dark_mode {
        theme::graph_bg(&v)
    } else {
        v.faint_bg_color
    };
    ui.painter().rect_filled(nav, corner, nav_fill);
    ui.painter()
        .vline(nav.right(), nav.y_range(), v.widgets.noninteractive.bg_stroke);
    let semibold = |size: f32| FontId::new(size, FontFamily::Name("semibold".into()));

    ui.scope_builder(UiBuilder::new().max_rect(nav.shrink2(vec2(10.0, 14.0))), |ui| {
        let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        ui.painter().text(
            pos2(title.left() + 10.0, title.center().y - 4.0),
            Align2::LEFT_CENTER,
            tr("Settings"),
            semibold(15.0),
            v.strong_text_color(),
        );
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, (label, draw)) in sections.iter().enumerate() {
            let (item, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            let active = *section == i;
            let fill = if active && v.dark_mode {
                v.selection.bg_fill
            } else if active {
                v.selection.bg_fill.gamma_multiply(0.45)
            } else if resp.hovered() {
                v.widgets.hovered.weak_bg_fill
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(item, 7.0, fill);
            let color = if active || resp.hovered() {
                v.strong_text_color()
            } else {
                v.text_color()
            };
            draw(ui.painter(), pos2(item.left() + 18.0, item.center().y), color);
            ui.painter().text(
                pos2(item.left() + 36.0, item.center().y),
                Align2::LEFT_CENTER,
                *label,
                FontId::proportional(13.0),
                color,
            );
            if resp.clicked() {
                *section = i;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(concat!("GitMe ", env!("CARGO_PKG_VERSION")))
                        .size(12.0)
                        .color(v.weak_text_color()),
                );
            });
        });
    });

    let body = Rect::from_min_max(pos2(nav.right(), rect.top()), rect.max);
    let head = Rect::from_min_size(body.min, vec2(body.width(), 56.0));
    ui.painter().text(
        pos2(head.left() + 24.0, head.center().y),
        Align2::LEFT_CENTER,
        sections[*section].0,
        semibold(15.0),
        v.strong_text_color(),
    );
    ui.painter()
        .hline(head.x_range(), head.bottom(), v.widgets.noninteractive.bg_stroke);
    let close_at = Rect::from_center_size(pos2(head.right() - 27.0, head.center().y), vec2(30.0, 28.0));
    let close = ui
        .scope_builder(UiBuilder::new().max_rect(close_at), |ui| {
            icons::button(ui, true, icons::close).on_hover_text(tr("Close"))
        })
        .inner
        .clicked();

    let content = Rect::from_min_max(
        pos2(body.left() + 24.0, head.bottom() + 1.0),
        pos2(body.right() - 12.0, body.bottom() - 12.0),
    );
    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            match *section {
                0 => {
                    let label = |choice: Language| match choice {
                        Language::System => format!("{} ({})", tr("System"), i18n::system().name()),
                        other => other.name().to_string(),
                    };
                    row(ui, tr("Language"), tr("Follows your system unless you pick another."), |ui| {
                        egui::ComboBox::from_id_salt("language")
                            .selected_text(label(*language))
                            .width(190.0)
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
                    });
                    divider(ui);
                    let zoom = ui.ctx().zoom_factor();
                    let percents = [80, 90, 100, 110, 125, 150, 175, 200];
                    ui.add_space(14.0);
                    heading(
                        ui,
                        tr("Size"),
                        &trf(
                            "Also {key}+Plus, {key}+Minus and {key}+0 anywhere in the app.",
                            &[("key", key)],
                        ),
                    );
                    ui.add_space(10.0);
                    let labels: Vec<String> = percents.iter().map(|p| format!("{p}%")).collect();
                    let on = |i: usize| (zoom - percents[i] as f32 / 100.0).abs() < 0.01;
                    if let Some(i) = pills(ui, &labels, on, true) {
                        acts.push(Action::Zoom(percents[i] as f32 / 100.0));
                    }
                    ui.add_space(14.0);
                    divider(ui);
                    row(
                        ui,
                        tr("Tell me when a new version of GitMe is out"),
                        tr("Asks GitHub for the latest release at most once a day. Nothing about you or your repositories is sent."),
                        |ui| {
                            if switch(ui, check_updates) {
                                acts.push(Action::SetUpdateCheck(*check_updates));
                            }
                        },
                    );
                }
                1 => {
                    row(ui, tr("Theme"), tr("System follows your desktop's light or dark setting."), |ui| {
                        let themes = [(Theme::System, tr("System")), (Theme::Light, tr("Light")), (Theme::Dark, tr("Dark"))];
                        let labels: Vec<String> = themes.iter().map(|(_, l)| l.to_string()).collect();
                        if let Some(i) = pills(ui, &labels, |i| themes[i].0 == *chosen, true)
                            && themes[i].0 != *chosen
                        {
                            *chosen = themes[i].0;
                            acts.push(Action::Theme(*chosen));
                        }
                    });
                    divider(ui);
                    row(
                        ui,
                        tr("Graph columns"),
                        tr("You can also right-click the graph's header to choose them."),
                        |ui| {
                            let labels = [tr("Author"), tr("Date"), tr("SHA")].map(String::from);
                            let state = [columns.author, columns.date, columns.sha];
                            if let Some(i) = pills(ui, &labels, |i| state[i], false) {
                                let flag = [&mut columns.author, &mut columns.date, &mut columns.sha];
                                *flag[i] = !state[i];
                                acts.push(Action::SetColumns(*columns));
                            }
                        },
                    );
                    divider(ui);
                    row(
                        ui,
                        tr("Show author pictures from Gravatar"),
                        tr("Sends a SHA-256 hash of each visible author's email address to gravatar.com. Pictures are cached \
                         for a week, and authors without one keep their initials."),
                        |ui| {
                            if switch(ui, gravatar) {
                                acts.push(Action::SetGravatar(*gravatar));
                            }
                        },
                    );
                }
                2 => {
                    ui.add_space(14.0);
                    heading(
                        ui,
                        tr("Editor"),
                        &trf(
                            "{key}+O opens the repository and Open file opens a file with this command; the path is passed as the last argument.",
                            &[("key", key)],
                        ),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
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
                            .width(160.0)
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
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.add_space(14.0);
                    divider(ui);
                    ui.add_space(14.0);
                    let example = if cfg!(target_os = "macos") {
                        "open -a iTerm"
                    } else if cfg!(windows) {
                        "wt -d"
                    } else {
                        "kitty --directory"
                    };
                    heading(
                        ui,
                        tr("Terminal"),
                        &trf(
                            "{key}+T opens the repository in this terminal; the folder is passed as the last argument, for example \
                             {example}. Leave it empty to use the system's terminal.",
                            &[("key", key), ("example", example)],
                        ),
                    );
                    ui.add_space(10.0);
                    ui.add(
                        egui::TextEdit::singleline(terminal)
                            .hint_text(tr("Automatic"))
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                }
                3 => {
                    let every = |minutes: u64| match minutes {
                        0 => tr("Off").to_string(),
                        60 => tr("Every hour").to_string(),
                        m => trf("Every {count} minutes", &[("count", &m.to_string())]),
                    };
                    row(
                        ui,
                        tr("Fetch automatically"),
                        tr("Fetches the open repository in the background when you open it and then on this schedule. \
                         Remotes that would ask for a password are skipped."),
                        |ui| {
                            egui::ComboBox::from_id_salt("fetch")
                                .selected_text(every(*fetch_minutes))
                                .width(170.0)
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
                        },
                    );
                }
                4 => {
                    ui.add_space(14.0);
                    egui::Frame::new()
                        .fill(v.faint_bg_color)
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_top(|ui| {
                                let (spot, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                let violet = if v.dark_mode {
                                    Color32::from_rgb(166, 128, 255)
                                } else {
                                    Color32::from_rgb(112, 76, 214)
                                };
                                icons::sparkle(ui.painter(), spot.center() + vec2(1.0, 0.0), violet);
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tr(
                                            "Optional. Works with any OpenAI-compatible API. When you click the sparkle button in the \
                                             commit box, the staged diff is sent to this endpoint; nothing is sent otherwise.",
                                        ))
                                        .size(12.0)
                                        .color(v.text_color()),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    ui.add_space(16.0);
                    let field = ui.available_width() - 154.0;
                    egui::Grid::new("ai")
                        .num_columns(2)
                        .min_col_width(140.0)
                        .spacing([14.0, 12.0])
                        .show(ui, |ui| {
                            ui.label(tr("API endpoint URL"));
                            ui.add(
                                egui::TextEdit::singleline(&mut ai.endpoint)
                                    .hint_text("https://api.openai.com/v1")
                                    .desired_width(field),
                            );
                            ui.end_row();
                            ui.label(tr("Model"));
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut ai.model)
                                        .hint_text(tr("Optional: the endpoint's first model is used"))
                                        .desired_width(if models.is_empty() { field } else { field - 110.0 }),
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
                                        .desired_width(field - 34.0),
                                );
                                let eye = icons::button(ui, true, |p, c, color| icons::eye(p, c, color, !*show_key));
                                if eye
                                    .on_hover_text(if *show_key { tr("Hide key") } else { tr("Show key") })
                                    .clicked()
                                {
                                    *show_key = !*show_key;
                                }
                            });
                            ui.end_row();
                            ui.label("");
                            ui.horizontal(|ui| {
                                let testing = matches!(test, Some(Ok(t)) if t == TESTING);
                                let ready = !ai.endpoint.trim().is_empty() && !testing;
                                if ui
                                    .add_enabled(ready, egui::Button::new(tr("Test connection")).min_size(vec2(0.0, 30.0)))
                                    .clicked()
                                {
                                    *test = Some(Ok(TESTING.into()));
                                    acts.push(Action::TestAi(ai.clone()));
                                }
                                match test {
                                    Some(Ok(t)) if t == TESTING => {
                                        ui.spinner();
                                    }
                                    Some(Ok(message)) => {
                                        ui.colored_label(theme::ahead(&v), message.as_str());
                                    }
                                    Some(Err(e)) => {
                                        ui.colored_label(v.error_fg_color, e.as_str());
                                    }
                                    None => {}
                                }
                            });
                            ui.end_row();
                        });
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(tr("Stored only in GitMe's settings file, readable by your user account alone."))
                            .size(12.0)
                            .color(v.weak_text_color()),
                    );
                }
                _ => {
                    let shortcuts = [
                        (format!("{key}+P"), tr("Find and open a repository")),
                        (format!("{key}+F"), tr("Search history")),
                        (format!("{key}+B"), tr("Hide or show the sidebar")),
                        (format!("{key}+T"), tr("Open a terminal in the repository")),
                        (format!("{key}+O"), tr("Open the repository in your editor")),
                        (format!("F5  or  {key}+R"), tr("Refresh")),
                        ("Enter  /  Shift+Enter".into(), tr("Next / previous search match")),
                        (format!("{key}+Tab  /  {key}+Shift+Tab"), tr("Next / previous tab")),
                        (format!("{key}+W"), tr("Close the tab")),
                        (format!("{key}+Z"), tr("Undo the last change on the branch")),
                        (format!("{key}+Enter"), tr("Commit")),
                        ("Up  /  Down".into(), tr("Move through commits")),
                        ("Esc".into(), tr("Close the diff, file view, search, dialog or selected commit")),
                        (format!("{key}+Plus  /  Minus  /  0"), tr("Zoom in, out, reset")),
                    ];
                    ui.add_space(6.0);
                    for (i, (keys, action)) in shortcuts.iter().enumerate() {
                        if i > 0 {
                            divider(ui);
                        }
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 40.0),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                keycaps(ui, keys);
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.label(*action);
                                });
                            },
                        );
                    }
                }
            }
        });
    });
    close
}
