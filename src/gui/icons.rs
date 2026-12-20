//! Line icons from the "Icons" board: 24×24 grid, 1.5 px stroke, drawn with the painter
//! from tiny SVG path strings (no font glyphs, no image decoding).

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Clean,
    Disk,
    Folder,
    Timer,
    Journal,
    Shield,
    Cloud,
    Sliders,
    Warning,
    Restore,
    Trash,
    Globe,
    Games,
    Dev,
    System,
    Sync,
    Check,
    Lock,
    Search,
    Plus,
    Close,
    Info,
    ChevronDown,
    Help,
}

enum Sh {
    Path(&'static str),
    Circle(f32, f32, f32),
    Dot(f32, f32, f32),
    Rect(f32, f32, f32, f32, f32),
}
use Sh::{Circle, Dot, Path, Rect as R};

fn shapes(i: Icon) -> &'static [Sh] {
    match i {
        Icon::Clean => &[
            Path("M12 3v6"),
            Path("M7 9h10l1.5 4.5h-13z"),
            Path("M8.5 13.5V20M12 13.5V21M15.5 13.5V20"),
        ],
        Icon::Disk => &[
            R(3.0, 6.0, 18.0, 12.0, 3.0),
            Path("M3 14h18"),
            Dot(17.0, 16.2, 0.8),
        ],
        Icon::Folder => &[Path(
            "M3 7.5A1.5 1.5 0 014.5 6h4.2l2 2.2h8.8A1.5 1.5 0 0121 9.7v8.8a1.5 1.5 0 01-1.5 1.5h-15A1.5 1.5 0 013 18.5z",
        )],
        Icon::Timer => &[
            Circle(12.0, 13.5, 7.5),
            Path("M12 9.5v4l2.5 1.5"),
            Path("M9.5 3h5"),
        ],
        Icon::Journal => &[
            Path("M6 3h9l4 4v14H6z"),
            Path("M15 3v4h4"),
            Path("M9 12h7M9 16h7"),
        ],
        Icon::Shield => &[
            Path("M12 3l7.5 3v5.5c0 4.5-3 8-7.5 9.5-4.5-1.5-7.5-5-7.5-9.5V6z"),
            Path("M9 12l2.2 2.2L15.5 10"),
        ],
        Icon::Cloud => &[
            Path("M7.5 18.5h10a4 4 0 00.6-7.95 5.5 5.5 0 00-10.6 1.2 3.5 3.5 0 000 6.75z"),
            Dot(12.0, 14.3, 0.9),
        ],
        Icon::Sliders => &[
            Path("M4 7h9M17 7h3M4 17h3M11 17h9"),
            Circle(15.0, 7.0, 2.0),
            Circle(9.0, 17.0, 2.0),
        ],
        Icon::Warning => &[
            Path("M12 4l9 16H3z"),
            Path("M12 10v4.5"),
            Dot(12.0, 17.2, 0.8),
        ],
        Icon::Restore => &[
            Path("M4 12a8 8 0 108-8 8 8 0 00-5.7 2.4L4 8.5"),
            Path("M4 4v4.5h4.5"),
        ],
        Icon::Trash => &[
            Path("M4 7h16M9.5 7V4.5h5V7M6.5 7l.8 12.5h9.4L17.5 7"),
            Path("M10 11v5M14 11v5"),
        ],
        Icon::Globe => &[
            Circle(12.0, 12.0, 8.5),
            Path("M3.5 12h17"),
            Path(
                "M12 3.5c2.5 2.5 3.5 5.3 3.5 8.5s-1 6-3.5 8.5c-2.5-2.5-3.5-5.3-3.5-8.5s1-6 3.5-8.5z",
            ),
        ],
        Icon::Games => &[
            Path(
                "M7 8h10a4 4 0 014 4.2l-.5 3.5a2.2 2.2 0 01-3.8 1.2L15 15H9l-1.7 1.9a2.2 2.2 0 01-3.8-1.2L3 12.2A4 4 0 017 8z",
            ),
            Path("M8 10.5v3M6.5 12h3"),
            Dot(15.6, 11.2, 0.8),
            Dot(17.6, 13.0, 0.8),
        ],
        Icon::Dev => &[Path("M8.5 7L3.5 12l5 5M15.5 7l5 5-5 5M13.5 5l-3 14")],
        Icon::System => &[R(3.0, 4.5, 18.0, 12.0, 2.0), Path("M9 20h6M12 16.5V20")],
        Icon::Sync => &[
            Path("M4 12a8 8 0 0113.7-5.6L20 8.5"),
            Path("M20 4v4.5h-4.5"),
            Path("M20 12a8 8 0 01-13.7 5.6L4 15.5"),
            Path("M4 20v-4.5h4.5"),
        ],
        Icon::Check => &[Path("M5 12.5l4.5 4.5L19 7.5")],
        Icon::Lock => &[
            R(5.0, 10.5, 14.0, 9.5, 2.0),
            Path("M8 10.5V8a4 4 0 018 0v2.5"),
        ],
        Icon::Search => &[Circle(11.0, 11.0, 6.5), Path("M16 16l4.5 4.5")],
        Icon::Plus => &[Path("M12 5v14M5 12h14")],
        Icon::Close => &[Path("M6 6l12 12M18 6L6 18")],
        Icon::Info => &[
            Circle(12.0, 12.0, 8.5),
            Path("M12 11v5.5"),
            Dot(12.0, 7.9, 0.9),
        ],
        Icon::ChevronDown => &[Path("M6 9.5l6 6 6-6")],
        Icon::Help => &[
            Circle(12.0, 12.0, 8.5),
            Path("M9.6 9.6a2.5 2.5 0 114 2c-.9.6-1.6 1.1-1.6 2.2"),
            Dot(12.0, 16.6, 0.9),
        ],
    }
}

