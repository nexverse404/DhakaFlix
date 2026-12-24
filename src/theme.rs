//! Visual system: warm ink-green surfaces, paper text, one vermilion accent.
//! The palette is taken from cinema: dark room, warm light, red curtain.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme, Visuals,
    vec2,
};

pub const INK: Color32 = Color32::from_rgb(10, 14, 12);
pub const SIDEBAR: Color32 = Color32::from_rgb(12, 17, 14);
pub const SURFACE: Color32 = Color32::from_rgb(18, 24, 21);
pub const SURFACE_2: Color32 = Color32::from_rgb(25, 33, 29);
pub const SURFACE_3: Color32 = Color32::from_rgb(33, 44, 38);
pub const BORDER: Color32 = Color32::from_rgb(38, 50, 44);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(29, 39, 34);
pub const TEXT: Color32 = Color32::from_rgb(244, 240, 230);
pub const TEXT_DIM: Color32 = Color32::from_rgb(203, 203, 190);
pub const MUTED: Color32 = Color32::from_rgb(149, 163, 153);
pub const FAINT: Color32 = Color32::from_rgb(100, 114, 105);
pub const ACCENT: Color32 = Color32::from_rgb(255, 91, 61);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 119, 94);
pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(228, 72, 45);
pub const ACCENT_INK: Color32 = Color32::from_rgb(31, 11, 6);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(53, 28, 22);
pub const GOOD: Color32 = Color32::from_rgb(111, 205, 148);
pub const WARN: Color32 = Color32::from_rgb(242, 180, 84);
pub const DANGER: Color32 = Color32::from_rgb(255, 118, 108);
pub const GOLD: Color32 = Color32::from_rgb(232, 188, 112);
pub const BLACK: Color32 = Color32::from_rgb(0, 0, 0);

pub const RADIUS_SM: u8 = 8;
pub const RADIUS_MD: u8 = 12;
pub const RADIUS_LG: u8 = 18;

/// Installs bundled fonts and the custom style once at startup.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |style| {
        style.text_styles = [
            (TextStyle::Heading, display(30.0)),
            (TextStyle::Body, body(14.5)),
            (TextStyle::Button, semi(14.0)),
            (TextStyle::Small, body(12.0)),
            (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 8.0);
        style.spacing.interact_size = vec2(36.0, 34.0);
        // Start from the solid preset: it uses the dark theme widgets for the
        // handle instead of the near-white foreground colour of the floating one.
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.bar_inner_margin = 4.0;
        style.spacing.scroll.bar_outer_margin = 2.0;
        style.spacing.scroll.handle_min_length = 36.0;
        style.animation_time = 0.16;
        style.visuals = visuals();
    });
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), std::sync::Arc::new(FontData::from_static(bytes)));
    };
    add("Manrope", include_bytes!("../assets/fonts/manrope-v23-latin-regular.ttf"));
    add("Manrope Medium", include_bytes!("../assets/fonts/manrope-v23-latin-500.ttf"));
    add("Manrope SemiBold", include_bytes!("../assets/fonts/manrope-v23-latin-600.ttf"));
    add("Manrope Bold", include_bytes!("../assets/fonts/manrope-v23-latin-700.ttf"));
    add("Bricolage SemiBold", include_bytes!("../assets/fonts/bricolage-grotesque-v10-latin-600.ttf"));
    add("Bricolage Bold", include_bytes!("../assets/fonts/bricolage-grotesque-v10-latin-700.ttf"));
    add("Bricolage ExtraBold", include_bytes!("../assets/fonts/bricolage-grotesque-v10-latin-800.ttf"));

    let proportional_fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with_fallback = |primary: &[&str]| -> Vec<String> {
        let mut chain: Vec<String> = primary.iter().map(|name| (*name).to_owned()).collect();
        chain.extend(proportional_fallback.iter().cloned());
        chain
    };
    if let Some(chain) = fonts.families.get_mut(&FontFamily::Proportional) {
        chain.insert(0, "Manrope".to_owned());
    }
    fonts.families.insert(FontFamily::Name("Display".into()), with_fallback(&["Bricolage Bold", "Bricolage ExtraBold", "Manrope SemiBold"]));
    fonts.families.insert(FontFamily::Name("DisplaySoft".into()), with_fallback(&["Bricolage SemiBold", "Bricolage Bold", "Manrope SemiBold"]));
    fonts.families.insert(FontFamily::Name("Semi".into()), with_fallback(&["Manrope SemiBold", "Manrope Bold", "Manrope"]));
    fonts.families.insert(FontFamily::Name("Bold".into()), with_fallback(&["Manrope Bold", "Manrope SemiBold", "Manrope"]));
    fonts.families.insert(FontFamily::Name("Medium".into()), with_fallback(&["Manrope Medium", "Manrope SemiBold", "Manrope"]));
    ctx.set_fonts(fonts);
}

