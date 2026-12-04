use std::f32::consts::PI;

use eframe::egui::epaint::CubicBezierShape;
use eframe::egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, vec2};

pub type Draw = fn(&Painter, Pos2, Color32);

pub fn check(p: &Painter, c: Pos2, color: Color32) {
    let points = vec![c + vec2(-4.0, 0.2), c + vec2(-1.2, 3.0), c + vec2(4.0, -3.2)];
    p.add(Shape::line(points, Stroke::new(1.8, color)));
}

pub fn laptop(p: &Painter, c: Pos2, color: Color32) {
    let screen = Rect::from_center_size(c + vec2(0.0, -1.3), vec2(10.0, 6.6));
    p.rect_stroke(screen, 1.0, Stroke::new(1.3, color), StrokeKind::Inside);
    p.line_segment([c + vec2(-6.5, 3.6), c + vec2(6.5, 3.6)], Stroke::new(1.6, color));
}

pub fn cloud(p: &Painter, c: Pos2, color: Color32, bg: Color32) {
    let puffs = [(vec2(-3.4, 1.0), 3.0), (vec2(0.4, -1.4), 3.9), (vec2(3.8, 1.2), 2.8)];
    let base = |inset: f32| Rect::from_min_max(c + vec2(-3.4, 1.0), c + vec2(3.8, 4.0 - inset));
    for (offset, r) in puffs {
        p.circle_filled(c + offset, r, color);
    }
    p.rect_filled(base(0.0), 0.0, color);
    for (offset, r) in puffs {
        p.circle_filled(c + offset, r - 1.3, bg);
    }
    p.rect_filled(base(1.3), 0.0, bg);
}

pub fn tag(p: &Painter, c: Pos2, color: Color32) {
    let points = [
        vec2(-5.0, -3.5),
        vec2(1.5, -3.5),
        vec2(5.0, 0.0),
        vec2(1.5, 3.5),
        vec2(-5.0, 3.5),
    ];
    p.add(Shape::closed_line(
        points.iter().map(|v| c + *v).collect(),
        Stroke::new(1.3, color),
    ));
    p.circle_filled(c + vec2(-2.4, 0.0), 1.1, color);
}

pub fn pencil(p: &Painter, c: Pos2, color: Color32) {
    p.line_segment([c + vec2(-3.0, 3.0), c + vec2(4.0, -4.0)], Stroke::new(2.6, color));
    let tip = vec![c + vec2(-5.5, 5.5), c + vec2(-4.4, 2.6), c + vec2(-2.6, 4.4)];
    p.add(Shape::convex_polygon(tip, color, Stroke::NONE));
}

pub fn sparkle(p: &Painter, c: Pos2, color: Color32) {
    let star = |center: Pos2, r: f32| {
        let w = r * 0.28;
        let points = vec![
            center + vec2(0.0, -r),
            center + vec2(w, -w),
            center + vec2(r, 0.0),
            center + vec2(w, w),
            center + vec2(0.0, r),
            center + vec2(-w, w),
            center + vec2(-r, 0.0),
            center + vec2(-w, -w),
        ];
        p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    star(c + vec2(-1.5, 1.5), 6.5);
    star(c + vec2(5.0, -5.0), 3.2);
}

pub fn eye(p: &Painter, c: Pos2, color: Color32, crossed: bool) {
    let stroke = Stroke::new(1.3, color);
    let mut outline: Vec<Pos2> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            c + vec2(-6.0 + 12.0 * t, -3.6 * (PI * t).sin())
        })
        .collect();
    outline.extend((1..12).rev().map(|i| {
        let t = i as f32 / 12.0;
        c + vec2(-6.0 + 12.0 * t, 3.6 * (PI * t).sin())
    }));
    p.add(Shape::closed_line(outline, stroke));
    p.circle_filled(c, 1.8, color);
    if crossed {
        p.line_segment([c + vec2(-5.5, -5.0), c + vec2(5.5, 5.0)], Stroke::new(1.5, color));
    }
}

