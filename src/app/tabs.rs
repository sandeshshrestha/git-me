use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use eframe::egui;

use super::{Action, GitMe, Repo, hint, icons, theme, tilde};
use crate::i18n::tr;

impl GitMe {
    pub(super) fn tab_paths(&self) -> Vec<&PathBuf> {
        let mut paths: Vec<&PathBuf> = self.others.iter().map(|r| &r.path).collect();
        if let Some(repo) = &self.repo {
            paths.insert(self.active, &repo.path);
        }
        paths
    }

    pub(super) fn save_tabs(&mut self) {
        self.settings.tabs = self.tab_paths().into_iter().cloned().collect();
        self.settings.last = self.repo.as_ref().map(|r| r.path.clone());
        self.settings.save();
    }

    pub(super) fn show_title(&self, ctx: &egui::Context) {
        let title = self
            .repo
            .as_ref()
            .map_or("GitMe".into(), |r| format!("{} - GitMe", r.name));
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    pub(super) fn switch_tab(&mut self, ctx: &egui::Context, index: usize) {
        if index == self.active || index > self.others.len() {
            return;
        }
        let Some(current) = self.repo.take() else { return };
        self.others.insert(self.active, current);
        let next = self.others.remove(index);
        let stale = next.dirty.swap(false, Ordering::Relaxed);
        self.repo = Some(next);
        self.active = index;
        self.show_title(ctx);
        self.save_tabs();
        if stale {
            self.refresh();
        }
    }

    pub(super) fn close_tab(&mut self, ctx: &egui::Context, index: usize) {
        if index == self.active {
            self.repo = None;
            if !self.others.is_empty() {
                self.active = index.min(self.others.len() - 1);
                self.repo = Some(self.others.remove(self.active));
                self.refresh();
            }
        } else if index < self.active {
            self.others.remove(index);
            self.active -= 1;
        } else if index <= self.others.len() {
            self.others.remove(index - 1);
        }
        self.show_title(ctx);
        self.save_tabs();
    }

    pub(super) fn close_other_tabs(&mut self, ctx: &egui::Context, index: usize) {
        self.switch_tab(ctx, index);
        self.others.clear();
        self.active = 0;
        self.save_tabs();
    }

    pub(super) fn close_all_tabs(&mut self, ctx: &egui::Context) {
        self.others.clear();
        self.repo = None;
        self.active = 0;
        self.show_title(ctx);
        self.save_tabs();
    }

    pub(super) fn tab_mut<'a>(repo: &'a mut Option<Repo>, others: &'a mut [Repo], path: &Path) -> Option<&'a mut Repo> {
        match repo {
            Some(repo) if repo.path == path => Some(repo),
            _ => others.iter_mut().find(|r| r.path == path),
        }
    }

    pub(super) fn tab_bar(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let paths = self.tab_paths();
        let bar = ui.visuals().extreme_bg_color;
        egui::Panel::top("tabs")
            .frame(egui::Frame::new().fill(bar).inner_margin(egui::Margin::symmetric(8, 5)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (i, path) in paths.iter().enumerate() {
                        let name = path
                            .file_name()
                            .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
                        let active = i == self.active;
                        let visuals = ui.visuals();
                        let color = if active {
                            visuals.strong_text_color()
                        } else {
                            visuals.weak_text_color()
                        };
                        let galley = ui
                            .painter()
                            .layout_no_wrap(name, egui::FontId::proportional(13.0), color);
                        let icon = if active { 22.0 } else { 0.0 };
                        let size = egui::vec2((galley.size().x + icon + 46.0).min(240.0), 30.0);
                        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                        let hovered = ui.rect_contains_pointer(rect);
                        let painter = ui.painter_at(rect);
                        if active || hovered {
                            painter.rect_filled(rect, 7.0, ui.visuals().widgets.inactive.weak_bg_fill);
                        }
                        let mut x = rect.left() + 12.0;
                        if active {
                            icons::folder(&painter, egui::pos2(x + 7.0, rect.center().y), theme::ACCENT);
                            x += icon;
                        }
                        let text_clip =
                            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - 30.0, rect.bottom()));
                        painter.with_clip_rect(text_clip).galley(
                            egui::pos2(x, rect.center().y - galley.size().y / 2.0),
                            galley,
                            color,
                        );
                        let close = egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 17.0, rect.center().y),
                            egui::vec2(22.0, 22.0),
                        );
                        let close_resp = ui.interact(close, resp.id.with("close"), egui::Sense::click());
                        if active || hovered {
                            if close_resp.hovered() {
                                painter.rect_filled(close, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
                            }
                            let c = close.center();
                            let stroke = egui::Stroke::new(1.5, color);
                            painter.line_segment([c + egui::vec2(-3.5, -3.5), c + egui::vec2(3.5, 3.5)], stroke);
                            painter.line_segment([c + egui::vec2(-3.5, 3.5), c + egui::vec2(3.5, -3.5)], stroke);
                        }
                        if close_resp.clicked() || resp.middle_clicked() {
                            acts.push(Action::CloseTab(i));
                        } else if resp.clicked() {
                            acts.push(Action::SwitchTab(i));
                        }
                        resp.on_hover_text(tilde(path)).context_menu(|ui| {
                            if ui.button(tr("Close tab")).clicked() {
                                acts.push(Action::CloseTab(i));
                            }
                            if ui.button(tr("Close other tabs")).clicked() {
                                acts.push(Action::CloseOtherTabs(i));
                            }
                            if ui.button(tr("Close all tabs")).clicked() {
                                acts.push(Action::CloseAllTabs);
                            }
                        });
                    }
                    let add = icons::button(ui, true, icons::plus);
                    if hint(
                        add,
                        tr("New tab  (Ctrl+P)"),
                        tr("Find and open another repository in a new tab."),
                        None,
                    )
                    .clicked()
                    {
                        acts.push(Action::Palette);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        self.repo_menu(ui, acts);
                    });
                });
            });
    }
}
