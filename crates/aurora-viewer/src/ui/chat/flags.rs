//! Small flags for the languages of the chat translation, painted: neither
//! Tabler's icons nor the system's emoji have them. A flag stands for its
//! language, not for where someone lives: its tooltip names the language.

use aurora_translate::Language;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

// theme-guard: content — the colors of the flags
const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
const BLACK: Color32 = Color32::from_rgb(20, 20, 20);
const RED: Color32 = Color32::from_rgb(206, 32, 41);
const BLUE: Color32 = Color32::from_rgb(20, 60, 150);
const SKY: Color32 = Color32::from_rgb(0, 91, 187);
const GREEN: Color32 = Color32::from_rgb(0, 122, 61);
const GOLD: Color32 = Color32::from_rgb(255, 205, 0);

/// The width of a flag for its height.
pub(super) const ASPECT: f32 = 1.5;

enum Design {
    /// Bands from the top, each with its share of the height.
    Rows(&'static [(Color32, f32)]),
    /// Bands from the left, each with its share of the width.
    Columns(&'static [(Color32, f32)]),
    /// One colour, and what [`mark`] paints over it.
    Plain(Color32),
}

fn design(language: Language) -> Design {
    use Design::{Columns, Plain, Rows};
    match language {
        Language::English => Plain(BLUE),
        Language::Danish | Language::Turkish | Language::Chinese => Plain(RED),
        Language::Japanese | Language::Korean => Plain(WHITE),
        Language::German => Rows(&[(BLACK, 1.0), (RED, 1.0), (GOLD, 1.0)]),
        Language::Spanish => Rows(&[(RED, 1.0), (GOLD, 2.0), (RED, 1.0)]),
        Language::French => Columns(&[(BLUE, 1.0), (WHITE, 1.0), (RED, 1.0)]),
        Language::Italian => Columns(&[(GREEN, 1.0), (WHITE, 1.0), (RED, 1.0)]),
        Language::Hungarian => Rows(&[(RED, 1.0), (WHITE, 1.0), (GREEN, 1.0)]),
        Language::Dutch => Rows(&[(RED, 1.0), (WHITE, 1.0), (BLUE, 1.0)]),
        Language::Polish => Rows(&[(WHITE, 1.0), (RED, 1.0)]),
        Language::Portuguese => Columns(&[(GREEN, 2.0), (RED, 3.0)]),
        Language::Russian => Rows(&[(WHITE, 1.0), (SKY, 1.0), (RED, 1.0)]),
        Language::Ukrainian => Rows(&[(SKY, 1.0), (GOLD, 1.0)]),
    }
}

/// Paints the flag of `language` in `rect`, with a thin `edge` that keeps a
/// white band off a light background.
pub(super) fn paint(painter: &Painter, rect: Rect, language: Language, edge: Color32) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let bands = |bands: &[(Color32, f32)], rows: bool| {
        let whole: f32 = bands.iter().map(|(_, share)| share).sum();
        let mut from = 0.0;
        for (color, share) in bands {
            let to = from + share / whole;
            let band = if rows {
                Rect::from_min_max(at(rect, 0.0, from), at(rect, 1.0, to))
            } else {
                Rect::from_min_max(at(rect, from, 0.0), at(rect, to, 1.0))
            };
            painter.rect_filled(band, 0.0, *color);
            from = to;
        }
    };
    match design(language) {
        Design::Rows(rows) => bands(rows, true),
        Design::Columns(columns) => bands(columns, false),
        Design::Plain(color) => {
            painter.rect_filled(rect, 0.0, color);
        }
    }
    mark(&painter, rect, language);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
}

/// The point at these shares of the width and the height.
fn at(rect: Rect, x: f32, y: f32) -> Pos2 {
    rect.lerp_inside(vec2(x, y))
}

/// What a flag has over its bands, as much as shows at this size.
fn mark(painter: &Painter, rect: Rect, language: Language) {
    let h = rect.height();
    let line = |from: (f32, f32), to: (f32, f32), width: f32, color| {
        painter.line_segment([at(rect, from.0, from.1), at(rect, to.0, to.1)], Stroke::new(h * width, color));
    };
    match language {
        Language::English => {
            for (width, color) in [(0.24, WHITE), (0.1, RED)] {
                line((0.0, 0.0), (1.0, 1.0), width, color);
                line((0.0, 1.0), (1.0, 0.0), width, color);
            }
            for (width, color) in [(0.36, WHITE), (0.2, RED)] {
                line((0.5, 0.0), (0.5, 1.0), width, color);
                line((0.0, 0.5), (1.0, 0.5), width, color);
            }
        }
        Language::Danish => {
            line((0.38, 0.0), (0.38, 1.0), 0.17, WHITE);
            line((0.0, 0.5), (1.0, 0.5), 0.17, WHITE);
        }
        Language::Turkish => {
            painter.circle_filled(at(rect, 0.38, 0.5), h * 0.28, WHITE);
            painter.circle_filled(at(rect, 0.44, 0.5), h * 0.22, RED);
            painter.add(star_shape(at(rect, 0.62, 0.5), h * 0.15, WHITE));
        }
        Language::Chinese => {
            painter.add(star_shape(at(rect, 0.27, 0.36), h * 0.24, GOLD));
            for (x, y) in [(0.52, 0.16), (0.6, 0.34), (0.52, 0.54)] {
                painter.circle_filled(at(rect, x, y), h * 0.06, GOLD);
            }
        }
        Language::Japanese => {
            painter.circle_filled(rect.center(), h * 0.3, RED);
        }
        Language::Korean => {
            painter.circle_filled(rect.center(), h * 0.27, RED);
            let below = Rect::from_min_max(at(rect, 0.0, 0.5), rect.max);
            painter
                .with_clip_rect(below.intersect(painter.clip_rect()))
                .circle_filled(rect.center(), h * 0.27, BLUE);
            for (x, y) in [(0.16, 0.22), (0.84, 0.22), (0.16, 0.78), (0.84, 0.78)] {
                painter.circle_filled(at(rect, x, y), h * 0.08, BLACK);
            }
        }
        Language::Portuguese => {
            painter.circle_filled(at(rect, 0.4, 0.5), h * 0.22, GOLD);
        }
        _ => {}
    }
}

/// A five-pointed star, as a fan of triangles: it is not convex.
fn star_shape(center: Pos2, radius: f32, color: Color32) -> Shape {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..10u32 {
        let angle = std::f32::consts::PI * (i as f32 / 5.0 - 0.5);
        let r = if i % 2 == 0 { radius } else { radius * 0.4 };
        mesh.colored_vertex(pos2(center.x + r * angle.cos(), center.y + r * angle.sin()), color);
        mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
    }
    Shape::mesh(mesh)
}
