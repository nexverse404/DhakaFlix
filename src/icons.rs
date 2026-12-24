//! Small one-colour vector icons drawn directly with egui's painter.
//! Keeping them vector avoids an icon-font dependency and keeps every glyph
//! crisp at any scale.

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    Search,
    Film,
    Tv,
    Sparkles,
    Sliders,
    Play,
    Pause,
    ArrowLeft,
    ChevronLeft,
    ChevronRight,
    Volume,
    VolumeOff,
    Captions,
    Audio,
    Maximize,
    Minimize,
    Close,
    Check,
    Plus,
    Wifi,
    WifiOff,
    Refresh,
    Trash,
    Info,
    SkipForward,
    Palette,
    Layers,
}

/// Paints `icon` inside `rect` (a square is recommended).
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let width = (size / 11.5).clamp(1.35, 2.6);
    let stroke = Stroke::new(width, color);
    let p = |x: f32, y: f32| pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([p(a.0, a.1), p(b.0, b.1)], stroke);
    };
    let poly = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::line(pts, stroke));
    };
    let filled_poly = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    };

    match icon {
        Icon::Home => {
            poly(&[(0.12, 0.48), (0.5, 0.14), (0.88, 0.48)]);
            poly(&[(0.22, 0.43), (0.22, 0.86), (0.78, 0.86), (0.78, 0.43)]);
            poly(&[(0.42, 0.86), (0.42, 0.61), (0.58, 0.61), (0.58, 0.86)]);
        }
        Icon::Search => {
            painter.circle_stroke(p(0.43, 0.43), size * 0.27, stroke);
            line((0.63, 0.63), (0.86, 0.86));
        }
        Icon::Film => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.11, 0.2), p(0.89, 0.8)),
                CornerRadius::same((size * 0.09) as u8),
                stroke,
                egui::StrokeKind::Inside,
            );
            line((0.32, 0.2), (0.32, 0.8));
            line((0.68, 0.2), (0.68, 0.8));
            for y in [0.32, 0.5, 0.68] {
                line((0.16, y), (0.24, y));
                line((0.76, y), (0.84, y));
            }
        }
        Icon::Tv => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.11, 0.25), p(0.89, 0.76)),
                CornerRadius::same((size * 0.09) as u8),
                stroke,
                egui::StrokeKind::Inside,
            );
            poly(&[(0.35, 0.1), (0.5, 0.25), (0.65, 0.1)]);
            line((0.38, 0.89), (0.62, 0.89));
        }
        Icon::Sparkles => {
            filled_poly(&[
                (0.46, 0.1),
                (0.55, 0.37),
                (0.5, 0.46),
                (0.41, 0.37),
            ]);
            poly(&[
                (0.46, 0.12),
                (0.54, 0.38),
                (0.86, 0.48),
                (0.54, 0.57),
                (0.46, 0.86),
                (0.38, 0.57),
                (0.08, 0.48),
                (0.38, 0.38),
                (0.46, 0.12),
            ]);
            painter.circle_filled(p(0.81, 0.2), size * 0.045, color);
        }
        Icon::Sliders => {
            for (y, knob) in [(0.27, 0.66), (0.5, 0.36), (0.73, 0.58)] {
                line((0.12, y), (0.88, y));
                painter.circle_filled(p(knob, y), size * 0.075, crate::theme::SURFACE);
                painter.circle_stroke(p(knob, y), size * 0.07, stroke);
            }
        }
        Icon::Play => {
            filled_poly(&[(0.32, 0.17), (0.85, 0.5), (0.32, 0.83)]);
        }
        Icon::Pause => {
            let radius = CornerRadius::same((size * 0.04) as u8);
            painter.rect_filled(Rect::from_min_max(p(0.28, 0.2), p(0.43, 0.8)), radius, color);
            painter.rect_filled(Rect::from_min_max(p(0.57, 0.2), p(0.72, 0.8)), radius, color);
        }
        Icon::ArrowLeft => {
            line((0.8, 0.5), (0.22, 0.5));
            poly(&[(0.43, 0.27), (0.2, 0.5), (0.43, 0.73)]);
        }
        Icon::ChevronLeft => poly(&[(0.62, 0.22), (0.36, 0.5), (0.62, 0.78)]),
        Icon::ChevronRight => poly(&[(0.38, 0.22), (0.64, 0.5), (0.38, 0.78)]),
        Icon::Volume | Icon::VolumeOff => {
            poly(&[(0.1, 0.4), (0.27, 0.4), (0.47, 0.22), (0.47, 0.78), (0.27, 0.6), (0.1, 0.6), (0.1, 0.4)]);
            if icon == Icon::Volume {
                poly(&[(0.58, 0.37), (0.66, 0.5), (0.58, 0.63)]);
                poly(&[(0.71, 0.26), (0.84, 0.5), (0.71, 0.74)]);
            } else {
                line((0.6, 0.38), (0.86, 0.64));
                line((0.86, 0.38), (0.6, 0.64));
            }
        }
        Icon::Captions => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.1, 0.22), p(0.9, 0.78)),
                CornerRadius::same((size * 0.08) as u8),
                stroke,
                egui::StrokeKind::Inside,
            );
            line((0.23, 0.54), (0.41, 0.54));
            line((0.23, 0.65), (0.36, 0.65));
            line((0.58, 0.54), (0.77, 0.54));
            line((0.63, 0.65), (0.77, 0.65));
        }
        Icon::Audio => {
            for (x, h) in [(0.17, 0.22), (0.335, 0.46), (0.5, 0.68), (0.665, 0.38), (0.83, 0.26)] {
                painter.rect_filled(
                    Rect::from_center_size(p(x, 0.5), vec2((size * 0.075).max(2.0), rect.height() * h)),
                    CornerRadius::same(4),
                    color,
                );
            }
        }
        Icon::Maximize => {
            for (corner, dx, dy) in [((0.14, 0.14), 1.0, 1.0), ((0.86, 0.14), -1.0, 1.0), ((0.14, 0.86), 1.0, -1.0), ((0.86, 0.86), -1.0, -1.0)] {
                poly(&[(corner.0 + 0.22 * dx, corner.1), (corner.0, corner.1), (corner.0, corner.1 + 0.22 * dy)]);
            }
        }
        Icon::Minimize => {
            for (corner, dx, dy) in [((0.14, 0.14), 1.0, 1.0), ((0.86, 0.14), -1.0, 1.0), ((0.14, 0.86), 1.0, -1.0), ((0.86, 0.86), -1.0, -1.0)] {
                poly(&[(corner.0 + 0.22 * dx, corner.1 + 0.22 * dy), (corner.0 + 0.22 * dx, corner.1), (corner.0, corner.1), (corner.0, corner.1 + 0.22 * dy)]);
                poly(&[(corner.0 + 0.22 * dx, corner.1 + 0.22 * dy), (corner.0 + 0.36 * dx, corner.1 + 0.22 * dy)]);
                poly(&[(corner.0 + 0.22 * dx, corner.1 + 0.22 * dy), (corner.0 + 0.22 * dx, corner.1 + 0.36 * dy)]);
            }
        }
        Icon::Close => {
            line((0.22, 0.22), (0.78, 0.78));
            line((0.78, 0.22), (0.22, 0.78));
        }
        Icon::Check => poly(&[(0.18, 0.52), (0.42, 0.76), (0.84, 0.26)]),
        Icon::Plus => {
            line((0.5, 0.18), (0.5, 0.82));
            line((0.18, 0.5), (0.82, 0.5));
        }
        Icon::Wifi | Icon::WifiOff => {
            let center = p(0.5, 0.8);
            for radius in [0.22, 0.4, 0.58] {
                let r = size * radius;
                let points: Vec<Pos2> = (0..13)
                    .map(|i| {
                        let angle = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / 12.0);
                        pos2(center.x + r * angle.cos(), center.y + r * angle.sin() * 0.95)
                    })
                    .collect();
                painter.add(Shape::line(points, stroke));
            }
            painter.circle_filled(center, size * 0.055, color);
            if icon == Icon::WifiOff {
                line((0.15, 0.15), (0.85, 0.85));
            }
        }
        Icon::Refresh => {
            let center = p(0.5, 0.5);
            let r = size * 0.32;
            let points: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (i as f32 / 28.0);
                    pos2(center.x + r * angle.cos(), center.y + r * angle.sin())
                })
                .collect();
            painter.add(Shape::line(points, stroke));
            poly(&[(0.58, 0.1), (0.72, 0.17), (0.6, 0.3)]);
        }
        Icon::Trash => {
            line((0.14, 0.26), (0.86, 0.26));
            poly(&[(0.38, 0.26), (0.4, 0.14), (0.6, 0.14), (0.62, 0.26)]);
            poly(&[(0.22, 0.26), (0.27, 0.86), (0.73, 0.86), (0.78, 0.26)]);
            line((0.42, 0.42), (0.43, 0.72));
            line((0.58, 0.42), (0.57, 0.72));
        }
        Icon::Info => {
            painter.circle_stroke(p(0.5, 0.5), size * 0.37, stroke);
            line((0.5, 0.46), (0.5, 0.72));
            painter.circle_filled(p(0.5, 0.3), size * 0.055, color);
        }
        Icon::SkipForward => {
            filled_poly(&[(0.24, 0.2), (0.66, 0.5), (0.24, 0.8)]);
            line((0.76, 0.2), (0.76, 0.8));
        }
        Icon::Palette => {
            painter.circle_stroke(p(0.5, 0.5), size * 0.36, stroke);
            painter.circle_filled(p(0.37, 0.42), size * 0.055, color);
            painter.circle_filled(p(0.56, 0.33), size * 0.055, color);
            painter.circle_filled(p(0.68, 0.5), size * 0.055, color);
            painter.circle_filled(p(0.5, 0.66), size * 0.055, color);
        }
        Icon::Layers => {
            poly(&[(0.5, 0.14), (0.88, 0.36), (0.5, 0.58), (0.12, 0.36), (0.5, 0.14)]);
            poly(&[(0.12, 0.52), (0.5, 0.74), (0.88, 0.52)]);
            poly(&[(0.12, 0.68), (0.5, 0.9), (0.88, 0.68)]);
        }
    }
}

/// Allocates a non-interactive icon of `size` points.
pub fn show(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    paint(ui.painter(), rect, icon, color);
    response
}

/// Smaller replacement for the old `ui.image` call in button content.
pub fn dots_spinner(ui: &mut egui::Ui, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let time = ui.input(|i| i.time) as f32;
    for index in 0..3 {
        let phase = time * 3.0 + index as f32 * 0.5;
        let opacity = 0.35 + 0.65 * (phase.sin() * 0.5 + 0.5);
        let x = rect.left() + rect.width() * (0.2 + 0.3 * index as f32);
        ui.painter().circle_filled(pos2(x, rect.center().y), size * 0.12, color.gamma_multiply(opacity));
    }
    ui.ctx().request_repaint();
}
