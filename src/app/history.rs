use eframe::egui::{
    self, Align2, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Sense, Shape, Stroke, epaint::CubicBezierShape,
    pos2, vec2,
};

use super::{Action, Dialog, Repo, Selection, confirm, git_action, icons, reset_menu, short, sidebar};
use crate::avatar::Avatars;
use std::collections::HashMap;

use crate::git::{Commit, Oid, Ref, RefKind, Snapshot};
use crate::graph::Row;
use crate::i18n::{tr, trf};
use crate::settings::{GraphColumns, Hidden};

const ROW: f32 = 32.0;
const LANE: f32 = 22.0;
const REFS_W: f32 = 190.0;
const MAX_LANES: usize = 16;
const HEADER: f32 = 22.0;
const PALETTE: [Color32; 8] = [
    Color32::from_rgb(94, 174, 255),
    Color32::from_rgb(255, 159, 67),
    Color32::from_rgb(166, 128, 255),
    Color32::from_rgb(46, 204, 160),
    Color32::from_rgb(255, 107, 129),
    Color32::from_rgb(255, 209, 102),
    Color32::from_rgb(120, 200, 80),
    Color32::from_rgb(230, 120, 220),
];

fn lane_color(i: usize) -> Color32 {
    PALETTE[i % PALETTE.len()]
}

struct Columns {
    graph_left: f32,
    message_left: f32,
    meta_left: f32,
    author: Option<f32>,
    date: Option<f32>,
    sha: Option<f32>,
    right: f32,
}

impl Columns {
    fn new(rect: Rect, lanes: usize, shown: GraphColumns) -> Self {
        let graph_left = rect.left() + REFS_W;
        let message_left = graph_left + lanes.clamp(1, MAX_LANES) as f32 * LANE + 16.0;
        let mut x = rect.right();
        let mut column = |on: bool, width: f32| {
            on.then(|| {
                x -= width;
                x
            })
        };
        let sha = column(shown.sha, 72.0);
        let date = column(shown.date, 150.0);
        let author = column(shown.author, 150.0);
        let room = x - message_left > 230.0;
        Self {
            graph_left,
            message_left,
            meta_left: if room { x } else { rect.right() },
            author: author.filter(|_| room),
            date: date.filter(|_| room),
            sha: sha.filter(|_| room),
            right: rect.right(),
        }
    }

    fn lane_x(&self, lane: usize) -> f32 {
        self.graph_left + 14.0 + lane as f32 * LANE
    }
}

pub fn show(ui: &mut egui::Ui, repo: &mut Repo, shown: GraphColumns, avatars: &Avatars, acts: &mut Vec<Action>) {
    let wip = repo.wip_rows();
    let commits = repo.snap.commits.len();
    let total = wip + commits + usize::from(repo.snap.history.more);

    keyboard(ui, repo, acts);
    search_bar(ui, repo, acts);

    let (header, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::click());
    paint_header(ui, header, &Columns::new(header, repo.snap.layout.width, shown));
    let resp = resp.on_hover_text(tr("Right-click to choose columns"));
    egui::Popup::context_menu(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut columns = shown;
            ui.checkbox(&mut columns.author, tr("Author"));
            ui.checkbox(&mut columns.date, tr("Date"));
            ui.checkbox(&mut columns.sha, tr("SHA"));
            if columns != shown {
                acts.push(Action::SetColumns(columns));
            }
        });

    let mut area = egui::ScrollArea::vertical().auto_shrink(false).id_salt("history");
    if repo.scroll_to.is_some_and(|(i, _)| i >= repo.shown_rows) {
        ui.ctx().request_repaint();
    } else if let Some((i, center)) = repo.scroll_to.take() {
        let top = i as f32 * ROW;
        if center {
            area = area.vertical_scroll_offset((top + ROW / 2.0 - repo.view_h / 2.0).max(0.0));
        } else if top < repo.scroll_y {
            area = area.vertical_scroll_offset(top);
        } else if top + ROW > repo.scroll_y + repo.view_h {
            area = area.vertical_scroll_offset(top + ROW - repo.view_h);
        }
    }

    ui.spacing_mut().item_spacing.y = 0.0;
    let view = &*repo;

    let output = area.show_rows(ui, ROW, total, |ui, range| {
        for i in range {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let cols = Columns::new(rect, view.snap.layout.width, shown);
            if i < wip {
                wip_row(ui, rect, &resp, &cols, view);
                if resp.clicked() {
                    acts.push(Action::Select(Selection::Wip));
                }
            } else if i - wip < commits {
                commit_row(ui, &resp, &cols, view, avatars, i - wip, acts);
            } else if view.loading_more {
                ui.put(rect.shrink(4.0), egui::Spinner::new());
            } else if ui
                .put(rect.shrink(4.0), egui::Button::new(tr("Load more commits")))
                .clicked()
            {
                acts.push(Action::LoadMore);
            }
        }
    });
    repo.scroll_y = output.state.clamped_offset().y;
    repo.view_h = output.inner_rect.height();
    repo.shown_rows = total;
}

