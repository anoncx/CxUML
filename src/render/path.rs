use crate::geom::{Pt, Rect};
use std::fmt::Write;

const KAPPA: f64 = 0.552_284_75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    M(Pt),
    L(Pt),
    C(Pt, Pt, Pt),
    Z,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathData(pub Vec<Op>);

pub fn num(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        let s = format!("{r:.2}");
        s.trim_end_matches('0').to_string()
    }
}

impl PathData {
    pub fn move_to(&mut self, p: Pt) -> &mut Self {
        self.0.push(Op::M(p));
        self
    }

    pub fn line_to(&mut self, p: Pt) -> &mut Self {
        self.0.push(Op::L(p));
        self
    }

    pub fn cubic_to(&mut self, a: Pt, b: Pt, p: Pt) -> &mut Self {
        self.0.push(Op::C(a, b, p));
        self
    }

    pub fn close(&mut self) -> &mut Self {
        self.0.push(Op::Z);
        self
    }

    pub fn polyline(pts: &[Pt]) -> Self {
        let mut p = PathData::default();
        p.add_polyline(pts);
        p
    }

    pub fn add_polyline(&mut self, pts: &[Pt]) -> &mut Self {
        for (i, pt) in pts.iter().enumerate() {
            if i == 0 {
                self.move_to(*pt);
            } else {
                self.line_to(*pt);
            }
        }
        self
    }

    pub fn polygon(pts: &[Pt]) -> Self {
        let mut p = PathData::polyline(pts);
        p.close();
        p
    }

    pub fn add_ellipse(&mut self, r: &Rect) -> &mut Self {
        let (c, rx, ry) = (r.center(), r.w / 2.0, r.h / 2.0);
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        self.move_to(Pt::new(c.x + rx, c.y))
            .cubic_to(Pt::new(c.x + rx, c.y + ky), Pt::new(c.x + kx, c.y + ry), Pt::new(c.x, c.y + ry))
            .cubic_to(Pt::new(c.x - kx, c.y + ry), Pt::new(c.x - rx, c.y + ky), Pt::new(c.x - rx, c.y))
            .cubic_to(Pt::new(c.x - rx, c.y - ky), Pt::new(c.x - kx, c.y - ry), Pt::new(c.x, c.y - ry))
            .cubic_to(Pt::new(c.x + kx, c.y - ry), Pt::new(c.x + rx, c.y - ky), Pt::new(c.x + rx, c.y))
            .close()
    }

    pub fn ellipse(r: &Rect) -> Self {
        let mut p = PathData::default();
        p.add_ellipse(r);
        p
    }