#[must_use]
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Display".into()))
}

#[must_use]
pub fn display_soft(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("DisplaySoft".into()))
}

#[must_use]
pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Semi".into()))
}

#[must_use]
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Medium".into()))
}

#[must_use]
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.panel_fill = INK;
    v.window_fill = SURFACE;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(RADIUS_LG);
    v.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    v.extreme_bg_color = Color32::from_rgb(9, 13, 11);
    v.faint_bg_color = Color32::from_rgb(16, 22, 19);
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT_HOVER;
    v.warn_fg_color = WARN;
    v.error_fg_color = DANGER;
    v.selection = egui::style::Selection { bg_fill: ACCENT, stroke: Stroke::new(1.0, ACCENT) };
    v.window_shadow = Shadow { offset: [0, 16], blur: 40, spread: 0, color: Color32::from_black_alpha(120) };
    v.popup_shadow = Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(130) };
    v.slider_trailing_fill = true;
    v.image_loading_spinners = false;

    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.weak_bg_fill = SURFACE;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_SM);
    v.widgets.noninteractive.expansion = 0.0;

    v.widgets.inactive.bg_fill = SURFACE_2;
    v.widgets.inactive.weak_bg_fill = SURFACE_2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_SM);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = SURFACE_3;
    v.widgets.hovered.weak_bg_fill = SURFACE_3;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, TEXT);
    v.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_SM);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = ACCENT;
    v.widgets.active.weak_bg_fill = ACCENT;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.5, ACCENT_INK);
    v.widgets.active.corner_radius = CornerRadius::same(RADIUS_SM);
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = SURFACE_3;
    v.widgets.open.weak_bg_fill = SURFACE_3;
    v.widgets.open.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.open.corner_radius = CornerRadius::same(RADIUS_SM);
    v.widgets.open.expansion = 0.0;
    v
}

/// Alpha helper for surfaces that need to fade over artwork.
#[must_use]
pub fn alpha(color: Color32, opacity: f32) -> Color32 {
    color.gamma_multiply(opacity.clamp(0.0, 1.0))
}

/// Deterministic fallback poster palette, keyed by title id.
#[must_use]
pub fn fallback_palette(id: u64) -> (Color32, Color32, Color32) {
    const SETS: [([u8; 3], [u8; 3], [u8; 3]); 8] = [
        ([28, 58, 52], [11, 25, 23], [244, 203, 138]),
        ([73, 35, 29], [25, 13, 12], [255, 177, 140]),
        ([35, 46, 76], [13, 17, 29], [180, 205, 255]),
        ([67, 52, 24], [25, 19, 9], [255, 218, 144]),
        ([56, 37, 63], [21, 14, 25], [233, 184, 255]),
        ([28, 55, 70], [10, 20, 27], [154, 224, 244]),
        ([69, 44, 35], [24, 14, 11], [255, 191, 150]),
        ([39, 62, 37], [14, 23, 13], [197, 235, 168]),
    ];
    let set = SETS[(id as usize) % SETS.len()];
    (
        Color32::from_rgb(set.0[0], set.0[1], set.0[2]),
        Color32::from_rgb(set.1[0], set.1[1], set.1[2]),
        Color32::from_rgb(set.2[0], set.2[1], set.2[2]),
    )
}

/// Paints a horizontal or vertical linear gradient mesh into `rect`.
pub fn paint_vertical_gradient(painter: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints a horizontal gradient from `left` to `right`.
pub fn paint_horizontal_gradient(painter: &egui::Painter, rect: egui::Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