fn search_bar(ui: &mut egui::Ui, repo: &mut Repo, acts: &mut Vec<Action>) {
    let Some(search) = &mut repo.search else { return };
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut search.query)
                        .hint_text(tr("Search message, author, hash or file name"))
                        .desired_width(340.0),
                );
                if std::mem::take(&mut search.focus) {
                    edit.request_focus();
                }
                if edit.changed() {
                    acts.push(Action::SearchEdited);
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    let back = ui.input(|i| i.modifiers.shift);
                    acts.push(Action::SearchStep(!back));
                    edit.request_focus();
                }
                let total = search.total;
                if search.seeking {
                    ui.spinner();
                    ui.weak(tr("Loading older history…"));
                } else if !search.query.trim().is_empty() {
                    let searching = search.typed.is_some();
                    match search.current {
                        Some(c) => ui.label(trf(
                            "{current} of {total}",
                            &[("current", &(c + 1).to_string()), ("total", &total.to_string())],
                        )),
                        None if total == 1 => ui.label(tr("1 match")),
                        None if total > 0 => ui.label(trf("{count} matches", &[("count", &total.to_string())])),
                        None if searching => ui.weak(tr("Searching…")),
                        None => ui.weak(tr("No matches")),
                    };
                    let unloaded = total - search.matches.len();
                    if unloaded > 0 {
                        ui.weak(trf("({count} in older history)", &[("count", &unloaded.to_string())]));
                    }
                }
                ui.add_enabled_ui(total > 0 && !search.seeking, |ui| {
                    if ui.button(tr("Previous")).on_hover_text("Shift+Enter").clicked() {
                        acts.push(Action::SearchStep(false));
                    }
                    if ui.button(tr("Next")).on_hover_text("Enter").clicked() {
                        acts.push(Action::SearchStep(true));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Close")).on_hover_text("Esc").clicked() {
                        acts.push(Action::Escape);
                    }
                });
            });
        });
}

fn keyboard(ui: &egui::Ui, repo: &mut Repo, acts: &mut Vec<Action>) {
    if ui.memory(|m| m.focused().is_some()) {
        return;
    }
    let (up, down) = ui.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
        )
    });
    if !up && !down {
        return;
    }
    let wip = repo.wip_rows();
    let rows = wip + repo.snap.commits.len();
    if rows == 0 {
        return;
    }
    let current = match &repo.selection {
        Selection::Wip => (wip == 1).then_some(0),
        Selection::Nothing => None,
        Selection::Commit(hash) => repo.snap.commits.iter().position(|c| c.hash == *hash).map(|i| i + wip),
    };
    let next = match current {
        Some(c) if down => (c + 1).min(rows - 1),
        Some(c) => c.saturating_sub(1),
        None => 0,
    };
    repo.scroll_to = Some((next, false));
    acts.push(if next < wip {
        Action::Select(Selection::Wip)
    } else {
        Action::Select(Selection::Commit(repo.snap.commits[next - wip].hash.to_string()))
    });
}

fn paint_header(ui: &egui::Ui, rect: Rect, cols: &Columns) {
    let painter = ui.painter_at(rect);
    let color = ui.visuals().weak_text_color();
    let font = FontId::proportional(10.5);
    let y = rect.center().y;
    painter.rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
    let label = |x: f32, align: Align2, text: &str| {
        painter.text(pos2(x, y), align, text, font.clone(), color);
    };
    label(rect.left() + 10.0, Align2::LEFT_CENTER, tr("BRANCH / TAG"));
    label(cols.graph_left + 6.0, Align2::LEFT_CENTER, tr("GRAPH"));
    label(cols.message_left + 10.0, Align2::LEFT_CENTER, tr("COMMIT MESSAGE"));
    if let Some(x) = cols.author {
        label(x, Align2::LEFT_CENTER, tr("AUTHOR"));
    }
    if let Some(x) = cols.date {
        label(x, Align2::LEFT_CENTER, tr("DATE"));
    }
    if cols.sha.is_some() {
        label(cols.right - 8.0, Align2::RIGHT_CENTER, tr("SHA"));
    }
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
}