pub fn arrow(p: &Painter, c: Pos2, color: Color32, up: bool) {
    let dir = if up { -1.0 } else { 1.0 };
    p.line_segment(
        [c + vec2(0.0, -4.0 * dir), c + vec2(0.0, 4.5 * dir)],
        Stroke::new(1.4, color),
    );
    let head = vec![
        c + vec2(-3.0, 1.5 * dir),
        c + vec2(0.0, 4.5 * dir),
        c + vec2(3.0, 1.5 * dir),
    ];
    p.add(Shape::line(head, Stroke::new(1.4, color)));
}

pub fn button(ui: &mut Ui, enabled: bool, draw: impl FnOnce(&Painter, Pos2, Color32)) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
        let visuals = ui.style().interact(&resp);
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(rect, 6.0, visuals.weak_bg_fill);
        }
        draw(ui.painter(), rect.center(), visuals.fg_stroke.color);
        resp
    })
    .inner
}

fn arc(c: Pos2, r: f32, from: f32, to: f32) -> impl Iterator<Item = Pos2> {
    (0..=8).map(move |i| {
        let a = (from + (to - from) * i as f32 / 8.0).to_radians();
        c + r * vec2(a.cos(), a.sin())
    })
}

fn head(p: &Painter, tip: Pos2, dir: f32, stroke: Stroke) {
    let points = vec![tip + vec2(-3.5, -3.5 * dir), tip, tip + vec2(3.5, -3.5 * dir)];
    p.add(Shape::line(points, stroke));
}

fn cloud_outline(c: Pos2) -> Vec<Pos2> {
    let mut points: Vec<Pos2> = arc(c + vec2(-4.0, 1.0), 3.0, 90.0, 250.0).collect();
    points.extend(arc(c + vec2(0.5, -1.5), 4.0, 200.0, 345.0));
    points.extend(arc(c + vec2(4.5, 1.2), 2.8, 270.0, 450.0));
    points
}

pub fn remote(p: &Painter, c: Pos2, color: Color32) {
    p.add(Shape::closed_line(cloud_outline(c), Stroke::new(1.5, color)));
}

pub fn sidebar_toggle(p: &Painter, c: Pos2, color: Color32, open: bool) {
    let stroke = Stroke::new(1.5, color);
    p.rect_stroke(
        Rect::from_center_size(c, vec2(16.0, 14.0)),
        2.5,
        stroke,
        StrokeKind::Middle,
    );
    p.line_segment([c + vec2(-2.5, -7.0), c + vec2(-2.5, 7.0)], stroke);
    let dir = if open { 1.0 } else { -1.0 };
    let chevron = vec![c + vec2(2.0, -2.5), c + vec2(2.0 + 2.5 * dir, 0.0), c + vec2(2.0, 2.5)];
    let chevron = chevron
        .into_iter()
        .map(|q| q + vec2(if open { 0.5 } else { 2.5 }, 0.0))
        .collect();
    p.add(Shape::line(chevron, stroke));
}

pub fn fetch(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let c = c + vec2(0.0, -1.5);
    let mut outline = vec![c + vec2(-1.8, 4.0)];
    outline.extend(cloud_outline(c));
    outline.push(c + vec2(1.8, 4.0));
    p.add(Shape::line(outline, stroke));
    p.line_segment([c + vec2(0.0, -0.5), c + vec2(0.0, 7.5)], stroke);
    head(p, c + vec2(0.0, 7.5), 1.0, stroke);
}

pub fn bar_arrow(p: &Painter, c: Pos2, color: Color32, up: bool) {
    let stroke = Stroke::new(1.5, color);
    let dir = if up { -1.0 } else { 1.0 };
    p.line_segment([c + vec2(0.0, -6.5 * dir), c + vec2(0.0, 3.0 * dir)], stroke);
    head(p, c + vec2(0.0, 3.0 * dir), dir, stroke);
    p.line_segment([c + vec2(-6.0, 6.5 * dir), c + vec2(6.0, 6.5 * dir)], stroke);
}