    pub fn rounded(r: &Rect, radius: f64) -> Self {
        let rad = radius.min(r.w / 2.0).min(r.h / 2.0);
        let k = rad * (1.0 - KAPPA);
        let (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
        let mut p = PathData::default();
        p.move_to(Pt::new(x0 + rad, y0))
            .line_to(Pt::new(x1 - rad, y0))
            .cubic_to(Pt::new(x1 - k, y0), Pt::new(x1, y0 + k), Pt::new(x1, y0 + rad))
            .line_to(Pt::new(x1, y1 - rad))
            .cubic_to(Pt::new(x1, y1 - k), Pt::new(x1 - k, y1), Pt::new(x1 - rad, y1))
            .line_to(Pt::new(x0 + rad, y1))
            .cubic_to(Pt::new(x0 + k, y1), Pt::new(x0, y1 - k), Pt::new(x0, y1 - rad))
            .line_to(Pt::new(x0, y0 + rad))
            .cubic_to(Pt::new(x0, y0 + k), Pt::new(x0 + k, y0), Pt::new(x0 + rad, y0))
            .close();
        p
    }

    pub fn rounded_polyline(pts: &[Pt], radius: f64) -> Self {
        let mut p = PathData::default();
        let Some(first) = pts.first() else { return p };
        p.move_to(*first);
        for i in 1..pts.len() {
            if i + 1 == pts.len() {
                p.line_to(pts[i]);
                break;
            }
            let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
            let r = radius.min(a.dist(b) / 2.0).min(b.dist(c) / 2.0);
            let enter = b + (a - b).norm() * r;
            let leave = b + (c - b).norm() * r;
            p.line_to(enter).cubic_to(enter.lerp(b, KAPPA), leave.lerp(b, KAPPA), leave);
        }
        p
    }

    pub fn curve(pts: &[Pt]) -> Self {
        let mut p = PathData::default();
        let n = pts.len();
        if n < 3 {
            return PathData::polyline(pts);
        }
        p.move_to(pts[0]);
        for i in 0..n - 1 {
            let p0 = pts[i.saturating_sub(1)];
            let (p1, p2) = (pts[i], pts[i + 1]);
            let p3 = pts[(i + 2).min(n - 1)];
            p.cubic_to(p1 + (p2 - p0) * (1.0 / 6.0), p2 - (p3 - p1) * (1.0 / 6.0), p2);
        }
        p
    }

    pub fn flatten(&self) -> Vec<Vec<Pt>> {
        let mut out: Vec<Vec<Pt>> = Vec::new();
        let mut start = Pt::default();
        for op in &self.0 {
            match *op {
                Op::M(p) => {
                    start = p;
                    out.push(vec![p]);
                }
                Op::L(p) => {
                    if let Some(s) = out.last_mut() {
                        s.push(p);
                    }
                }
                Op::C(a, b, p) => {
                    if let Some(s) = out.last_mut() {
                        let p0 = *s.last().unwrap_or(&p);
                        for i in 1..=12 {
                            let t = i as f64 / 12.0;
                            let u = 1.0 - t;
                            s.push(p0 * (u * u * u) + a * (3.0 * u * u * t) + b * (3.0 * u * t * t) + p * (t * t * t));
                        }
                    }
                }
                Op::Z => {
                    if let Some(s) = out.last_mut() {
                        s.push(start);
                    }
                }
            }
        }
        out
    }

    pub fn dashed(&self, on: f64, off: f64) -> PathData {
        let mut out = PathData::default();
        for sub in self.flatten() {
            let (mut drawing, mut left) = (true, on);
            let mut pen_down = false;
            for w in sub.windows(2) {
                let (mut a, b) = (w[0], w[1]);
                let mut seg = a.dist(b);
                while seg > 1e-9 {
                    let step = left.min(seg);
                    let next = a.lerp(b, step / seg);
                    if drawing {
                        if !pen_down {
                            out.move_to(a);
                            pen_down = true;
                        }
                        out.line_to(next);
                    }
                    seg -= step;
                    left -= step;
                    a = next;
                    if left <= 1e-9 {
                        drawing = !drawing;
                        pen_down = false;
                        left = if drawing { on } else { off };
                    }
                }
            }
        }
        out
    }

    pub fn bounds(&self) -> Rect {
        let pts: Vec<Pt> = self
            .0
            .iter()
            .flat_map(|op| match *op {
                Op::M(p) | Op::L(p) => vec![p],
                Op::C(a, b, p) => vec![a, b, p],
                Op::Z => vec![],
            })
            .collect();
        Rect::bounding(&pts)
    }

    pub fn svg(&self) -> String {
        let mut s = String::with_capacity(self.0.len() * 16);
        for op in &self.0 {
            let _ = match *op {
                Op::M(p) => write!(s, "M{} {} ", num(p.x), num(p.y)),
                Op::L(p) => write!(s, "L{} {} ", num(p.x), num(p.y)),
                Op::C(a, b, p) => {
                    write!(s, "C{} {} {} {} {} {} ", num(a.x), num(a.y), num(b.x), num(b.y), num(p.x), num(p.y))
                }
                Op::Z => write!(s, "Z "),
            };
        }
        s.truncate(s.trim_end().len());
        s
    }
}