fn curve(painter: &Painter, from: Pos2, to: Pos2, stroke: Stroke, dashed: bool) {
    let ym = (from.y + to.y) / 2.0;
    let points = [from, pos2(from.x, ym), pos2(to.x, ym), to];
    let shape = CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke);
    if dashed {
        painter.extend(Shape::dashed_line(
            &shape.flatten(Some(0.5)),
            Stroke::new(1.5, stroke.color),
            3.0,
            3.0,
        ));
    } else {
        painter.add(shape);
    }
}

fn draw_lines(painter: &Painter, rect: Rect, cols: &Columns, row: &Row) {
    let mid = rect.center().y;
    for seg in &row.segs {
        let stroke = Stroke::new(2.0, lane_color(usize::from(seg.color)));
        let end = if seg.lower { rect.bottom() } else { rect.top() };
        if seg.from == seg.to {
            let x = cols.lane_x(usize::from(seg.from));
            if seg.dashed {
                painter.extend(Shape::dashed_line(
                    &[pos2(x, mid), pos2(x, end)],
                    Stroke::new(1.5, stroke.color),
                    3.0,
                    3.0,
                ));
            } else {
                painter.line_segment([pos2(x, mid), pos2(x, end)], stroke);
            }
        } else if seg.lower {
            curve(
                painter,
                pos2(cols.lane_x(usize::from(seg.from)), mid),
                pos2(cols.lane_x(usize::from(seg.to)), end),
                stroke,
                seg.dashed,
            );
        } else {
            curve(
                painter,
                pos2(cols.lane_x(usize::from(seg.from)), end),
                pos2(cols.lane_x(usize::from(seg.to)), mid),
                stroke,
                seg.dashed,
            );
        }
    }
}

fn initials(name: &str) -> String {
    let mut letters = name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .flat_map(char::to_uppercase);
    let first = letters.next().unwrap_or('?');
    match letters.last() {
        Some(last) => format!("{first}{last}"),
        None => first.to_string(),
    }
}

fn avatar_color(name: &str) -> Color32 {
    let hash = name.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b));
    Color32::from(egui::ecolor::Hsva::new((hash % 360) as f32 / 360.0, 0.45, 0.55, 1.0))
}

fn draw_node(
    painter: &Painter,
    center: Pos2,
    color: Color32,
    commit: &Commit,
    bg: Color32,
    picture: Option<&egui::TextureHandle>,
) {
    if commit.parents.len() > 1 {
        painter.circle_filled(center, 5.5, bg);
        painter.circle_stroke(center, 5.0, Stroke::new(2.0, color));
        return;
    }
    let tile = Rect::from_center_size(center, vec2(21.0, 21.0));
    if let Some(picture) = picture {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.add(egui::epaint::RectShape::filled(tile, 7.0, Color32::WHITE).with_texture(picture.id(), uv));
        painter.rect_stroke(tile, 7.0, Stroke::new(2.0, color), egui::StrokeKind::Outside);
        return;
    }
    painter.rect_filled(tile, 7.0, avatar_color(&commit.author));
    painter.rect_stroke(tile, 7.0, Stroke::new(2.0, color), egui::StrokeKind::Outside);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        initials(&commit.author),
        FontId::proportional(9.5),
        Color32::WHITE,
    );
}

fn row_tint(painter: &Painter, rect: Rect, cols: &Columns, color: Color32, selected: bool, hovered: bool) {
    let row = rect.shrink2(vec2(0.0, 1.0));
    if selected {
        painter.rect_filled(row, 0.0, color.gamma_multiply(0.22));
    } else if hovered {
        painter.rect_filled(row, 0.0, color.gamma_multiply(0.1));
    }
    let accent = Rect::from_min_size(pos2(cols.message_left, rect.top() + 6.0), vec2(3.0, ROW - 12.0));
    painter.rect_filled(accent, 1.5, color);
}

