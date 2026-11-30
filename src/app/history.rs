use std::f32::consts::FRAC_PI_2;

use eframe::egui::{
    self, Align2, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Sense, Shape, Stroke, pos2, vec2,
};

use super::{Action, Dialog, Repo, Selection, confirm, git_action, icons, short};
use crate::git::{Commit, RefKind};
use crate::graph::Row;

const ROW: f32 = 32.0;
const LANE: f32 = 22.0;
const REFS_W: f32 = 190.0;
const MAX_LANES: usize = 16;
const HEADER: f32 = 22.0;
const PALETTE: [Color32; 8] = [
    Color32::from_rgb(32, 160, 192),
    Color32::from_rgb(47, 111, 235),
    Color32::from_rgb(160, 32, 208),
    Color32::from_rgb(222, 38, 160),
    Color32::from_rgb(214, 36, 36),
    Color32::from_rgb(232, 137, 12),
    Color32::from_rgb(52, 176, 74),
    Color32::from_rgb(196, 176, 0),
];

fn lane_color(i: usize) -> Color32 {
    PALETTE[i % PALETTE.len()]
}

struct Columns {
    graph_left: f32,
    message_left: f32,
    meta_left: f32,
    right: f32,
}

impl Columns {
    fn new(rect: Rect, lanes: usize) -> Self {
        let graph_left = rect.left() + REFS_W;
        let message_left = graph_left + lanes.clamp(1, MAX_LANES) as f32 * LANE + 16.0;
        let meta_w = if rect.right() - message_left > 560.0 {
            330.0
        } else {
            0.0
        };
        Self {
            graph_left,
            message_left,
            meta_left: rect.right() - meta_w,
            right: rect.right(),
        }
    }

    fn lane_x(&self, lane: usize) -> f32 {
        self.graph_left + 14.0 + lane as f32 * LANE
    }
}