/// Draws `icon` centred in a square of `size` px. `size` is 16, 20 or 24 in the design.
pub fn draw(p: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let k = size / 24.0;
    let o = center - vec2(size / 2.0, size / 2.0);
    let at = |x: f32, y: f32| pos2(o.x + x * k, o.y + y * k);
    let stroke = Stroke::new(1.5 * (size / 20.0).clamp(0.8, 1.2), color);
    for s in shapes(icon) {
        match *s {
            Path(d) => {
                for (pts, closed) in flatten(d) {
                    let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
                    if closed {
                        p.add(Shape::closed_line(pts, stroke));
                    } else {
                        p.add(Shape::line(pts, stroke));
                    }
                }
            }
            Circle(cx, cy, r) => {
                p.circle_stroke(at(cx, cy), r * k, stroke);
            }
            Dot(cx, cy, r) => {
                p.circle_filled(at(cx, cy), r * k, color);
            }
            R(x, y, w, h, rx) => {
                p.rect_stroke(
                    Rect::from_min_max(at(x, y), at(x + w, y + h)),
                    rx * k,
                    stroke,
                    eframe::egui::StrokeKind::Middle,
                );
            }
        }
    }
}

// --- tiny SVG path flattener ------------------------------------------------------------

struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

impl Lexer<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && (self.s[self.i] == b' ' || self.s[self.i] == b',') {
            self.i += 1;
        }
    }
    fn more(&mut self) -> bool {
        self.skip();
        self.i < self.s.len() && !self.s[self.i].is_ascii_alphabetic()
    }
    fn num(&mut self) -> f32 {
        self.skip();
        let st = self.i;
        if self.i < self.s.len() && (self.s[self.i] == b'-' || self.s[self.i] == b'+') {
            self.i += 1;
        }
        let mut dot = false;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == b'.' && !dot {
                dot = true;
                self.i += 1;
            } else {
                break;
            }
        }
        std::str::from_utf8(&self.s[st..self.i])
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(0.0)
    }
    /// Arc flags are single characters and may be glued to the next number (`014.5`).
    fn flag(&mut self) -> bool {
        self.skip();
        let c = self.s.get(self.i).copied().unwrap_or(b'0');
        self.i += 1;
        c == b'1'
    }
}

type Pt = (f32, f32);