fn wip_row(ui: &egui::Ui, rect: Rect, resp: &egui::Response, cols: &Columns, repo: &Repo) {
    let painter = ui.painter_at(rect);
    let lane = repo.snap.layout.wip_lane;
    let linked = lane.is_some();
    let color = lane.map_or(Color32::GRAY, |(_, c)| lane_color(c));
    let x = cols.lane_x(lane.map_or(0, |(l, _)| l));
    let center = pos2(x, rect.center().y);
    let selected = repo.selection == Selection::Wip;
    row_tint(&painter, rect, cols, color, selected, resp.hovered());

    if linked {
        let dashes = Shape::dashed_line(
            &[pos2(x, center.y + 10.0), pos2(x, rect.bottom())],
            Stroke::new(1.5, color),
            3.0,
            3.0,
        );
        painter.extend(dashes);
    }
    painter.circle_filled(center, 10.0, ui.visuals().panel_fill);
    let circle: Vec<Pos2> = (0..=32)
        .map(|i| center + 10.0 * egui::Vec2::angled(i as f32 / 32.0 * std::f32::consts::TAU))
        .collect();
    painter.extend(Shape::dashed_line(&circle, Stroke::new(1.5, color), 3.0, 2.5));

    let status = &repo.snap.status;
    let count = status.staged.len() + status.unstaged.len();
    let weak = ui.visuals().weak_text_color();
    let font = FontId::proportional(13.0);
    let wip = painter.text(
        pos2(cols.message_left + 12.0, center.y),
        Align2::LEFT_CENTER,
        tr("// WIP"),
        font.clone(),
        weak,
    );
    icons::pencil(
        &painter,
        pos2(wip.right() + 16.0, center.y),
        Color32::from_rgb(229, 160, 60),
    );
    painter.text(
        pos2(wip.right() + 26.0, center.y),
        Align2::LEFT_CENTER,
        count.to_string(),
        font,
        weak,
    );
}

pub struct Label {
    name: String,
    text: String,
    current: bool,
    kind: Option<RefKind>,
    remote: bool,
}

pub fn build_labels(snap: &Snapshot, hidden: &Hidden) -> HashMap<Oid, Vec<Label>> {
    let mut by_commit: HashMap<&str, Vec<&Ref>> = HashMap::new();
    for r in &snap.refs {
        by_commit.entry(r.target.as_str()).or_default().push(r);
    }
    let single_remote = match snap.remotes.as_slice() {
        [remote] => Some(format!("{remote}/")),
        _ => None,
    };
    let tracks = |remote: &str, local: &str| remote.strip_suffix(local).is_some_and(|r| r.ends_with('/'));
    let mut all = HashMap::with_capacity(by_commit.len() + 1);
    for (hash, refs) in by_commit {
        let mut labels = Vec::new();
        for r in &refs {
            let label = |current, remote| Label {
                name: r.name.clone(),
                text: match (&single_remote, r.kind) {
                    (Some(prefix), RefKind::Remote) => {
                        r.name.strip_prefix(prefix.as_str()).unwrap_or(&r.name).to_string()
                    }
                    _ => r.name.clone(),
                },
                current,
                kind: Some(r.kind),
                remote,
            };
            match r.kind {
                RefKind::Local if hidden.hides_local(&r.name) => {}
                RefKind::Remote if hidden.hides_remote(&r.name) => {}
                RefKind::Tag if hidden.hides_tag(&r.name) => {}
                RefKind::Local => {
                    let current = snap.branch.as_deref() == Some(r.name.as_str());
                    let remote = refs
                        .iter()
                        .any(|o| o.kind == RefKind::Remote && tracks(&o.name, &r.name));
                    labels.push(label(current, remote));
                }
                RefKind::Remote => {
                    let paired = refs
                        .iter()
                        .any(|o| o.kind == RefKind::Local && !hidden.hides_local(&o.name) && tracks(&r.name, &o.name));
                    if !paired {
                        labels.push(label(false, true));
                    }
                }
                RefKind::Tag => labels.push(label(false, false)),
            }
        }
        labels.sort_by_key(|l| (!l.current, l.kind != Some(RefKind::Local), l.kind == Some(RefKind::Tag)));
        if !labels.is_empty()
            && let Some(hash) = Oid::parse(hash)
        {
            all.insert(hash, labels);
        }
    }
    if let (None, Some(head)) = (&snap.branch, snap.head.as_deref().and_then(Oid::parse)) {
        let head_label = Label {
            name: "HEAD".into(),
            text: "HEAD".into(),
            current: true,
            kind: None,
            remote: false,
        };
        all.entry(head).or_default().insert(0, head_label);
    }
    all
}