pub fn branch(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.circle_stroke(c + vec2(-4.0, -5.0), 2.0, stroke);
    p.circle_stroke(c + vec2(-4.0, 5.0), 2.0, stroke);
    p.circle_stroke(c + vec2(4.5, -2.5), 2.0, stroke);
    p.line_segment([c + vec2(-4.0, -3.0), c + vec2(-4.0, 3.0)], stroke);
    let curve = [
        c + vec2(4.5, -0.5),
        c + vec2(4.5, 3.0),
        c + vec2(-4.0, 0.5),
        c + vec2(-4.0, 3.0),
    ];
    p.add(CubicBezierShape::from_points_stroke(
        curve,
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
}

pub fn stash(p: &Painter, c: Pos2, color: Color32, pop: bool) {
    let stroke = Stroke::new(1.5, color);
    let lid = Rect::from_min_max(c + vec2(-6.5, -6.5), c + vec2(6.5, -3.0));
    p.rect_stroke(lid, 1.5, stroke, StrokeKind::Middle);
    let body = vec![
        c + vec2(-5.5, -3.0),
        c + vec2(-5.5, 6.5),
        c + vec2(5.5, 6.5),
        c + vec2(5.5, -3.0),
    ];
    p.add(Shape::line(body, stroke));
    let (from, to) = if pop { (4.5, -0.5) } else { (-0.5, 4.5) };
    p.line_segment([c + vec2(0.0, from), c + vec2(0.0, to)], stroke);
    head(p, c + vec2(0.0, to), if pop { -0.7 } else { 0.7 }, stroke);
}

pub fn undo(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let mut hook = vec![c + vec2(-5.5, -2.5)];
    hook.extend(arc(c + vec2(1.5, 1.0), 3.5, 270.0, 450.0));
    hook.push(c + vec2(-1.5, 4.5));
    p.add(Shape::line(hook, stroke));
    let tip = vec![c + vec2(-2.5, -5.5), c + vec2(-5.5, -2.5), c + vec2(-2.5, 0.5)];
    p.add(Shape::line(tip, stroke));
}

pub fn folder(p: &Painter, c: Pos2, color: Color32) {
    let points = [
        vec2(-7.0, -5.5),
        vec2(-2.0, -5.5),
        vec2(0.0, -3.5),
        vec2(7.0, -3.5),
        vec2(7.0, 5.5),
        vec2(-7.0, 5.5),
    ];
    p.add(Shape::closed_line(
        points.iter().map(|v| c + *v).collect(),
        Stroke::new(1.5, color),
    ));
}

pub fn clone(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.line_segment([c + vec2(0.0, -7.0), c + vec2(0.0, 2.5)], stroke);
    head(p, c + vec2(0.0, 2.5), 1.0, stroke);
    let tray = vec![
        c + vec2(-6.5, 1.5),
        c + vec2(-6.5, 6.5),
        c + vec2(6.5, 6.5),
        c + vec2(6.5, 1.5),
    ];
    p.add(Shape::line(tray, stroke));
}

pub fn new_repo(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.rect_stroke(
        Rect::from_center_size(c, vec2(13.0, 13.0)),
        3.0,
        stroke,
        StrokeKind::Middle,
    );
    p.line_segment([c + vec2(-3.0, 0.0), c + vec2(3.0, 0.0)], stroke);
    p.line_segment([c + vec2(0.0, -3.0), c + vec2(0.0, 3.0)], stroke);
}

pub fn gear(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.circle_stroke(c, 2.2, stroke);
    p.circle_stroke(c, 5.0, stroke);
    for i in 0..8 {
        let dir = Vec2::angled(i as f32 * PI / 4.0);
        p.line_segment([c + dir * 5.0, c + dir * 7.2], Stroke::new(2.2, color));
    }
}

pub fn new_branch(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.circle_stroke(c + vec2(-4.5, -5.0), 2.0, stroke);
    p.circle_stroke(c + vec2(-4.5, 5.0), 2.0, stroke);
    p.line_segment([c + vec2(-4.5, -3.0), c + vec2(-4.5, 3.0)], stroke);
    p.line_segment([c + vec2(4.5, -7.5), c + vec2(4.5, -0.5)], stroke);
    p.line_segment([c + vec2(1.0, -4.0), c + vec2(8.0, -4.0)], stroke);
    let curve = [
        c + vec2(4.5, 1.5),
        c + vec2(4.5, 4.0),
        c + vec2(-4.5, 1.0),
        c + vec2(-4.5, 3.0),
    ];
    p.add(CubicBezierShape::from_points_stroke(
        curve,
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
}

pub fn broom(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let (along, across) = (vec2(-1.0, 1.0).normalized(), vec2(1.0, 1.0).normalized());
    let collar = c + vec2(1.5, -1.5);
    let end = collar + along * 7.0;
    p.line_segment([collar - along * 6.5, collar], stroke);
    let head = vec![
        collar - across * 2.5,
        collar + across * 2.5,
        end + across * 4.5,
        end - across * 4.5,
    ];
    p.add(Shape::closed_line(head, stroke));
    p.line_segment([collar + along * 2.5, end], stroke);
}

pub fn trash(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.line_segment([c + vec2(-6.5, -4.0), c + vec2(6.5, -4.0)], stroke);
    let lid = vec![
        c + vec2(-2.5, -4.0),
        c + vec2(-2.5, -6.5),
        c + vec2(2.5, -6.5),
        c + vec2(2.5, -4.0),
    ];
    p.add(Shape::line(lid, stroke));
    let can = vec![
        c + vec2(-5.0, -4.0),
        c + vec2(-4.0, 6.5),
        c + vec2(4.0, 6.5),
        c + vec2(5.0, -4.0),
    ];
    p.add(Shape::line(can, stroke));
    p.line_segment([c + vec2(-1.5, -1.0), c + vec2(-1.5, 3.5)], stroke);
    p.line_segment([c + vec2(1.5, -1.0), c + vec2(1.5, 3.5)], stroke);
}

pub fn plus(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    p.line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], stroke);
    p.line_segment([c + vec2(0.0, -6.0), c + vec2(0.0, 6.0)], stroke);
}

pub fn sliders(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.line_segment([c + vec2(-7.0, -3.5), c + vec2(1.0, -3.5)], stroke);
    p.line_segment([c + vec2(5.0, -3.5), c + vec2(7.0, -3.5)], stroke);
    p.circle_stroke(c + vec2(3.0, -3.5), 2.0, stroke);
    p.line_segment([c + vec2(-7.0, 3.5), c + vec2(-5.0, 3.5)], stroke);
    p.line_segment([c + vec2(-1.0, 3.5), c + vec2(7.0, 3.5)], stroke);
    p.circle_stroke(c + vec2(-3.0, 3.5), 2.0, stroke);
}

pub fn contrast(p: &Painter, c: Pos2, color: Color32) {
    p.circle_stroke(c, 6.5, Stroke::new(1.5, color));
    let mut half = vec![c + vec2(0.0, -6.5)];
    half.extend(arc(c, 6.5, 270.0, 450.0));
    p.add(Shape::convex_polygon(half, color, Stroke::NONE));
}

pub fn terminal(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.rect_stroke(
        Rect::from_center_size(c, vec2(16.0, 13.0)),
        2.5,
        stroke,
        StrokeKind::Middle,
    );
    p.add(Shape::line(
        vec![c + vec2(-4.5, -2.5), c + vec2(-2.0, 0.0), c + vec2(-4.5, 2.5)],
        stroke,
    ));
    p.line_segment([c + vec2(0.0, 3.0), c + vec2(4.5, 3.0)], stroke);
}

pub fn keyboard(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.rect_stroke(
        Rect::from_center_size(c, vec2(17.0, 11.0)),
        2.5,
        stroke,
        StrokeKind::Middle,
    );
    for x in [-4.5, -1.5, 1.5, 4.5] {
        p.circle_filled(c + vec2(x, -1.8), 0.9, color);
    }
    p.line_segment([c + vec2(-3.5, 2.2), c + vec2(3.5, 2.2)], stroke);
}

pub fn close(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    p.line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
    p.line_segment([c + vec2(-4.5, 4.5), c + vec2(4.5, -4.5)], stroke);
}

pub fn columns(p: &Painter, c: Pos2, color: Color32, split: bool) {
    let stroke = Stroke::new(1.5, color);
    p.rect_stroke(
        Rect::from_center_size(c, vec2(16.0, 13.0)),
        2.5,
        stroke,
        StrokeKind::Middle,
    );
    if split {
        p.line_segment([c + vec2(0.0, -6.5), c + vec2(0.0, 6.5)], stroke);
    } else {
        p.line_segment([c + vec2(-4.5, -2.0), c + vec2(4.5, -2.0)], stroke);
        p.line_segment([c + vec2(-4.5, 2.0), c + vec2(2.0, 2.0)], stroke);
    }
}

pub fn open_tab(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let frame = vec![
        c + vec2(-1.0, -6.0),
        c + vec2(-6.0, -6.0),
        c + vec2(-6.0, 6.0),
        c + vec2(6.0, 6.0),
        c + vec2(6.0, 1.0),
    ];
    p.add(Shape::line(frame, stroke));
    p.line_segment([c + vec2(-1.0, 1.0), c + vec2(6.5, -6.5)], stroke);
    let tip = vec![c + vec2(1.5, -6.5), c + vec2(6.5, -6.5), c + vec2(6.5, -1.5)];
    p.add(Shape::line(tip, stroke));
}

pub fn file(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let page = [
        vec2(-5.5, -7.0),
        vec2(1.5, -7.0),
        vec2(5.5, -3.0),
        vec2(5.5, 7.0),
        vec2(-5.5, 7.0),
    ];
    p.add(Shape::closed_line(page.iter().map(|v| c + *v).collect(), stroke));
    let fold = vec![c + vec2(1.5, -7.0), c + vec2(1.5, -3.0), c + vec2(5.5, -3.0)];
    p.add(Shape::line(fold, stroke));
}

pub fn blame(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.circle_stroke(c + vec2(-4.0, -3.0), 2.3, stroke);
    p.add(Shape::line(
        arc(c + vec2(-4.0, 5.5), 4.0, 180.0, 360.0).collect(),
        stroke,
    ));
    for (y, to) in [(-4.0, 7.0), (0.0, 7.0), (4.0, 5.0)] {
        p.line_segment([c + vec2(2.0, y), c + vec2(to, y)], stroke);
    }
}

pub fn clock(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.circle_stroke(c, 6.5, stroke);
    p.add(Shape::line(vec![c + vec2(0.0, -4.0), c, c + vec2(3.0, 2.0)], stroke));
}

pub fn sync(p: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    for (from, to) in [(200.0_f32, 340.0_f32), (20.0, 160.0)] {
        let points: Vec<Pos2> = arc(c, 5.5, from, to).collect();
        let tip = points[8];
        let d = vec2(-to.to_radians().sin(), to.to_radians().cos());
        let n = d.rot90();
        p.add(Shape::line(
            vec![tip - 3.0 * d + 3.0 * n, tip, tip - 3.0 * d - 3.0 * n],
            stroke,
        ));
        p.add(Shape::line(points, stroke));
    }
}
