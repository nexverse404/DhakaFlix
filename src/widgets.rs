//! Hand-built interactive controls and artwork helpers. Everything here is
//! painted with egui primitives so the visual language stays consistent.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Frame, Margin, Painter, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};

use crate::catalog::{Title, TitleKind};
use crate::covers::{CoverService, CoverSize};
use crate::icons::{self, Icon};
use crate::theme;

/// Linear blend between two colours (sRGB bytes, straight alpha assumed for
/// the opaque palette colours used here).
#[must_use]
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()), lerp(a.a(), b.a()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Soft,
}

#[must_use]
pub fn button(ui: &mut Ui, label: &str, kind: ButtonKind) -> Response {
    button_icon(ui, None, label, kind)
}

/// Text button with an optional leading vector icon. Width follows the label,
/// never a fixed box — no accidental truncation.
pub fn button_icon(ui: &mut Ui, icon: Option<Icon>, label: &str, kind: ButtonKind) -> Response {
    let font = theme::semi(14.0);
    let pad = vec2(16.0, 9.0);
    let icon_size = 17.0;
    let gap = if icon.is_some() { 8.0 } else { 0.0 };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), theme::TEXT);
    let size = vec2(
        galley.size().x + pad.x * 2.0 + if icon.is_some() { icon_size + gap } else { 0.0 },
        (galley.size().y + pad.y * 2.0).max(38.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
        let down = response.is_pointer_button_down_on();
        let (bg, fg, border) = match kind {
            ButtonKind::Primary => {
                let base = if down { theme::ACCENT_PRESSED } else { mix(theme::ACCENT, theme::ACCENT_HOVER, hover) };
                (base, theme::ACCENT_INK, None)
            }
            ButtonKind::Secondary => (
                mix(theme::SURFACE_2, theme::SURFACE_3, hover),
                theme::TEXT,
                Some(mix(theme::BORDER_SOFT, theme::BORDER, hover)),
            ),
            ButtonKind::Ghost => (
                if hover > 0.01 { theme::alpha(theme::SURFACE_2, hover) } else { Color32::TRANSPARENT },
                mix(theme::TEXT_DIM, theme::TEXT, hover),
                None,
            ),
            ButtonKind::Soft => (
                mix(theme::SURFACE_2, theme::SURFACE_3, hover),
                mix(theme::TEXT, theme::TEXT, hover),
                None,
            ),
        };
        let rounding = CornerRadius::same(10);
        let painter = ui.painter();
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, rounding, bg);
        }
        if let Some(border) = border {
            painter.rect_stroke(rect, rounding, Stroke::new(1.0, border), StrokeKind::Inside);
        }
        let content_w = galley.size().x + if icon.is_some() { icon_size + gap } else { 0.0 };
        let start_x = rect.center().x - content_w / 2.0;
        if let Some(icon) = icon {
            let icon_rect = Rect::from_min_size(pos2(start_x, rect.center().y - icon_size / 2.0), vec2(icon_size, icon_size));
            icons::paint(painter, icon_rect, icon, fg);
        }
        let text_x = start_x + if icon.is_some() { icon_size + gap } else { 0.0 };
        let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
        painter.galley(pos2(text_x, rect.center().y - galley.size().y / 2.0), galley, fg);
    }
    if !ui.is_enabled() {
        ui.painter().rect_filled(rect, CornerRadius::same(10), theme::alpha(theme::INK, 0.45));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), label));
    response
}

/// Square icon-only button. `active` renders the accent “on” state.
pub fn icon_button(ui: &mut Ui, icon: Icon, side: f32, active: bool, tooltip: &str) -> Response {
    let icon_size = (side * 0.48).clamp(15.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
        let rounding = CornerRadius::same((side * 0.28).clamp(8.0, 13.0) as u8);
        let bg = if active {
            if response.is_pointer_button_down_on() { theme::ACCENT_PRESSED } else { mix(theme::ACCENT, theme::ACCENT_HOVER, hover) }
        } else if response.is_pointer_button_down_on() {
            mix(theme::SURFACE_3, theme::INK, 0.3)
        } else if hover > 0.01 {
            mix(theme::SURFACE_2, theme::SURFACE_3, hover)
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, rounding, bg);
        }
        let fg = if active { theme::ACCENT_INK } else { mix(theme::TEXT_DIM, theme::TEXT, hover) };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
        icons::paint(ui.painter(), icon_rect, icon, fg);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), tooltip));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) }
}