#[allow(clippy::too_many_arguments)]
fn ref_pill(
    painter: &Painter,
    left: f32,
    cy: f32,
    max_w: f32,
    label: &Label,
    color: Color32,
    bg: Color32,
    text: Color32,
) -> Rect {
    let tag = label.kind == Some(RefKind::Tag);
    let local = label.kind == Some(RefKind::Local);
    let fill = if label.current {
        color
    } else {
        color.lerp_to_gamma(bg, 0.78)
    };
    let ink = if label.current { Color32::WHITE } else { text };
    let galley = painter.layout_no_wrap(label.text.clone(), FontId::proportional(12.5), ink);
    let lead = if tag || label.current { 15.0 } else { 0.0 };
    let icons_w = if local { 18.0 } else { 0.0 } + if label.remote { 17.0 } else { 0.0 };
    let text_w = galley.size().x.min(max_w - 14.0 - lead - icons_w);
    let pill = Rect::from_min_size(pos2(left, cy - 11.0), vec2(7.0 + lead + text_w + icons_w + 7.0, 22.0));
    painter.rect_filled(pill, 11.0, fill);
    painter.rect_stroke(pill, 11.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
    let inner = painter.with_clip_rect(pill.shrink(1.0));
    let mut x = pill.left() + 7.0;
    if tag {
        icons::tag(&inner, pos2(x + 5.0, cy), ink);
    } else if label.current {
        icons::check(&inner, pos2(x + 5.0, cy), ink);
    }
    x += lead;
    let text_clip = Rect::from_min_max(pos2(x, pill.top()), pos2(x + text_w, pill.bottom()));
    inner
        .with_clip_rect(text_clip)
        .galley(pos2(x, cy - galley.size().y / 2.0), galley, ink);
    x += text_w;
    if local {
        icons::laptop(&inner, pos2(x + 11.0, cy), ink);
        x += 18.0;
    }
    if label.remote {
        icons::cloud(&inner, pos2(x + 9.0, cy), ink, fill);
    }
    pill
}

fn commit_row(
    ui: &mut egui::Ui,
    resp: &egui::Response,
    cols: &Columns,
    repo: &Repo,
    avatars: &Avatars,
    index: usize,
    acts: &mut Vec<Action>,
) {
    let rect = resp.rect;
    let commit = &repo.snap.commits[index];
    let row = &repo.snap.graph[index];
    let selected =
        matches!(&repo.selection, Selection::Commit(h) if commit.hash == *h) || repo.marked.contains(&commit.hash);
    let color = lane_color(usize::from(row.color));
    let node = pos2(cols.lane_x(usize::from(row.col)), rect.center().y);
    let painter = ui.painter_at(rect);

    if let Some(search) = &repo.search
        && let Ok(position) = search.matches.binary_search(&index)
    {
        let strength = if search.current == Some(position) { 0.3 } else { 0.14 };
        painter.rect_filled(
            rect.shrink2(vec2(0.0, 1.0)),
            0.0,
            Color32::from_rgb(255, 190, 70).gamma_multiply(strength),
        );
    }
    row_tint(&painter, rect, cols, color, selected, ui.rect_contains_pointer(rect));

    let graph = painter.with_clip_rect(Rect::from_min_max(
        pos2(rect.left(), rect.top()),
        pos2(cols.message_left, rect.bottom()),
    ));
    draw_lines(&graph, rect, cols, row);

    let labels = repo.labels.get(&commit.hash).map_or(&[][..], Vec::as_slice);
    if let Some(first) = labels.first() {
        let refs_painter =
            painter.with_clip_rect(Rect::from_min_max(rect.min, pos2(cols.graph_left - 4.0, rect.bottom())));
        let visuals = ui.visuals();
        let (bg, ink) = (visuals.panel_fill, visuals.strong_text_color());
        let more = (labels.len() > 1)
            .then(|| refs_painter.layout_no_wrap(format!("+{}", labels.len() - 1), FontId::proportional(11.5), ink));
        let chip_w = more.as_ref().map_or(0.0, |g| g.size().x + 15.0);
        let left = rect.left() + 10.0;
        let pill = ref_pill(
            &refs_painter,
            left,
            node.y,
            REFS_W - 34.0 - chip_w,
            first,
            color,
            bg,
            ink,
        );
        let mut hit = pill;
        if let Some(galley) = more {
            let chip = Rect::from_min_size(pos2(pill.right() + 3.0, pill.top()), vec2(chip_w - 3.0, pill.height()));
            refs_painter.rect_filled(chip, 6.0, color.lerp_to_gamma(bg, 0.78));
            refs_painter.rect_stroke(chip, 6.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
            refs_painter.galley(chip.center() - galley.size() / 2.0, galley, ink);
            hit = hit.union(chip);
        }
        graph.line_segment(
            [pos2(hit.right(), node.y), node],
            Stroke::new(1.5, color.gamma_multiply(0.8)),
        );
        let id = egui::Id::unique(("labels", commit.hash));
        if labels.len() == 1 {
            let pill_resp = ui.interact(pill, id, Sense::click()).on_hover_text(&first.name);
            label_actions(&pill_resp, repo, commit, first, acts);
        } else {
            label_list(ui, id, hit, color, labels, repo, commit, acts);
        }
    }

    let stash = repo.snap.stashes.iter().find(|s| commit.hash == s.hash);
    if stash.is_some() {
        let bg = ui.visuals().panel_fill;
        let box_rect = Rect::from_center_size(node, vec2(18.0, 18.0));
        graph.rect_filled(box_rect, 4.0, bg);
        graph.rect_stroke(box_rect, 4.0, Stroke::new(2.0, color), egui::StrokeKind::Inside);
        graph.line_segment(
            [node + vec2(-4.0, -1.0), node + vec2(4.0, -1.0)],
            Stroke::new(1.5, color),
        );
        graph.line_segment([node + vec2(-4.0, 3.0), node + vec2(4.0, 3.0)], Stroke::new(1.5, color));
    } else {
        draw_node(
            &graph,
            node,
            color,
            commit,
            ui.visuals().panel_fill,
            avatars.get(&commit.email),
        );
    }

    let visuals = ui.visuals();
    let strong = visuals.strong_text_color();
    let weak = visuals.weak_text_color();
    let font = FontId::proportional(13.5);
    let message = Rect::from_min_max(
        pos2(cols.message_left + 12.0, rect.top()),
        pos2(cols.meta_left - 12.0, rect.bottom()),
    );
    let message_painter = painter.with_clip_rect(message);
    let subject = message_painter.text(
        pos2(message.left(), node.y),
        Align2::LEFT_CENTER,
        &commit.subject,
        font.clone(),
        strong,
    );
    if !commit.body.is_empty() {
        message_painter.text(
            pos2(subject.right() + 12.0, node.y),
            Align2::LEFT_CENTER,
            &commit.body,
            FontId::proportional(13.0),
            weak,
        );
    }

    if let Some(x) = cols.author {
        let author = Rect::from_min_max(
            pos2(x, rect.top()),
            pos2(cols.date.or(cols.sha).unwrap_or(cols.right) - 8.0, rect.bottom()),
        );
        painter.with_clip_rect(author).text(
            pos2(author.left(), node.y),
            Align2::LEFT_CENTER,
            &commit.author,
            font.clone(),
            weak,
        );
    }
    if let Some(x) = cols.date {
        let date = Rect::from_min_max(
            pos2(x, rect.top()),
            pos2(cols.sha.unwrap_or(cols.right) - 8.0, rect.bottom()),
        );
        painter.with_clip_rect(date).text(
            pos2(x, node.y),
            Align2::LEFT_CENTER,
            &commit.date,
            FontId::proportional(12.5),
            weak,
        );
    }
    if cols.sha.is_some() {
        painter.text(
            pos2(cols.right - 8.0, node.y),
            Align2::RIGHT_CENTER,
            format!("{:.7}", commit.hash),
            FontId::monospace(12.0),
            weak,
        );
    }

    if resp.clicked() {
        let modifiers = ui.input(|i| i.modifiers);
        if modifiers.command || modifiers.shift {
            acts.push(Action::SetMarks(marks_after_click(repo, index, modifiers.shift)));
        } else {
            acts.push(Action::Select(Selection::Commit(commit.hash.to_string())));
        }
    }
    match stash {
        Some(stash) => resp.context_menu(|ui| sidebar::stash_menu(ui, stash, acts)),
        None if repo.marked.len() > 1 && repo.marked.contains(&commit.hash) => {
            resp.context_menu(|ui| marked_menu(ui, repo, acts))
        }
        None => resp.context_menu(|ui| commit_menu(ui, repo, commit, acts)),
    };
}

#[allow(clippy::too_many_arguments)]
fn label_list(
    ui: &egui::Ui,
    id: egui::Id,
    hit: Rect,
    color: Color32,
    labels: &[Label],
    repo: &Repo,
    commit: &Commit,
    acts: &mut Vec<Action>,
) {
    let ctx = ui.ctx();
    let pointer = ctx.pointer_hover_pos();
    let shown: Option<Rect> = ctx.memory(|m| m.data.get_temp(id));
    let over = |r: Rect| pointer.is_some_and(|p| r.contains(p));
    let keep = shown.is_some_and(|r| over(r.expand(4.0)) || egui::Popup::is_any_open(ctx));
    if !ui.rect_contains_pointer(hit) && !keep {
        if shown.is_some() {
            ctx.memory_mut(|m| m.data.remove::<Rect>(id));
        }
        return;
    }
    let area = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(hit.min - vec2(6.0, 6.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(5).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for label in labels {
                    let (rect, resp) = ui.allocate_exact_size(vec2(REFS_W - 20.0, 22.0), Sense::click());
                    let visuals = ui.visuals();
                    ref_pill(
                        ui.painter(),
                        rect.left(),
                        rect.center().y,
                        REFS_W - 20.0,
                        label,
                        color,
                        visuals.panel_fill,
                        visuals.strong_text_color(),
                    );
                    label_actions(&resp.on_hover_text(&label.name), repo, commit, label, acts);
                }
            });
        });
    ctx.memory_mut(|m| m.data.insert_temp(id, area.response.rect));
}

