use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn dist(self, o: Pt) -> f64 {
        (self - o).len()
    }

    pub fn norm(self) -> Pt {
        let l = self.len();
        if l < 1e-9 {
            Pt::new(1.0, 0.0)
        } else {
            self * (1.0 / l)
        }
    }

    pub fn perp(self) -> Pt {
        Pt::new(-self.y, self.x)
    }

    pub fn lerp(self, o: Pt, t: f64) -> Pt {
        self + (o - self) * t
    }

}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Pt {
    type Output = Pt;
    fn mul(self, k: f64) -> Pt {
        Pt::new(self.x * k, self.y * k)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn spanning(a: Pt, b: Pt) -> Self {
        Self::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub fn center(&self) -> Pt {
        Pt::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn contains(&self, p: Pt) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }

    pub fn contains_rect(&self, o: &Rect) -> bool {
        o.x >= self.x && o.y >= self.y && o.right() <= self.right() && o.bottom() <= self.bottom()
    }

    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }

    pub fn inflate(&self, d: f64) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }

    pub fn translate(&self, d: Pt) -> Rect {
        Rect::new(self.x + d.x, self.y + d.y, self.w, self.h)
    }

    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }

    pub fn bounding(pts: &[Pt]) -> Rect {
        let mut it = pts.iter();
        let Some(first) = it.next() else {
            return Rect::default();
        };
        let (mut a, mut b) = (*first, *first);
        for p in it {
            a = Pt::new(a.x.min(p.x), a.y.min(p.y));
            b = Pt::new(b.x.max(p.x), b.y.max(p.y));
        }
        Rect::spanning(a, b)
    }
}

pub fn snap(v: f64, grid: f64) -> f64 {
    if grid <= 0.0 {
        v
    } else {
        (v / grid).round() * grid
    }
}

pub fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let ab = b - a;
    let l2 = ab.x * ab.x + ab.y * ab.y;
    if l2 < 1e-12 {
        return p.dist(a);
    }
    let t = (((p - a).x * ab.x + (p - a).y * ab.y) / l2).clamp(0.0, 1.0);
    p.dist(a + ab * t)
}

pub fn polyline_dist(p: Pt, pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f64::MAX, f64::min)
}

pub fn polyline_len(pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| w[0].dist(w[1])).sum()
}

pub fn point_along(pts: &[Pt], t: f64) -> (Pt, Pt) {
    let total = polyline_len(pts);
    let mut target = total * t;
    for w in pts.windows(2) {
        let l = w[0].dist(w[1]);
        if target <= l + 1e-9 {
            let k = if l > 0.0 { (target / l).clamp(0.0, 1.0) } else { 0.0 };
            return (w[0].lerp(w[1], k), (w[1] - w[0]).norm());
        }
        target -= l;
    }
    let n = pts.len();
    match n {
        0 => (Pt::default(), Pt::new(1.0, 0.0)),
        1 => (pts[0], Pt::new(1.0, 0.0)),
        _ => (pts[n - 1], (pts[n - 1] - pts[n - 2]).norm()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outline {
    Rect,
    Ellipse,
    Diamond,
}

pub fn clip(r: &Rect, outline: Outline, toward: Pt) -> Pt {
    let c = r.center();
    let d = toward - c;
    if d.len() < 1e-9 {
        return c;
    }
    let (hw, hh) = (r.w / 2.0, r.h / 2.0);
    let k = match outline {
        Outline::Rect => {
            let kx = if d.x.abs() > 1e-9 { hw / d.x.abs() } else { f64::MAX };
            let ky = if d.y.abs() > 1e-9 { hh / d.y.abs() } else { f64::MAX };
            kx.min(ky)
        }
        Outline::Ellipse => 1.0 / ((d.x / hw).powi(2) + (d.y / hh).powi(2)).sqrt(),
        Outline::Diamond => 1.0 / (d.x.abs() / hw + d.y.abs() / hh),
    };
    c + d * k
}
