use super::metrics::{baseline, text_width, Font};
use super::path::PathData;
use crate::color::Color;
use crate::geom::{Pt, Rect};
use crate::model::{Id, MemberKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f64,
    pub dash: bool,
}

impl Stroke {
    pub const fn solid(color: Color) -> Self {
        Self { color, width: 1.0, dash: false }
    }

    pub const fn dashed(color: Color) -> Self {
        Self { color, width: 1.0, dash: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Rect { rect: Rect, radius: f64, fill: Option<Color>, stroke: Option<Stroke> },
    Path { path: PathData, fill: Option<Color>, stroke: Option<Stroke> },
    Text { rect: Rect, text: String, font: Font, color: Color, align: Align },
}

impl Prim {
    pub fn bounds(&self) -> Rect {
        match self {
            Prim::Rect { rect, .. } => *rect,
            Prim::Text { rect, text, font, align, .. } => text_box(*rect, text, *font, *align),
            Prim::Path { path, .. } => path.bounds(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowHit {
    pub rect: Rect,
    pub kind: MemberKind,
    pub index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeHit {
    pub view: Id,
    pub rect: Rect,
    pub label: Rect,
    pub rows: Vec<RowHit>,
    pub font: Font,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EdgeHit {
    pub view: Id,
    pub points: Vec<Pt>,
    pub label: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub bounds: Rect,
    pub edge: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub prims: Vec<Prim>,
    pub spans: Vec<Span>,
    pub nodes: Vec<NodeHit>,
    pub edges: Vec<EdgeHit>,
    pub bounds: Rect,
}

pub fn text_box(rect: Rect, text: &str, font: Font, align: Align) -> Rect {
    let w = text_width(text, font);
    let x = match align {
        Align::Left => rect.x,
        Align::Center => rect.x + (rect.w - w) / 2.0,
    };
    Rect::new(x, rect.y, w, rect.h)
}

#[derive(Default)]
pub struct Painter {
    pub prims: Vec<Prim>,
}

impl Painter {
    pub fn rect(&mut self, rect: Rect, fill: Option<Color>, stroke: Option<Stroke>) {
        self.prims.push(Prim::Rect { rect, radius: 0.0, fill, stroke });
    }

    pub fn round_rect(&mut self, rect: Rect, radius: f64, fill: Option<Color>, stroke: Option<Stroke>) {
        self.prims.push(Prim::Rect { rect, radius, fill, stroke });
    }

    pub fn path(&mut self, path: PathData, fill: Option<Color>, stroke: Option<Stroke>) {
        if !path.0.is_empty() {
            self.prims.push(Prim::Path { path, fill, stroke });
        }
    }

    pub fn line(&mut self, a: Pt, b: Pt, stroke: Stroke) {
        self.path(PathData::polyline(&[a, b]), None, Some(stroke));
    }

    pub fn text(&mut self, rect: Rect, text: &str, font: Font, color: Color, align: Align) {
        if text.is_empty() {
            return;
        }
        self.prims.push(Prim::Text { rect, text: text.to_string(), font, color, align });
    }

    pub fn underlined(&mut self, rect: Rect, text: &str, font: Font, color: Color, align: Align) {
        if text.is_empty() {
            return;
        }
        let ink = text_box(rect, text, font, align);
        let (x, w) = (ink.x.max(rect.x), ink.w.min(rect.w.max(0.0)));
        let y = (baseline(rect.y, rect.h, font) + 1.5).round();
        self.text(rect, text, font, color, align);
        self.line(Pt::new(x, y), Pt::new(x + w, y), Stroke::solid(color));
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.bounds_from(0)
    }

    pub fn bounds_from(&self, start: usize) -> Option<Rect> {
        self.prims[start..].iter().map(Prim::bounds).reduce(|a, b| a.union(&b))
    }
}