fn label_actions(resp: &egui::Response, repo: &Repo, commit: &Commit, label: &Label, acts: &mut Vec<Action>) {
    let snap = &repo.snap;
    let found = snap
        .refs
        .iter()
        .find(|r| Some(r.kind) == label.kind && r.name == label.name);
    let checkout = match found {
        _ if !resp.double_clicked() || label.current => None,
        Some(r) if r.kind == RefKind::Local => Some(git_action(&["switch", &r.name])),
        Some(r) if r.kind == RefKind::Remote => {
            sidebar::remote_of(snap, r).map(|remote| sidebar::checkout_remote(snap, r, &format!("{remote}/")))
        }
        _ => None,
    };
    if let Some(checkout) = checkout {
        acts.push(checkout);
    } else if resp.clicked() {
        acts.push(Action::Select(Selection::Commit(commit.hash.to_string())));
    }
    resp.context_menu(|ui| match found {
        Some(r) => sidebar::ref_menu(ui, snap, r, acts),
        None => commit_menu(ui, repo, commit, acts),
    });
}

fn marks_after_click(repo: &Repo, index: usize, range: bool) -> std::collections::BTreeSet<Oid> {
    let commits = &repo.snap.commits;
    let mut marks = repo.marked.clone();
    let current = match &repo.selection {
        Selection::Commit(hash) => commits.iter().position(|c| c.hash == *hash),
        Selection::Wip | Selection::Nothing => None,
    };
    if marks.is_empty()
        && let Some(i) = current
    {
        marks.insert(commits[i].hash);
    }
    let hash = commits[index].hash;
    match current {
        Some(from) if range => {
            let (a, b) = (from.min(index), from.max(index));
            let span = &commits[a..=b];
            let mut below = std::collections::BTreeSet::from([span[0].hash]);
            for c in span {
                if below.contains(&c.hash) {
                    below.extend(c.parents.iter().copied());
                }
            }
            let mut path = std::collections::BTreeSet::from([commits[b].hash]);
            for c in span.iter().rev() {
                if below.contains(&c.hash) && c.parents.iter().any(|p| path.contains(p)) {
                    path.insert(c.hash);
                }
            }
            if path.contains(&span[0].hash) {
                marks.extend(path);
            } else {
                marks.extend(span.iter().map(|c| c.hash));
            }
        }
        _ => {
            if !marks.remove(&hash) {
                marks.insert(hash);
            }
        }
    }
    marks
}

