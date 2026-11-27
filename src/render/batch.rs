use super::metrics::Font;
use super::path::{Op, PathData};
use super::scene::{text_box, Prim, Scene, Stroke};
use crate::color::Color;
use crate::geom::{Pt, Rect};
use std::collections::HashMap;

const EPS: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Fill { path: PathData, color: Color },
    Stroke { path: PathData, stroke: Stroke },
    Text { rect: Rect, text: String, font: Font, color: Color },
}

#[derive(Default)]
struct Layer {
    fills: Vec<(Color, PathData)>,
    strokes: Vec<(Stroke, PathData)>,
    texts: Vec<Item>,
}

fn bucket<K: PartialEq + Copy>(list: &mut Vec<(K, PathData)>, key: K) -> &mut PathData {
    let i = match list.iter().position(|(k, _)| *k == key) {
        Some(i) => i,
        None => {
            list.push((key, PathData::default()));
            list.len() - 1
        }
    };
    &mut list[i].1
}

fn outline(rect: &Rect, radius: f64) -> PathData {
    if radius > 0.0 {
        PathData::rounded(rect, radius)
    } else {
        PathData::polygon(&[
            Pt::new(rect.x, rect.y),
            Pt::new(rect.right(), rect.y),
            Pt::new(rect.right(), rect.bottom()),
            Pt::new(rect.x, rect.bottom()),
        ])
    }
}

impl Layer {
    fn add(&mut self, prim: &Prim) {
        match prim {
            Prim::Rect { rect, radius, fill, stroke } => self.shape(&outline(rect, *radius), *fill, *stroke),
            Prim::Path { path, fill, stroke } => self.shape(path, *fill, *stroke),
            Prim::Text { rect, text, font, color, align } => self.texts.push(Item::Text {
                rect: text_box(*rect, text, *font, *align),
                text: text.clone(),
                font: *font,
                color: *color,
            }),
        }
    }

    fn shape(&mut self, path: &PathData, fill: Option<Color>, stroke: Option<Stroke>) {
        if let Some(c) = fill {
            bucket(&mut self.fills, c).0.extend_from_slice(&path.0);
        }
        if let Some(s) = stroke {
            bucket(&mut self.strokes, s).0.extend_from_slice(&path.0);
        }
    }

    fn emit(self, out: &mut Vec<Item>, with_texts: bool) {
        out.extend(self.fills.into_iter().map(|(color, path)| Item::Fill { path, color }));
        out.extend(self.strokes.into_iter().map(|(stroke, path)| Item::Stroke {
            path: if stroke.dash { path.dashed(5.0, 3.0) } else { merge_collinear(&path) },
            stroke,
        }));
        if with_texts {
            out.extend(self.texts);
        }
    }
}

fn axis_segments(sub: &[Op]) -> Option<Vec<(Pt, Pt)>> {
    let mut segs = Vec::new();
    let (mut start, mut cur) = (Pt::default(), Pt::default());
    for op in sub {
        let next = match *op {
            Op::M(p) => {
                start = p;
                cur = p;
                continue;
            }
            Op::L(p) => p,
            Op::Z => start,
            Op::C(..) => return None,
        };
        let d = next - cur;
        if d.x.abs() > EPS && d.y.abs() > EPS {
            return None;
        }
        if d.len() > EPS {
            segs.push((cur, next));
        }
        cur = next;
    }
    Some(segs)
}

fn key(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

pub fn merge_collinear(path: &PathData) -> PathData {
    let mut lines: HashMap<(bool, i64), Vec<(f64, f64)>> = HashMap::new();
    let mut out = PathData::default();
    let mut subs: Vec<&[Op]> = Vec::new();
    let mut begin = 0;
    for (i, op) in path.0.iter().enumerate() {
        if matches!(op, Op::M(_)) && i > begin {
            subs.push(&path.0[begin..i]);
            begin = i;
        }
    }
    if begin < path.0.len() {
        subs.push(&path.0[begin..]);
    }
    for sub in subs {
        match axis_segments(sub) {
            Some(segs) => {
                for (a, b) in segs {
                    let vertical = (a.x - b.x).abs() <= EPS;
                    let (k, lo, hi) = if vertical { (a.x, a.y.min(b.y), a.y.max(b.y)) } else { (a.y, a.x.min(b.x), a.x.max(b.x)) };
                    lines.entry((vertical, key(k))).or_default().push((lo, hi));
                }
            }
            None => out.0.extend_from_slice(sub),
        }
    }
    let mut keys: Vec<(bool, i64)> = lines.keys().copied().collect();
    keys.sort_unstable();
    for k in keys {
        let mut spans = lines.remove(&k).unwrap_or_default();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::with_capacity(spans.len());
        for (lo, hi) in spans {
            match merged.last_mut() {
                Some(last) if lo <= last.1 + EPS => last.1 = last.1.max(hi),
                _ => merged.push((lo, hi)),
            }
        }
        let c = k.1 as f64 / 100.0;
        for (lo, hi) in merged {
            let (a, b) = if k.0 { (Pt::new(c, lo), Pt::new(c, hi)) } else { (Pt::new(lo, c), Pt::new(hi, c)) };
            out.move_to(a).line_to(b);
        }
    }
    out
}

pub fn batch(scene: &Scene) -> Vec<Item> {
    let nodes: Vec<_> = scene.spans.iter().filter(|s| !s.edge).collect();
    let mut level = vec![0usize; nodes.len()];
    for i in 0..nodes.len() {
        let below = (0..i).filter(|&j| nodes[j].bounds.intersects(&nodes[i].bounds)).map(|j| level[j] + 1).max();
        level[i] = below.unwrap_or(0);
    }
    let depth = level.iter().copied().max().map_or(0, |m| m + 1);
    let mut layers: Vec<Layer> = (0..depth).map(|_| Layer::default()).collect();
    for (span, l) in nodes.iter().zip(&level) {
        for prim in &scene.prims[span.start..span.end] {
            layers[*l].add(prim);
        }
    }
    let (mut lines, mut decos) = (Layer::default(), Layer::default());
    for span in scene.spans.iter().filter(|s| s.edge) {
        for (i, prim) in scene.prims[span.start..span.end].iter().enumerate() {
            if i == 0 {
                lines.add(prim);
            } else {
                decos.add(prim);
            }
        }
    }
    let mut out = Vec::new();
    for layer in layers {
        layer.emit(&mut out, true);
    }
    let edge_texts = std::mem::take(&mut decos.texts);
    lines.emit(&mut out, false);
    decos.emit(&mut out, false);
    out.extend(edge_texts);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_trunks_merge_into_one_line() {
        let mut p = PathData::polyline(&[Pt::new(0.0, 100.0), Pt::new(0.0, 50.0), Pt::new(200.0, 50.0), Pt::new(200.0, 0.0)]);
        p.add_polyline(&[Pt::new(400.0, 100.0), Pt::new(400.0, 50.0), Pt::new(200.0, 50.0), Pt::new(200.0, 0.0)]);
        let merged = merge_collinear(&p);
        let segments = merged.0.iter().filter(|op| matches!(op, Op::M(_))).count();
        assert_eq!(segments, 4);
    }

    #[test]
    fn rectangle_becomes_four_segments() {
        let merged = merge_collinear(&outline(&Rect::new(0.0, 0.0, 10.0, 10.0), 0.0));
        assert_eq!(merged.0.len(), 8);
    }
}