fn flatten(d: &str) -> Vec<(Vec<Pt>, bool)> {
    let mut lx = Lexer {
        s: d.as_bytes(),
        i: 0,
    };
    let mut out: Vec<(Vec<Pt>, bool)> = Vec::new();
    let mut cur: Vec<Pt> = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut cmd = b'M';
    loop {
        lx.skip();
        if lx.i >= lx.s.len() {
            break;
        }
        if lx.s[lx.i].is_ascii_alphabetic() {
            cmd = lx.s[lx.i];
            lx.i += 1;
            if cmd == b'z' || cmd == b'Z' {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), true));
                }
                x = sx;
                y = sy;
                continue;
            }
        } else if !lx.more() {
            break;
        }
        let rel = cmd.is_ascii_lowercase();
        let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), false));
                }
                x = bx + lx.num();
                y = by + lx.num();
                sx = x;
                sy = y;
                cur.push((x, y));
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                x = bx + lx.num();
                y = by + lx.num();
                cur.push((x, y));
            }
            b'H' => {
                x = if rel { x } else { 0.0 } + lx.num();
                cur.push((x, y));
            }
            b'V' => {
                y = if rel { y } else { 0.0 } + lx.num();
                cur.push((x, y));
            }
            b'C' => {
                let c1 = (bx + lx.num(), by + lx.num());
                let c2 = (bx + lx.num(), by + lx.num());
                let e = (bx + lx.num(), by + lx.num());
                for i in 1..=10 {
                    let t = i as f32 / 10.0;
                    let u = 1.0 - t;
                    cur.push((
                        u * u * u * x
                            + 3.0 * u * u * t * c1.0
                            + 3.0 * u * t * t * c2.0
                            + t * t * t * e.0,
                        u * u * u * y
                            + 3.0 * u * u * t * c1.1
                            + 3.0 * u * t * t * c2.1
                            + t * t * t * e.1,
                    ));
                }
                x = e.0;
                y = e.1;
            }
            b'A' => {
                let (rx, ry) = (lx.num(), lx.num());
                let rot = lx.num();
                let large = lx.flag();
                let sweep = lx.flag();
                let e = (bx + lx.num(), by + lx.num());
                arc(&mut cur, (x, y), rx, ry, rot, large, sweep, e);
                x = e.0;
                y = e.1;
            }
            _ => break,
        }
    }
    if !cur.is_empty() {
        out.push((cur, false));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn arc(
    out: &mut Vec<Pt>,
    from: Pt,
    rx: f32,
    ry: f32,
    rot_deg: f32,
    large: bool,
    sweep: bool,
    to: Pt,
) {
    if rx == 0.0 || ry == 0.0 || from == to {
        out.push(to);
        return;
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    let phi = rot_deg.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let dx = (from.0 - to.0) / 2.0;
    let dy = (from.1 - to.1) / 2.0;
    let x1 = cp * dx + sp * dy;
    let y1 = -sp * dx + cp * dy;
    let lam = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let cx1 = co * rx * y1 / ry;
    let cy1 = -co * ry * x1 / rx;
    let cx = cp * cx1 - sp * cy1 + (from.0 + to.0) / 2.0;
    let cy = sp * cx1 + cp * cy1 + (from.1 + to.1) / 2.0;
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let th1 = ang(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dth = ang(
        (x1 - cx1) / rx,
        (y1 - cy1) / ry,
        (-x1 - cx1) / rx,
        (-y1 - cy1) / ry,
    );
    if !sweep && dth > 0.0 {
        dth -= 2.0 * PI;
    } else if sweep && dth < 0.0 {
        dth += 2.0 * PI;
    }
    let n = ((dth.abs() / (PI / 2.0)) * 6.0).ceil().max(2.0) as usize;
    for i in 1..=n {
        let t = th1 + dth * i as f32 / n as f32;
        let (ex, ey) = (rx * t.cos(), ry * t.sin());
        out.push((cp * ex - sp * ey + cx, sp * ex + cp * ey + cy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcs_with_glued_flags_end_where_they_should() {
        let v = flatten("M3 7.5A1.5 1.5 0 014.5 6h4.2");
        let pts = &v[0].0;
        let (ex, ey) = pts[pts.len() - 1];
        assert!(
            (ex - 8.7).abs() < 1e-3 && (ey - 6.0).abs() < 1e-3,
            "{pts:?}"
        );
    }

    #[test]
    fn every_icon_has_geometry() {
        for i in [
            Icon::Clean,
            Icon::Disk,
            Icon::Cloud,
            Icon::Restore,
            Icon::Games,
        ] {
            assert!(!shapes(i).is_empty());
        }
        let v = flatten("M12 3v6M7 9h10l1.5 4.5h-13z");
        assert_eq!(v.len(), 2);
        assert!(v[1].1);
    }
}