fn marked_menu(ui: &mut egui::Ui, repo: &Repo, acts: &mut Vec<Action>) {
    let picked: Vec<&Commit> = repo
        .snap
        .commits
        .iter()
        .filter(|c| repo.marked.contains(&c.hash))
        .collect();
    let n = picked.len();
    let merges = picked.iter().any(|c| c.parents.len() > 1);
    let mainline: &[&str] = if merges { &["-m", "1"] } else { &[] };
    ui.weak(trf("{count} commits selected", &[("count", &n.to_string())]));
    if n == 2
        && ui
            .button(tr("Compare these 2 commits"))
            .on_hover_text(tr("Every file that differs between them"))
            .clicked()
    {
        acts.push(Action::Compare(picked[1].hash.to_string(), picked[0].hash.to_string()));
    }
    if ui
        .button(trf("Cherry-pick {count} commits", &[("count", &n.to_string())]))
        .on_hover_text(tr("Applied oldest first"))
        .clicked()
    {
        let hashes: Vec<String> = picked.iter().rev().map(|c| c.hash.to_string()).collect();
        let hashes: Vec<&str> = hashes.iter().map(String::as_str).collect();
        acts.push(git_action(&[&["cherry-pick"], mainline, &hashes].concat()));
    }
    if ui
        .button(trf(
            "Cherry-pick {count} commits without committing",
            &[("count", &n.to_string())],
        ))
        .on_hover_text(tr("Applies the changes and leaves them staged"))
        .clicked()
    {
        let hashes: Vec<String> = picked.iter().rev().map(|c| c.hash.to_string()).collect();
        let hashes: Vec<&str> = hashes.iter().map(String::as_str).collect();
        acts.push(git_action(
            &[&["cherry-pick", "--no-commit"], mainline, &hashes].concat(),
        ));
    }
    if ui
        .button(trf("Revert {count} commits", &[("count", &n.to_string())]))
        .on_hover_text(tr("Reverted newest first"))
        .clicked()
    {
        let hashes: Vec<String> = picked.iter().map(|c| c.hash.to_string()).collect();
        let hashes: Vec<&str> = hashes.iter().map(String::as_str).collect();
        acts.push(git_action(&[&["revert", "--no-edit"], mainline, &hashes].concat()));
    }
    if let Some(head) = &repo.snap.branch
        && picked.iter().all(|c| c.parents.len() == 1)
    {
        let hashes: Vec<String> = picked.iter().map(|c| c.hash.to_string()).collect();
        let hashes: Vec<&str> = hashes.iter().map(String::as_str).collect();
        if ui
            .button(trf("Squash {count} commits", &[("count", &n.to_string())]))
            .on_hover_text(tr("Combined into the oldest one, keeping every message"))
            .clicked()
        {
            acts.push(git_action(&[&["rebase", "-i", "squash"], &hashes[..]].concat()));
        }
        move_buttons(ui, repo, &hashes, acts);
        if ui
            .button(trf("Drop {count} commits…", &[("count", &n.to_string())]))
            .clicked()
        {
            acts.push(confirm(
                trf(
                    "Drop {count} commits from {head}? Their changes are removed and the commits after them are rewritten, so a pushed branch then needs a force push.",
                    &[("count", &n.to_string()), ("head", head)],
                ),
                &[&["rebase", "-i", "drop"], &hashes[..]].concat(),
            ));
        }
    }
    ui.separator();
    if ui.button(tr("Clear selection")).clicked() {
        acts.push(Action::SetMarks(Default::default()));
    }
}

