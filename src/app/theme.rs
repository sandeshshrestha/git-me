use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle,
};

pub const ACCENT: Color32 = Color32::from_rgb(91, 163, 245);

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "Inter SemiBold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(
        FontFamily::Proportional,
        [vec!["Inter".into()], fallback.clone()].concat(),
    );
    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        [vec!["Inter SemiBold".into()], fallback].concat(),
    );
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
    });
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        let v = &mut style.visuals;
        let rgb = Color32::from_rgb;
        v.panel_fill = rgb(23, 25, 28);
        v.window_fill = rgb(34, 37, 43);
        v.window_stroke = Stroke::new(1.0, rgb(51, 55, 63));
        v.extreme_bg_color = rgb(15, 16, 18);
        v.faint_bg_color = rgb(28, 31, 37);
        v.weak_text_color = Some(rgb(139, 145, 155));
        v.hyperlink_color = rgb(127, 182, 255);
        v.selection.bg_fill = rgb(31, 44, 66);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = v.panel_fill;
        w.noninteractive.weak_bg_fill = v.panel_fill;
        w.noninteractive.bg_stroke = Stroke::new(1.0, rgb(35, 38, 44));
        w.noninteractive.fg_stroke = Stroke::new(1.0, rgb(228, 230, 234));
        w.inactive.weak_bg_fill = rgb(31, 34, 40);
        w.inactive.bg_fill = rgb(44, 48, 56);
        w.inactive.fg_stroke = Stroke::new(1.0, rgb(196, 200, 207));
        w.hovered.weak_bg_fill = rgb(42, 45, 52);
        w.hovered.bg_fill = rgb(42, 45, 52);
        w.hovered.bg_stroke = Stroke::new(1.0, rgb(58, 62, 71));
        w.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
        w.active.weak_bg_fill = rgb(51, 55, 63);
        w.active.bg_fill = rgb(51, 55, 63);
        w.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
        w.open.weak_bg_fill = rgb(34, 37, 43);
        for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.corner_radius = CornerRadius::same(6);
        }
    });
}

pub fn semibold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Name("semibold".into()))
}

pub fn graph_bg(v: &egui::Visuals) -> Color32 {
    if v.dark_mode {
        Color32::from_rgb(20, 21, 24)
    } else {
        v.panel_fill
    }
}

pub fn ahead(v: &egui::Visuals) -> Color32 {
    if v.dark_mode {
        Color32::from_rgb(143, 212, 180)
    } else {
        Color32::from_rgb(23, 112, 74)
    }
}