/// Pill-shaped filter chip.
pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let font = if selected { theme::semi(13.0) } else { theme::medium(13.0) };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), theme::TEXT);
    let height = 32.0_f32;
    let width = (galley.size().x + 28.0).max(48.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
        let rounding = CornerRadius::same((height / 2.0) as u8);
        let (bg, fg, border) = if selected {
            (mix(theme::ACCENT, theme::ACCENT_HOVER, hover), theme::ACCENT_INK, None)
        } else {
            (
                mix(theme::SURFACE_2, theme::SURFACE_3, hover),
                mix(theme::TEXT_DIM, theme::TEXT, hover),
                Some(mix(theme::BORDER_SOFT, theme::BORDER, hover)),
            )
        };
        ui.painter().rect_filled(rect, rounding, bg);
        if let Some(border) = border {
            ui.painter().rect_stroke(rect, rounding, Stroke::new(1.0, border), StrokeKind::Inside);
        }
        let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
        ui.painter().galley(pos2(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::CheckBox, ui.is_enabled(), selected, label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Non-interactive small badge.
pub fn badge(ui: &mut Ui, label: &str, fg: Color32, bg: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::semi(11.5), fg);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 16.0, 24.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    ui.painter().galley(pos2(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, label));
    response
}

/// Toggle switch; returns a changed response clickable as a whole.
pub fn switch(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    let rounding = CornerRadius::same(12);
    ui.painter().rect_filled(rect, rounding, mix(theme::SURFACE_3, theme::ACCENT, t));
    let knob_x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    ui.painter().circle_filled(pos2(knob_x, rect.center().y), 8.5, mix(theme::TEXT_DIM, theme::TEXT, t));
    response.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::CheckBox, ui.is_enabled(), *on, label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Contained search input with leading magnifier. `width` is the total outer
/// width including the frame margins. Returns the text edit response.
pub fn search_field(ui: &mut Ui, query: &mut String, width: f32, hint: &str) -> Response {
    let inner_width = (width - 28.0).max(80.0);
    let frame = Frame::new()
        .fill(theme::SURFACE_2)
        .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 0));
    frame
        .show(ui, |ui| {
            ui.set_width(inner_width);
            ui.set_height(42.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
                icons::paint(ui.painter(), icon_rect, Icon::Search, theme::MUTED);
                let field = TextEdit::singleline(query)
                    .frame(Frame::NONE)
                    .hint_text(RichText::new(hint).color(theme::FAINT))
                    .font(theme::body(14.5))
                    .desired_width((inner_width - 42.0).max(30.0));
                ui.add(field)
            })
            .inner
        })
        .inner
}

/// Draws a thin rule that spans the available width.
pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([rect.left_center(), rect.right_center()], Stroke::new(1.0, theme::BORDER_SOFT));
}

