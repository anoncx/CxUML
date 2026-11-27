use super::metrics::{text_width, Font};
use super::look::Palette;
use super::nodes::Placed;
use super::path::PathData;
use super::router::{avoid, crosses, segment_hits};
use super::scene::{Align, EdgeHit, Painter, Stroke};
use crate::color::Color;
use crate::geom::{clip, point_along, Pt, Rect};
use crate::model::er::Cardinality;
use crate::model::{Aggregation, Element, End, Kind, LineStyle, Navigability, View};
use std::collections::{HashMap, HashSet};

const SELF_LOOP: f64 = 30.0;
const MESSAGE_GAP: f64 = 30.0;
const PORT_GAP: f64 = 24.0;
const NUDGE: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Deco {
    None,
    Open,
    Hollow,
    Filled,
    HollowDiamond,
    FilledDiamond,
    Cross,
    Crow(Cardinality),
}

fn overlap(a0: f64, a1: f64, b0: f64, b1: f64) -> Option<f64> {
    let (lo, hi) = (a0.max(b0), a1.min(b1));
    (hi - lo > 10.0).then_some((lo + hi) / 2.0)
}

fn attach(r: &Rect, toward: Pt) -> Pt {
    if toward.x >= r.x && toward.x <= r.right() {
        Pt::new(toward.x, if toward.y < r.center().y { r.y } else { r.bottom() })
    } else if toward.y >= r.y && toward.y <= r.bottom() {
        Pt::new(if toward.x < r.center().x { r.x } else { r.right() }, toward.y)
    } else {
        clip(r, crate::geom::Outline::Rect, toward)
    }
}

fn orthogonal(a: &Rect, b: &Rect) -> Vec<Pt> {
    if let Some(x) = overlap(a.x, a.right(), b.x, b.right()) {
        if b.y > a.bottom() {
            return vec![Pt::new(x, a.bottom()), Pt::new(x, b.y)];
        }
        if a.y > b.bottom() {
            return vec![Pt::new(x, a.y), Pt::new(x, b.bottom())];
        }
    }
    if let Some(y) = overlap(a.y, a.bottom(), b.y, b.bottom()) {
        if b.x > a.right() {
            return vec![Pt::new(a.right(), y), Pt::new(b.x, y)];
        }
        if a.x > b.right() {
            return vec![Pt::new(a.x, y), Pt::new(b.right(), y)];
        }
    }
    let (ca, cb) = (a.center(), b.center());
    let gap_x = (b.x - a.right()).max(a.x - b.right());
    let gap_y = (b.y - a.bottom()).max(a.y - b.bottom());
    if gap_y >= gap_x {
        let down = cb.y > ca.y;
        let s = Pt::new(ca.x, if down { a.bottom() } else { a.y });
        let e = Pt::new(cb.x, if down { b.y } else { b.bottom() });
        let my = (s.y + e.y) / 2.0;
        vec![s, Pt::new(s.x, my), Pt::new(e.x, my), e]
    } else {
        let right = cb.x > ca.x;
        let s = Pt::new(if right { a.right() } else { a.x }, ca.y);
        let e = Pt::new(if right { b.x } else { b.right() }, cb.y);
        let mx = (s.x + e.x) / 2.0;
        vec![s, Pt::new(mx, s.y), Pt::new(mx, e.y), e]
    }
}

pub struct Line {
    pub points: Vec<Pt>,
    pub source: Rect,
    pub target: Rect,
    pub auto: bool,
    pub trunk: bool,
    pub pinned: [bool; 2],
}

fn side(r: &Rect, p: Pt) -> Option<u8> {
    [r.bottom() - p.y, p.y - r.y, r.right() - p.x, p.x - r.x].iter().position(|d| d.abs() < 0.5).map(|i| i as u8)
}

fn along(p: Pt, s: u8) -> f64 {
    if s < 2 {
        p.x
    } else {
        p.y
    }
}