fn move_buttons(ui: &mut egui::Ui, repo: &Repo, hashes: &[&str], acts: &mut Vec<Action>) {
    if repo.snap.head.as_deref() != Some(hashes[0])
        && ui
            .button(tr("Move up"))
            .on_hover_text(tr("Swaps places with the commit above"))
            .clicked()
    {
        acts.push(git_action(&[&["rebase", "-i", "up"], hashes].concat()));
    }
    if ui
        .button(tr("Move down"))
        .on_hover_text(tr("Swaps places with the commit below"))
        .clicked()
    {
        acts.push(git_action(&[&["rebase", "-i", "down"], hashes].concat()));
    }
}

fn commit_menu(ui: &mut egui::Ui, repo: &Repo, commit: &Commit, acts: &mut Vec<Action>) {
    let hash = &commit.hash.to_string();
    let head = repo.snap.branch.as_deref().unwrap_or("HEAD");
    if ui.button(tr("Checkout this commit")).clicked() {
        acts.push(git_action(&["switch", "--detach", hash]));
    }
    if ui.button(tr("New branch here…")).clicked() {
        acts.push(Action::Dialog(Dialog::Branch {
            at: hash.to_string(),
            name: String::new(),
            checkout: true,
        }));
    }
    if ui.button(tr("New tag here…")).clicked() {
        acts.push(Action::Dialog(Dialog::Tag {
            at: hash.to_string(),
            name: String::new(),
        }));
    }
    ui.separator();
    let mainline: &[&str] = if commit.parents.len() > 1 { &["-m", "1"] } else { &[] };
    if ui.button(tr("Cherry-pick")).clicked() {
        acts.push(git_action(&[&["cherry-pick"], mainline, &[hash]].concat()));
    }
    if ui
        .button(tr("Cherry-pick without committing"))
        .on_hover_text(tr("Applies the changes and leaves them staged"))
        .clicked()
    {
        acts.push(git_action(
            &[&["cherry-pick", "--no-commit"], mainline, &[hash]].concat(),
        ));
    }
    if ui.button(tr("Revert")).clicked() {
        acts.push(git_action(&[&["revert", "--no-edit"], mainline, &[hash]].concat()));
    }
    reset_menu(
        ui,
        trf("Reset {head} to here", &[("head", head)]),
        head,
        hash,
        short(hash),
        acts,
    );
    if repo.snap.branch.is_some()
        && repo.snap.head.as_deref() != Some(hash)
        && ui
            .button(tr("Interactive rebase from here…"))
            .on_hover_text(tr("Reorder, squash, edit or drop the commits made after this one"))
            .clicked()
    {
        acts.push(Action::PlanRebase(hash.to_string()));
    }
    if repo.snap.branch.is_some() && commit.parents.len() == 1 {
        move_buttons(ui, repo, &[hash], acts);
        if ui.button(tr("Drop commit…")).clicked() {
            acts.push(confirm(
                trf(
                    "Drop commit {commit} from {head}? Its changes are removed and the commits after it are rewritten, so a pushed branch then needs a force push.",
                    &[("commit", short(hash)), ("head", head)],
                ),
                &["rebase", "-i", "drop", hash],
            ));
        }
    }
    ui.separator();
    if ui.button(tr("Copy commit hash")).clicked() {
        ui.ctx().copy_text(hash.to_string());
    }
}