/// Formats seconds as `m:ss` or `h:mm:ss`.
#[must_use]
pub fn format_time(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 { seconds.round() as u64 } else { 0 };
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SeekOutcome {
    /// Set on click or when a drag finishes, in seconds.
    pub commit: Option<f64>,
    pub dragging: bool,
}

/// Draggable seek bar; draws its own hover time bubble.
pub fn seek_bar(ui: &mut Ui, rect: Rect, position: f64, duration: f64, enabled: bool) -> SeekOutcome {
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let response = ui.allocate_rect(rect, sense);
    let duration = duration.max(0.001);
    let bar_h = 5.0;
    let bar_rect = Rect::from_min_max(pos2(rect.left(), rect.center().y - bar_h / 2.0), pos2(rect.right(), rect.center().y + bar_h / 2.0));
    let dragging = response.dragged() || response.drag_started();
    let hovered = response.hovered() || dragging;
    let hover = ui.ctx().animate_bool_responsive(response.id, hovered);

    let pointer = response.interact_pointer_pos();
    let pointer_secs = pointer.map(|p| (((p.x - bar_rect.left()) / bar_rect.width()).clamp(0.0, 1.0) as f64) * duration);
    let shown = if dragging { pointer_secs.unwrap_or(position) } else { position };
    let shown = shown.clamp(0.0, duration);
    let frac = (shown / duration) as f32;

    let painter = ui.painter();
    let rounding = CornerRadius::same(3);
    painter.rect_filled(bar_rect, rounding, theme::alpha(theme::TEXT, 0.18));
    if frac > 0.001 {
        let fill = Rect::from_min_max(bar_rect.min, pos2(bar_rect.left() + bar_rect.width() * frac, bar_rect.bottom()));
        painter.rect_filled(fill, rounding, theme::ACCENT);
    }
    let knob_pos = pos2(bar_rect.left() + bar_rect.width() * frac, rect.center().y);
    let knob_r = 5.0 + 2.0 * hover;
    painter.circle_filled(knob_pos, knob_r, theme::TEXT);
    let ring_alpha = 0.25 * hover;
    if ring_alpha > 0.01 {
        painter.circle_stroke(knob_pos, knob_r + 3.0, Stroke::new(2.0, theme::alpha(theme::ACCENT, ring_alpha)));
    }
    if hovered {
        let label = format_time(shown);
        let galley = painter.layout_no_wrap(label, theme::semi(12.0), theme::TEXT);
        let bubble_size = galley.size() + vec2(16.0, 8.0);
        let cx = knob_pos.x.clamp(rect.left() + bubble_size.x / 2.0, rect.right() - bubble_size.x / 2.0);
        let bubble = Rect::from_center_size(pos2(cx, rect.top() - bubble_size.y / 2.0 - 4.0), bubble_size);
        painter.rect_filled(bubble, CornerRadius::same(7), theme::SURFACE_3);
        painter.rect_stroke(bubble, CornerRadius::same(7), Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
        painter.galley(pos2(bubble.center().x - galley.size().x / 2.0, bubble.center().y - galley.size().y / 2.0), galley, theme::TEXT);
    }
    let mut outcome = SeekOutcome { commit: None, dragging: enabled && dragging };
    if enabled && (response.clicked() || response.drag_stopped()) {
        outcome.commit = pointer_secs.or(Some(shown));
    }
    response.widget_info(|| egui::WidgetInfo::slider(enabled, shown, "Seek position"));
    outcome
}

/// UV rectangle that centre-crops an image of `src` size to `dst` size
/// (CSS `object-fit: cover`).
#[must_use]
pub fn cover_uv(src: Vec2, dst: Vec2) -> Rect {
    if src.x <= 0.0 || src.y <= 0.0 || dst.x <= 0.0 || dst.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let src_aspect = src.x / src.y;
    let dst_aspect = dst.x / dst.y;
    if src_aspect > dst_aspect {
        let w = dst_aspect / src_aspect;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = src_aspect / dst_aspect;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

/// Paints a loaded texture cropped to fill `rect` with rounded corners. Uses
/// `paint_at` so the artwork never steals hover or click from its card.
pub fn paint_cover(ui: &Ui, rect: Rect, texture: &egui::TextureHandle, radius: u8) {
    let src = texture.resolution_vec2();
    let image = egui::Image::from_texture(egui::load::SizedTexture::new(texture.id(), src))
        .uv(cover_uv(src, rect.size()))
        .corner_radius(CornerRadius::same(radius))
        .fit_to_exact_size(rect.size())
        .maintain_aspect_ratio(false)
        .alt_text("");
    image.paint_at(ui, rect);
}

fn monogram(title: &Title) -> String {
    title
        .name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "D".to_owned())
}

/// Paints either the folder's cover image or a typographic fallback poster.
/// The fallback is built from the title's own palette, monogram and name so a
/// missing scan never turns into a blank rectangle.
pub fn paint_poster(ui: &Ui, rect: Rect, title: &Title, covers: &mut CoverService, radius: u8) {
    if let Some(url) = &title.cover_url
        && let Some(texture) = covers.request(url, CoverSize::Card) {
            paint_cover(ui, rect, &texture, radius);
            return;
        }
    paint_fallback_poster(ui.painter(), rect, title, radius);
}

pub fn paint_fallback_poster(painter: &Painter, rect: Rect, title: &Title, radius: u8) {
    let (top, bottom, ink) = theme::fallback_palette(title.id);
    let rounding = CornerRadius::same(radius);
    painter.rect_filled(rect, rounding, top);
    let split = rect.top() + rect.height() * 0.46;
    let lower = Rect::from_min_max(pos2(rect.left(), split), rect.max);
    painter.rect_filled(lower, CornerRadius { nw: 0, ne: 0, sw: radius, se: radius }, bottom);

    // Quiet geometric motif kept well inside the rounded edges.
    let center = pos2(rect.left() + rect.width() * 0.72, rect.top() + rect.height() * 0.30);
    painter.circle_filled(center, rect.width() * 0.34, theme::alpha(ink, 0.12));
    painter.circle_stroke(center, rect.width() * 0.23, Stroke::new(1.5, theme::alpha(ink, 0.32)));
    let arc: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = -0.4 + (i as f32 / 24.0) * std::f32::consts::PI * 1.15;
            pos2(center.x + rect.width() * 0.45 * a.cos(), center.y + rect.width() * 0.45 * a.sin())
        })
        .collect();
    painter.add(egui::Shape::line(arc, Stroke::new(2.0, theme::alpha(ink, 0.22))));

    let clipped = painter.with_clip_rect(rect.shrink(1.0));
    let letter = monogram(title);
    let mono_size = (rect.width() * 0.46).clamp(28.0, 120.0);
    let mono_galley = clipped.layout_no_wrap(letter, theme::display(mono_size), theme::alpha(ink, 0.92));
    clipped.galley(pos2(rect.left() + rect.width() * 0.09, rect.top() + rect.height() * 0.13), mono_galley, theme::alpha(ink, 0.92));

    // Name block anchored to the bottom.
    let pad = (rect.width() * 0.075).clamp(8.0, 16.0);
    let name_font = theme::display_soft((rect.width() * 0.105).clamp(12.0, 21.0));
    let name = clipped.layout(title.name.clone(), name_font, theme::TEXT, rect.width() - pad * 2.0);
    let max_h = rect.height() * 0.38;
    let name_y = rect.bottom() - pad - name.size().y.min(max_h);
    clipped.galley(pos2(rect.left() + pad, name_y), name, theme::TEXT);
    painter.line_segment(
        [pos2(rect.left() + pad, name_y - 10.0), pos2(rect.left() + pad + 22.0, name_y - 10.0)],
        Stroke::new(2.5, ink),
    );

    painter.rect_stroke(rect, rounding, Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.07)), StrokeKind::Inside);
}