fn end_at(l: &Line, start: bool, s: u8) -> f64 {
    along(if start { l.points[0] } else { l.points[l.points.len() - 1] }, s)
}

pub fn spread(lines: &mut [Line]) {
    let mut sides: HashMap<(u64, u64, u8), Vec<(usize, bool)>> = HashMap::new();
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.auto) {
        let n = l.points.len();
        for (start, p, r) in [(true, l.points[0], l.source), (false, l.points[n - 1], l.target)] {
            if let Some(s) = side(&r, p).filter(|_| !l.pinned[usize::from(!start)]) {
                sides.entry((r.x.to_bits(), r.y.to_bits(), s)).or_default().push((i, start));
            }
        }
    }
    let mut moved: HashSet<usize> = HashSet::new();
    for ((_, _, s), mut ends) in sides {
        ends.sort_by(|a, b| end_at(&lines[a.0], a.1, s).total_cmp(&end_at(&lines[b.0], b.1, s)));
        let mut clusters: Vec<Vec<(usize, bool)>> = Vec::new();
        for e in ends {
            let here = end_at(&lines[e.0], e.1, s);
            match clusters.last_mut() {
                Some(c) if here - c.last().map_or(f64::MIN, |l| end_at(&lines[l.0], l.1, s)) < PORT_GAP => c.push(e),
                _ => clusters.push(vec![e]),
            }
        }
        for mut cluster in clusters.into_iter().filter(|c| c.len() > 1) {
            let center = cluster.iter().map(|e| end_at(&lines[e.0], e.1, s)).sum::<f64>() / cluster.len() as f64;
            cluster.sort_by(|a, b| end_at(&lines[a.0], !a.1, s).total_cmp(&end_at(&lines[b.0], !b.1, s)));
            let mid = (cluster.len() - 1) as f64 / 2.0;
            for (j, &(i, start)) in cluster.iter().enumerate() {
                let l = &mut lines[i];
                let n = l.points.len();
                let (r, other) = if start { (l.source, l.target) } else { (l.target, l.source) };
                let range = |r: Rect| if s < 2 { (r.x, r.right()) } else { (r.y, r.bottom()) };
                let (lo, hi) = range(r);
                let inset = ((hi - lo) / 4.0).min(8.0);
                let (a, b) = if start { (0, 1) } else { (n - 1, n - 2) };
                let d = (center + (j as f64 - mid) * PORT_GAP).clamp(lo + inset, hi - inset) - along(l.points[a], s);
                if n == 2 {
                    let (olo, ohi) = range(other);
                    let far = along(l.points[b], s) + d;
                    if far < olo + inset || far > ohi - inset || !moved.insert(i) {
                        continue;
                    }
                }
                for k in [a, b] {
                    if s < 2 {
                        l.points[k].x += d;
                    } else {
                        l.points[k].y += d;
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Segment {
    line: usize,
    index: usize,
    lo: f64,
    hi: f64,
    fixed: bool,
}

pub fn nudge(lines: &mut [Line], obstacles: &[Rect]) {
    let mut tracks: HashMap<(bool, i64), Vec<Segment>> = HashMap::new();
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.auto) {
        let n = l.points.len();
        for k in 0..n.saturating_sub(1) {
            let (a, b) = (l.points[k], l.points[k + 1]);
            let flat = (a.y - b.y).abs() < 0.5;
            let (at, lo, hi) = if flat { (a.y, a.x.min(b.x), a.x.max(b.x)) } else { (a.x, a.y.min(b.y), a.y.max(b.y)) };
            tracks.entry((flat, at.round() as i64)).or_default().push(Segment { line: i, index: k, lo, hi, fixed: k == 0 || k + 2 >= n });
        }
    }
    for ((flat, _), mut segs) in tracks {
        segs.sort_by(|a, b| a.lo.total_cmp(&b.lo));
        let mut clusters: Vec<(f64, Vec<Segment>)> = Vec::new();
        for s in segs {
            match clusters.last_mut() {
                Some((end, c)) if s.lo < *end - 1.0 => {
                    *end = end.max(s.hi);
                    c.push(s);
                }
                _ => clusters.push((s.hi, vec![s])),
            }
        }
        for (_, cluster) in clusters {
            let lead = &lines[cluster[0].line];
            let shared = cluster.iter().all(|s| lines[s.line].trunk && lines[s.line].target == lead.target);
            let alone = cluster.iter().all(|s| s.line == cluster[0].line);
            let movable: Vec<Segment> = cluster.iter().filter(|s| !s.fixed).copied().collect();
            if shared || alone || movable.is_empty() {
                continue;
            }
            let anchored = movable.len() < cluster.len();
            let mid = (movable.len() - 1) as f64 / 2.0;
            for (j, s) in movable.iter().enumerate() {
                let d = if anchored {
                    NUDGE * (j / 2 + 1) as f64 * if j % 2 == 0 { 1.0 } else { -1.0 }
                } else {
                    (j as f64 - mid) * NUDGE
                };
                let (i, k) = (s.line, s.index);
                let l = &lines[i];
                let mut moved = l.points[k - 1..=k + 2].to_vec();
                for p in &mut moved[1..=2] {
                    if flat {
                        p.y += d;
                    } else {
                        p.x += d;
                    }
                }
                let blocked = moved.windows(2).any(|w| {
                    obstacles.iter().any(|r| *r != l.source && *r != l.target && segment_hits(w[0], w[1], &r.inflate(-1.0)))
                });
                if !blocked {
                    lines[i].points[k..=k + 1].copy_from_slice(&moved[1..=2]);
                }
            }
        }
    }
}

pub fn route(kind: Kind, src: &Placed, tgt: &Placed, same: bool, waypoints: &[Pt], line: LineStyle, obstacles: &[Rect]) -> Vec<Pt> {
    if kind.is_message() || (src.lifeline && tgt.lifeline) {
        let y = waypoints.first().map(|p| p.y).unwrap_or(src.anchor.bottom() + MESSAGE_GAP);
        let (x0, x1) = (src.anchor.center().x, tgt.anchor.center().x);
        return if same {
            vec![Pt::new(x0, y), Pt::new(x0 + 40.0, y), Pt::new(x0 + 40.0, y + 20.0), Pt::new(x0, y + 20.0)]
        } else {
            vec![Pt::new(x0, y), Pt::new(x1, y)]
        };
    }
    let (a, b) = (&src.anchor, &tgt.anchor);
    if waypoints.is_empty() {
        if same && kind == Kind::Relationship {
            let (x, y) = (a.right() - SELF_LOOP, (a.y + SELF_LOOP).min(a.center().y));
            return vec![
                Pt::new(x, a.y),
                Pt::new(x, a.y - SELF_LOOP),
                Pt::new(a.right() + SELF_LOOP, a.y - SELF_LOOP),
                Pt::new(a.right() + SELF_LOOP, y),
                Pt::new(a.right(), y),
            ];
        }
        if same {
            let c = a.center();
            let x = a.right() + SELF_LOOP;
            return vec![
                Pt::new(a.right(), c.y - 15.0),
                Pt::new(x, c.y - 15.0),
                Pt::new(x, c.y + 15.0),
                Pt::new(a.right(), c.y + 15.0),
            ];
        }
        let simple = match line {
            LineStyle::Rectilinear | LineStyle::Rounded => orthogonal(a, b),
            _ => vec![clip(a, src.outline, b.center()), clip(b, tgt.outline, a.center())],
        };
        if !crosses(&simple, obstacles) && !crosses(&simple, &[*a, *b]) {
            return simple;
        }
        return avoid(a, b, obstacles).unwrap_or(simple);
    }
    let (first, last) = (waypoints[0], waypoints[waypoints.len() - 1]);
    let (s, e) = match line {
        LineStyle::Rectilinear | LineStyle::Rounded => (attach(a, first), attach(b, last)),
        _ => (clip(a, src.outline, first), clip(b, tgt.outline, last)),
    };
    let mut pts = Vec::with_capacity(waypoints.len() + 2);
    pts.push(s);
    pts.extend_from_slice(waypoints);
    pts.push(e);
    pts
}

fn end_deco(end: &End) -> Deco {
    match end.aggregation {
        Aggregation::Composite => Deco::FilledDiamond,
        Aggregation::Shared => Deco::HollowDiamond,
        Aggregation::None => match end.navigable {
            Navigability::Navigable => Deco::Open,
            Navigability::NonNavigable => Deco::Cross,
            Navigability::Unspecified => Deco::None,
        },
    }
}

fn er_deco(end: &End) -> Deco {
    Deco::Crow(Cardinality::parse(&end.multiplicity))
}

fn style_of(e: &Element) -> (bool, Deco, Deco) {
    use Kind::*;
    match e.kind {
        Association | Link | CommunicationPath => (false, end_deco(&e.ends[0]), end_deco(&e.ends[1])),
        Relationship => (!e.identifying, er_deco(&e.ends[0]), er_deco(&e.ends[1])),
        Generalization => (false, Deco::None, Deco::Hollow),
        InterfaceRealization | Realization => (true, Deco::None, Deco::Hollow),
        Dependency | Include | Extend | MessageReply | MessageCreate => (true, Deco::None, Deco::Open),
        NoteLink => (true, Deco::None, Deco::None),
        MessageSync => (false, Deco::None, Deco::Filled),
        _ => (false, Deco::None, Deco::Open),
    }
}

fn implied_stereotype(e: &Element) -> &str {
    if !e.stereotype.is_empty() {
        return &e.stereotype;
    }
    match e.kind {
        Kind::Include => "include",
        Kind::Extend => "extend",
        Kind::MessageCreate => "create",
        _ => "",
    }
}

fn bar(p: &mut Painter, at: Pt, side: Pt, stroke: Stroke) {
    p.line(at + side * 6.0, at - side * 6.0, stroke);
}

fn circle(p: &mut Painter, at: Pt, stroke: Stroke, hollow: Color) {
    p.path(PathData::ellipse(&Rect::new(at.x - 4.0, at.y - 4.0, 8.0, 8.0)), Some(hollow), Some(stroke));
}

fn crow(p: &mut Painter, tip: Pt, back: Pt, side: Pt, stroke: Stroke) {
    let root = tip + back * 12.0;
    let mut d = PathData::default();
    d.move_to(tip + side * 7.0).line_to(root).line_to(tip - side * 7.0).move_to(tip).line_to(root);
    p.path(d, None, Some(stroke));
}

fn decorate(p: &mut Painter, deco: Deco, tip: Pt, dir: Pt, stroke: Stroke, hollow: Color) {
    let color = stroke.color;
    let back = dir * -1.0;
    let side = dir.perp();
    match deco {
        Deco::None => {}
        Deco::Open => p.path(
            PathData::polyline(&[tip + back * 12.0 + side * 6.0, tip, tip + back * 12.0 - side * 6.0]),
            None,
            Some(stroke),
        ),
        Deco::Hollow | Deco::Filled => p.path(
            PathData::polygon(&[tip, tip + back * 14.0 + side * 7.0, tip + back * 14.0 - side * 7.0]),
            Some(if deco == Deco::Filled { color } else { hollow }),
            Some(stroke),
        ),
        Deco::HollowDiamond | Deco::FilledDiamond => p.path(
            PathData::polygon(&[tip, tip + back * 9.0 + side * 5.0, tip + back * 18.0, tip + back * 9.0 - side * 5.0]),
            Some(if deco == Deco::FilledDiamond { color } else { hollow }),
            Some(stroke),
        ),
        Deco::Cross => {
            let c = tip + back * 12.0;
            let (u, v) = ((back + side) * 4.0, (back - side) * 4.0);
            let mut d = PathData::default();
            d.move_to(c - u).line_to(c + u).move_to(c - v).line_to(c + v);
            p.path(d, None, Some(stroke));
        }
        Deco::Crow(er) => match er {
            Cardinality::One => {
                bar(p, tip + back * 8.0, side, stroke);
                bar(p, tip + back * 13.0, side, stroke);
            }
            Cardinality::ZeroOne => {
                bar(p, tip + back * 8.0, side, stroke);
                circle(p, tip + back * 17.0, stroke, hollow);
            }
            Cardinality::OneMany => {
                crow(p, tip, back, side, stroke);
                bar(p, tip + back * 16.0, side, stroke);
            }
            Cardinality::ZeroMany => {
                crow(p, tip, back, side, stroke);
                circle(p, tip + back * 18.0, stroke, hollow);
            }
        },
    }
}

fn label_box(center: Pt, text: &str, font: Font) -> Rect {
    let w = text_width(text, font) + 2.0;
    let h = font.line();
    Rect::new(center.x - w / 2.0, center.y - h / 2.0, w, h)
}

fn upward(n: Pt) -> Pt {
    if n.y.abs() < 0.2 {
        if n.x >= 0.0 {
            n
        } else {
            n * -1.0
        }
    } else if n.y < 0.0 {
        n
    } else {
        n * -1.0
    }
}

fn end_labels(p: &mut Painter, end: &End, tip: Pt, away: Pt, font: Font, color: Color, show_visibility: bool) {
    let side = upward(away.perp());
    let base = tip + away * 18.0;
    let place = |text: &str, sign: f64| {
        let w = text_width(text, font);
        let reach = side.x.abs() * (w / 2.0 + 4.0) + side.y.abs() * (font.line() / 2.0 + 2.0);
        let along = away * (away.x.abs() * w / 2.0);
        label_box(base + along + side * (sign * reach), text, font)
    };
    if !end.name.is_empty() {
        let text = if show_visibility { format!("{}{}", end.visibility.symbol(), end.name) } else { end.name.clone() };
        p.text(place(&text, 1.0), &text, font, color, Align::Center);
    }
    if !end.multiplicity.is_empty() {
        p.text(place(&end.multiplicity, -1.0), &end.multiplicity, font, color, Align::Center);
    }
}

pub fn paint(p: &mut Painter, e: &Element, v: &View, pts: &[Pt], line: LineStyle, pal: &Palette) -> EdgeHit {
    let style = &v.style;
    let color = pal.edge(style);
    let text = pal.text(style);
    let font = pal.font(style);
    let (dash, tail, head) = style_of(e);
    let path = match line {
        LineStyle::Rounded => PathData::rounded_polyline(pts, 8.0),
        LineStyle::Rectilinear if pal.modern => PathData::rounded_polyline(pts, 10.0),
        LineStyle::Curve => PathData::curve(pts),
        _ => PathData::polyline(pts),
    };
    let stroke = Stroke { color, width: if pal.modern { 1.25 } else { 1.0 }, dash };
    p.path(path, None, Some(stroke));
    let n = pts.len();
    if n >= 2 {
        let tip = Stroke { dash: false, ..stroke };
        decorate(p, tail, pts[0], (pts[0] - pts[1]).norm(), tip, pal.hollow);
        decorate(p, head, pts[n - 1], (pts[n - 1] - pts[n - 2]).norm(), tip, pal.hollow);
    }
    let (mid, dir) = point_along(pts, 0.5);
    let mut lines: Vec<String> = Vec::new();
    let stereo = implied_stereotype(e);
    if !stereo.is_empty() {
        lines.push(format!("«{stereo}»"));
    }
    if !e.name.is_empty() {
        lines.push(e.name.clone());
    }
    let line_h = font.line();
    let widths: Vec<f64> = lines.iter().map(|l| text_width(l, font)).collect();
    let block = Pt::new(widths.iter().copied().fold(0.0, f64::max), line_h * lines.len() as f64);
    let origin = if dir.x.abs() >= dir.y.abs() {
        Pt::new(mid.x - block.x / 2.0, mid.y - block.y - 3.0)
    } else {
        Pt::new(mid.x + 7.0, mid.y - block.y / 2.0)
    };
    let center_x = origin.x + block.x / 2.0;
    let left = dir.x.abs() < dir.y.abs();
    for (i, (l, w)) in lines.iter().zip(&widths).enumerate() {
        let cx = if left { origin.x + w / 2.0 } else { center_x };
        let b = label_box(Pt::new(cx, origin.y + line_h * (i as f64 + 0.5)), l, font);
        p.text(b, l, font, text, Align::Center);
    }
    let label = if lines.is_empty() {
        Rect::new(mid.x - 20.0, mid.y - line_h, 40.0, line_h * 2.0)
    } else {
        Rect::new(origin.x, origin.y, block.x, block.y)
    };
    if matches!(e.kind, Kind::Association | Kind::Link | Kind::CommunicationPath) && n >= 2 {
        end_labels(p, &e.ends[0], pts[0], (pts[1] - pts[0]).norm(), font, if pal.modern { pal.muted } else { text }, style.show_visibility);
        end_labels(p, &e.ends[1], pts[n - 1], (pts[n - 2] - pts[n - 1]).norm(), font, if pal.modern { pal.muted } else { text }, style.show_visibility);
    }
    EdgeHit { view: v.id.clone(), points: pts.to_vec(), label }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slight_overlap_never_runs_through_either_box() {
        let a = Rect::new(60.0, 60.0, 262.0, 71.0);
        let b = Rect::new(316.0, 211.0, 150.0, 70.0);
        let pts = orthogonal(&a, &b);
        assert!(!crosses(&pts, &[a, b]));
        assert_eq!(pts.first().map(|p| p.y), Some(a.bottom()));
        assert_eq!(pts.last().map(|p| p.y), Some(b.y));
    }

    #[test]
    fn overlapping_lines_are_nudged_apart() {
        let line = |xs: [f64; 2]| Line {
            points: vec![Pt::new(xs[0], 0.0), Pt::new(xs[0], 100.0), Pt::new(xs[1], 100.0), Pt::new(xs[1], 200.0)],
            source: Rect::new(xs[0] - 10.0, -20.0, 20.0, 20.0),
            target: Rect::new(xs[1] - 10.0, 200.0, 20.0, 20.0),
            auto: true,
            trunk: false,
            pinned: [false; 2],
        };
        let mut lines = vec![line([0.0, 300.0]), line([100.0, 400.0])];
        nudge(&mut lines, &[]);
        assert!((lines[0].points[1].y - lines[1].points[1].y).abs() >= NUDGE);
    }

    #[test]
    fn lines_sharing_a_port_are_spread_but_trunks_merge() {
        let a = Rect::new(0.0, 0.0, 200.0, 60.0);
        let b = Rect::new(-200.0, 200.0, 120.0, 60.0);
        let c = Rect::new(280.0, 200.0, 120.0, 60.0);
        let line = |t: Rect, trunk: bool| Line { points: orthogonal(&a, &t), source: a, target: t, auto: true, trunk, pinned: [false, trunk] };
        let mut lines = vec![line(b, false), line(c, false)];
        spread(&mut lines);
        assert!(lines[0].points[0].x < lines[1].points[0].x);
        let mut trunk = vec![
            Line { points: orthogonal(&b, &a), source: b, target: a, auto: true, trunk: true, pinned: [false, true] },
            Line { points: orthogonal(&c, &a), source: c, target: a, auto: true, trunk: true, pinned: [false, true] },
        ];
        spread(&mut trunk);
        assert_eq!(trunk[0].points.last(), trunk[1].points.last());
    }
}
