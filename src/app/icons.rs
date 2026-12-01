use std::f32::consts::PI;

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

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