/// Wide artwork for the hero and detail header.
pub fn paint_backdrop(ui: &Ui, rect: Rect, title: &Title, covers: &mut CoverService, radius: u8) {
    if let Some(url) = &title.cover_url
        && let Some(texture) = covers.request(url, CoverSize::Backdrop) {
            paint_cover(ui, rect, &texture, radius);
            return;
        }
    let (top, bottom, ink) = theme::fallback_palette(title.id);
    let rounding = CornerRadius::same(radius);
    let painter = ui.painter();
    painter.rect_filled(rect, rounding, mix(top, bottom, 0.55));
    let center = pos2(rect.left() + rect.width() * 0.78, rect.top() + rect.height() * 0.45);
    painter.with_clip_rect(rect).circle_filled(center, rect.height() * 0.42, theme::alpha(ink, 0.10));
    let clipped = painter.with_clip_rect(rect.shrink(2.0));
    let letter = monogram(title);
    let mono_size = (rect.height() * 0.7).clamp(60.0, 300.0);
    let galley = clipped.layout_no_wrap(letter, theme::display(mono_size), theme::alpha(ink, 0.22));
    clipped.galley(center - galley.size() / 2.0, galley, theme::alpha(ink, 0.22));
    painter.rect_stroke(rect, rounding, Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.07)), StrokeKind::Inside);
}

/// Small status pill used in headers: connection state, mirror, quality.
pub fn status_pill(ui: &mut Ui, icon: Icon, label: &str, color: Color32) -> Response {
    let font = theme::semi(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), color);
    let width = galley.size().x + 40.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(15), theme::alpha(color, 0.12));
    let icon_rect = Rect::from_min_size(pos2(rect.left() + 11.0, rect.center().y - 7.5), Vec2::splat(15.0));
    icons::paint(ui.painter(), icon_rect, icon, color);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    ui.painter().galley(pos2(rect.left() + 31.0, rect.center().y - galley.size().y / 2.0), galley, color);
    response
}

/// Centred empty state with an icon, headline and supporting line.
pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, body: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(42.0);
        let (rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 32.0, theme::SURFACE_2);
        icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(28.0)), icon, theme::MUTED);
        ui.add_space(14.0);
        ui.label(RichText::new(title).font(theme::display_soft(22.0)).color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(RichText::new(body).font(theme::body(13.5)).color(theme::MUTED));
        ui.add_space(24.0);
    });
}

/// Section heading: large display title with optional count + right action.
/// Returns true when the action button was clicked.
pub fn section_heading(ui: &mut Ui, title: &str, count: Option<usize>, action: Option<&str>) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::display_soft(24.0)).color(theme::TEXT));
        if let Some(count) = count {
            ui.add_space(2.0);
            ui.label(RichText::new(count.to_string()).font(theme::medium(13.0)).color(theme::FAINT));
        }
        if let Some(action) = action {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let response = button_icon(ui, Some(Icon::ChevronRight), action, ButtonKind::Ghost);
                clicked = response.clicked();
            });
        }
    });
    clicked
}

/// Pill with the title's kind, e.g. `Series` or `Film`.
pub fn kind_label(title: &Title) -> &'static str {
    match (title.kind, title.category) {
        (TitleKind::Movie, _) => "Film",
        (TitleKind::Series, crate::catalog::CategoryKind::Anime) => "Anime",
        (TitleKind::Series, crate::catalog::CategoryKind::Animation) => "Animation",
        (TitleKind::Series, _) => "Series",
    }
}