pub fn show(ui: &mut egui::Ui, repo: &mut Repo, acts: &mut Vec<Action>) {
    let wip = repo.wip_rows();
    let commits = repo.snap.commits.len();
    let total = wip + commits + usize::from(repo.snap.more);

    keyboard(ui, repo, acts);

    let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
    paint_header(ui, header, &Columns::new(header, repo.snap.lanes));

    let mut area = egui::ScrollArea::vertical().auto_shrink(false).id_salt("history");
    if let Some(i) = repo.scroll_to.take() {
        let top = i as f32 * ROW;
        if top < repo.scroll_y {
            area = area.vertical_scroll_offset(top);
        } else if top + ROW > repo.scroll_y + repo.view_h {
            area = area.vertical_scroll_offset(top + ROW - repo.view_h);
        }
    }

    ui.spacing_mut().item_spacing.y = 0.0;
    let view = &*repo;
    let head_row = view
        .snap
        .head
        .as_ref()
        .and_then(|h| view.snap.commits.iter().position(|c| &c.hash == h));

    let output = area.show_rows(ui, ROW, total, |ui, range| {
        for i in range {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let cols = Columns::new(rect, view.snap.lanes);
            if i < wip {
                wip_row(ui, rect, &resp, &cols, view, head_row);
                if resp.clicked() {
                    acts.push(Action::Select(Selection::Wip));
                }
            } else if i - wip < commits {
                commit_row(ui, rect, &resp, &cols, view, i - wip, acts);
            } else if ui
                .put(rect.shrink(4.0), egui::Button::new("Load more commits"))
                .clicked()
            {
                acts.push(Action::LoadMore);
            }
        }
    });
    repo.scroll_y = output.state.clamped_offset().y;
    repo.view_h = output.inner_rect.height();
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
        Selection::Commit(hash) => repo.snap.commits.iter().position(|c| &c.hash == hash).map(|i| i + wip),
    };
    let next = match current {
        Some(c) if down => (c + 1).min(rows - 1),
        Some(c) => c.saturating_sub(1),
        None => 0,
    };
    repo.scroll_to = Some(next);
    acts.push(if next < wip {
        Action::Select(Selection::Wip)
    } else {
        Action::Select(Selection::Commit(repo.snap.commits[next - wip].hash.clone()))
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
    label(rect.left() + 10.0, Align2::LEFT_CENTER, "BRANCH / TAG");
    label(cols.graph_left + 6.0, Align2::LEFT_CENTER, "GRAPH");
    label(cols.message_left + 10.0, Align2::LEFT_CENTER, "COMMIT MESSAGE");
    if cols.meta_left < cols.right {
        label(cols.meta_left, Align2::LEFT_CENTER, "AUTHOR");
        label(cols.right - 194.0, Align2::LEFT_CENTER, "DATE");
        label(cols.right - 8.0, Align2::RIGHT_CENTER, "SHA");
    }
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
}

fn elbow(painter: &Painter, y: f32, node_x: f32, lane_x: f32, end_y: f32, stroke: Stroke) {
    let sx = (lane_x - node_x).signum();
    let sy = (end_y - y).signum();
    let r = 8.0_f32.min((lane_x - node_x).abs()).min((end_y - y).abs());
    let mut points = vec![pos2(node_x, y)];
    for step in 0..=6 {
        let angle = step as f32 / 6.0 * FRAC_PI_2;
        points.push(pos2(
            lane_x - sx * r + sx * r * angle.sin(),
            y + sy * r - sy * r * angle.cos(),
        ));
    }
    points.push(pos2(lane_x, end_y));
    painter.add(Shape::line(points, stroke));
}

fn draw_lines(painter: &Painter, rect: Rect, cols: &Columns, row: &Row) {
    let mid = rect.center().y;
    for seg in &row.segs {
        let stroke = Stroke::new(2.0, lane_color(seg.color));
        let end = if seg.lower { rect.bottom() } else { rect.top() };
        if seg.from == seg.to {
            let x = cols.lane_x(seg.from);
            painter.line_segment([pos2(x, mid), pos2(x, end)], stroke);
        } else if seg.lower {
            elbow(painter, mid, cols.lane_x(seg.from), cols.lane_x(seg.to), end, stroke);
        } else {
            elbow(painter, mid, cols.lane_x(seg.to), cols.lane_x(seg.from), end, stroke);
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

fn draw_node(painter: &Painter, center: Pos2, color: Color32, commit: &Commit) {
    if commit.parents.len() > 1 {
        painter.circle_filled(center, 5.0, color);
        return;
    }
    painter.circle_filled(center, 11.0, color);
    painter.circle_filled(center, 9.0, avatar_color(&commit.author));
    painter.text(
        center,
        Align2::CENTER_CENTER,
        initials(&commit.author),
        FontId::proportional(9.5),
        Color32::WHITE,
    );
}

fn row_tint(painter: &Painter, rect: Rect, cols: &Columns, node_x: f32, color: Color32, selected: bool, hovered: bool) {
    let alpha = if selected {
        0.45
    } else if hovered {
        0.24
    } else {
        0.12
    };
    let band = Rect::from_min_max(
        pos2(node_x, rect.top() + 1.0),
        pos2(cols.message_left, rect.bottom() - 1.0),
    );
    painter.rect_filled(band, 0.0, color.gamma_multiply(alpha));
    if selected || hovered {
        let rest = Rect::from_min_max(
            pos2(cols.message_left, rect.top() + 1.0),
            pos2(rect.right(), rect.bottom() - 1.0),
        );
        painter.rect_filled(rest, 0.0, color.gamma_multiply(alpha * 0.6));
    }
    painter.rect_filled(
        Rect::from_min_size(pos2(cols.message_left, rect.top() + 1.0), vec2(3.0, ROW - 2.0)),
        0.0,
        color,
    );
}

fn wip_row(ui: &egui::Ui, rect: Rect, resp: &egui::Response, cols: &Columns, repo: &Repo, head_row: Option<usize>) {
    let painter = ui.painter_at(rect);
    let head_col = head_row.map_or(0, |i| repo.snap.graph[i].col);
    let color = head_row.map_or(Color32::GRAY, |i| lane_color(repo.snap.graph[i].color));
    let x = cols.lane_x(head_col);
    let center = pos2(x, rect.center().y);
    let selected = repo.selection == Selection::Wip;
    row_tint(&painter, rect, cols, x, color, selected, resp.hovered());

    if head_row == Some(0) {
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
        "// WIP",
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

struct Label {
    text: String,
    current: bool,
    local: bool,
    remote: bool,
    tag: bool,
}

fn labels(repo: &Repo, commit: &Commit) -> Vec<Label> {
    let mut labels = Vec::new();
    let Some(indices) = repo.refs_at.get(&commit.hash) else {
        return labels;
    };
    let refs: Vec<_> = indices.iter().map(|&i| &repo.snap.refs[i]).collect();
    let tracks = |remote: &str, local: &str| remote.strip_suffix(local).is_some_and(|r| r.ends_with('/'));
    for r in &refs {
        let label = |current, local, remote, tag| Label {
            text: r.name.clone(),
            current,
            local,
            remote,
            tag,
        };
        match r.kind {
            RefKind::Local if repo.hidden.hides_local(&r.name) => {}
            RefKind::Remote if repo.hidden.hides_remote(&r.name) => {}
            RefKind::Local => {
                let current = repo.snap.branch.as_deref() == Some(r.name.as_str());
                let remote = refs
                    .iter()
                    .any(|o| o.kind == RefKind::Remote && tracks(&o.name, &r.name));
                labels.push(label(current, true, remote, false));
            }
            RefKind::Remote => {
                let paired = refs
                    .iter()
                    .any(|o| o.kind == RefKind::Local && !repo.hidden.hides_local(&o.name) && tracks(&r.name, &o.name));
                if !paired {
                    labels.push(label(false, false, true, false));
                }
            }
            RefKind::Tag if repo.hidden.hides_tag(&r.name) => {}
            RefKind::Tag => labels.push(label(false, false, false, true)),
        }
    }
    labels.sort_by_key(|l| (!l.current, !l.local, l.tag));
    labels
}

fn ref_pill(painter: &Painter, left: f32, cy: f32, label: &Label, fill: Color32) -> Rect {
    let galley = painter.layout_no_wrap(label.text.clone(), FontId::proportional(12.5), Color32::WHITE);
    let lead = if label.tag || label.current { 15.0 } else { 0.0 };
    let icons_w = if label.local { 18.0 } else { 0.0 } + if label.remote { 17.0 } else { 0.0 };
    let text_w = galley.size().x.min(REFS_W - 48.0 - lead - icons_w);
    let pill = Rect::from_min_size(pos2(left, cy - 11.0), vec2(7.0 + lead + text_w + icons_w + 7.0, 22.0));
    painter.rect_filled(pill, 3.0, fill);
    let inner = painter.with_clip_rect(pill.shrink(1.0));
    let mut x = pill.left() + 7.0;
    if label.tag {
        icons::tag(&inner, pos2(x + 5.0, cy), Color32::WHITE);
    } else if label.current {
        icons::check(&inner, pos2(x + 5.0, cy), Color32::WHITE);
    }
    x += lead;
    let text_clip = Rect::from_min_max(pos2(x, pill.top()), pos2(x + text_w, pill.bottom()));
    inner
        .with_clip_rect(text_clip)
        .galley(pos2(x, cy - galley.size().y / 2.0), galley, Color32::WHITE);
    x += text_w;
    if label.local {
        icons::laptop(&inner, pos2(x + 11.0, cy), Color32::WHITE);
        x += 18.0;
    }
    if label.remote {
        icons::cloud(&inner, pos2(x + 9.0, cy), Color32::WHITE, fill);
    }
    pill
}

fn commit_row(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    cols: &Columns,
    repo: &Repo,
    index: usize,
    acts: &mut Vec<Action>,
) {
    let commit = &repo.snap.commits[index];
    let row = &repo.snap.graph[index];
    let selected = matches!(&repo.selection, Selection::Commit(h) if *h == commit.hash);
    let color = lane_color(row.color);
    let node = pos2(cols.lane_x(row.col), rect.center().y);
    let painter = ui.painter_at(rect);

    row_tint(&painter, rect, cols, node.x, color, selected, resp.hovered());

    let graph = painter.with_clip_rect(Rect::from_min_max(
        pos2(rect.left(), rect.top()),
        pos2(cols.message_left, rect.bottom()),
    ));
    draw_lines(&graph, rect, cols, row);

    let mut labels = labels(repo, commit);
    if repo.snap.branch.is_none() && repo.snap.head.as_deref() == Some(commit.hash.as_str()) {
        labels.insert(
            0,
            Label {
                text: "HEAD".into(),
                current: true,
                local: false,
                remote: false,
                tag: false,
            },
        );
    }
    if let Some(first) = labels.first() {
        let refs_painter =
            painter.with_clip_rect(Rect::from_min_max(rect.min, pos2(cols.graph_left - 4.0, rect.bottom())));
        let fill = if first.current {
            color
        } else {
            color.lerp_to_gamma(ui.visuals().panel_fill, 0.4)
        };
        let pill = ref_pill(&refs_painter, rect.left() + 8.0, node.y, first, fill);
        graph.line_segment([pos2(pill.right(), node.y), node], Stroke::new(2.0, color));
        if labels.len() > 1 {
            refs_painter.text(
                pos2(cols.graph_left - 8.0, node.y),
                Align2::RIGHT_CENTER,
                format!("+{}", labels.len() - 1),
                FontId::proportional(11.0),
                ui.visuals().weak_text_color(),
            );
        }
        if ui.rect_contains_pointer(pill) {
            let all: Vec<&str> = labels.iter().map(|l| l.text.as_str()).collect();
            resp.clone().on_hover_text(all.join("\n"));
            if resp.double_clicked() && first.local && !first.current {
                acts.push(git_action(&["switch", &first.text]));
            }
        }
    }

    let stash = repo.snap.stashes.iter().find(|s| s.hash == commit.hash);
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
        draw_node(&graph, node, color, commit);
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

    if cols.meta_left < cols.right {
        let author = Rect::from_min_max(
            pos2(cols.meta_left, rect.top()),
            pos2(cols.right - 200.0, rect.bottom()),
        );
        painter.with_clip_rect(author).text(
            pos2(author.left(), node.y),
            Align2::LEFT_CENTER,
            &commit.author,
            font.clone(),
            weak,
        );
        painter.text(
            pos2(cols.right - 194.0, node.y),
            Align2::LEFT_CENTER,
            &commit.date,
            FontId::proportional(12.5),
            weak,
        );
        painter.text(
            pos2(cols.right - 8.0, node.y),
            Align2::RIGHT_CENTER,
            short(&commit.hash),
            FontId::monospace(12.0),
            weak,
        );
    }

    if resp.clicked() {
        acts.push(Action::Select(Selection::Commit(commit.hash.clone())));
    }
    match stash {
        Some(stash) => resp.context_menu(|ui| super::sidebar::stash_menu(ui, stash, acts)),
        None => resp.context_menu(|ui| commit_menu(ui, repo, commit, acts)),
    };
}

fn commit_menu(ui: &mut egui::Ui, repo: &Repo, commit: &Commit, acts: &mut Vec<Action>) {
    let hash = commit.hash.as_str();
    let head = repo.snap.branch.as_deref().unwrap_or("HEAD");
    if ui.button("Checkout this commit").clicked() {
        acts.push(git_action(&["switch", "--detach", hash]));
    }
    if ui.button("New branch here…").clicked() {
        acts.push(Action::Dialog(Dialog::Branch {
            at: hash.to_string(),
            name: String::new(),
            checkout: true,
        }));
    }
    if ui.button("New tag here…").clicked() {
        acts.push(Action::Dialog(Dialog::Tag {
            at: hash.to_string(),
            name: String::new(),
        }));
    }
    ui.separator();
    let mainline: &[&str] = if commit.parents.len() > 1 { &["-m", "1"] } else { &[] };
    if ui.button("Cherry-pick").clicked() {
        acts.push(git_action(&[&["cherry-pick"], mainline, &[hash]].concat()));
    }
    if ui.button("Revert").clicked() {
        acts.push(git_action(&[&["revert", "--no-edit"], mainline, &[hash]].concat()));
    }
    ui.menu_button(format!("Reset {head} to here"), |ui| {
        if ui.button("Soft: keep changes staged").clicked() {
            acts.push(git_action(&["reset", "--soft", hash]));
        }
        if ui.button("Mixed: keep changes unstaged").clicked() {
            acts.push(git_action(&["reset", "--mixed", hash]));
        }
        if ui.button("Hard: discard all changes…").clicked() {
            acts.push(confirm(
                format!("Reset {head} to {} and discard all uncommitted changes?", short(hash)),
                &["reset", "--hard", hash],
            ));
        }
    });
    ui.separator();
    if ui.button("Copy commit hash").clicked() {
        ui.ctx().copy_text(hash.to_string());
    }
}
