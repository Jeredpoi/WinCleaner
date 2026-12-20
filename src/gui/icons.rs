//! Vector icons drawn with the painter (the bundled fonts lack these symbols).

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, pos2, vec2};
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub enum Icon {
    Sparkle,
    Clock,
    Gear,
    Info,
    Check,
}

/// Draws `icon` centered at `c`, fitting a `size`×`size` box.
pub fn draw(p: &Painter, icon: Icon, c: Pos2, size: f32, color: Color32) {
    let r = size / 2.0;
    let w = (size / 11.0).max(1.4);
    let stroke = Stroke::new(w, color);
    match icon {
        Icon::Sparkle => {
            let pts: Vec<Pos2> = (0..8)
                .map(|i| {
                    let a = TAU / 4.0 * (i as f32 / 2.0) - TAU / 4.0;
                    let rad = if i % 2 == 0 { r } else { r * 0.28 };
                    pos2(c.x + rad * a.cos(), c.y + rad * a.sin())
                })
                .collect();
            p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Clock => {
            p.circle_stroke(c, r * 0.9, stroke);
            p.line_segment([c, c + vec2(0.0, -r * 0.55)], stroke);
            p.line_segment([c, c + vec2(r * 0.4, r * 0.15)], stroke);
        }
        Icon::Gear => {
            for i in 0..8 {
                let a = TAU / 8.0 * i as f32;
                let d = vec2(a.cos(), a.sin());
                p.line_segment(
                    [c + d * r * 0.62, c + d * r * 0.98],
                    Stroke::new(w * 1.6, color),
                );
            }
            p.circle_stroke(c, r * 0.62, stroke);
            p.circle_stroke(c, r * 0.22, stroke);
        }
        Icon::Info => {
            p.circle_stroke(c, r * 0.9, stroke);
            p.circle_filled(c + vec2(0.0, -r * 0.38), w * 0.8, color);
            p.line_segment([c + vec2(0.0, -r * 0.05), c + vec2(0.0, r * 0.5)], stroke);
        }
        Icon::Check => {
            let pts = vec![
                c + vec2(-r * 0.6, 0.0),
                c + vec2(-r * 0.15, r * 0.45),
                c + vec2(r * 0.65, -r * 0.45),
            ];
            p.add(Shape::line(pts, Stroke::new(w * 1.8, color)));
        }
    }
}
