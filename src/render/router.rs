use crate::geom::{Pt, Rect};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{Hash, Hasher};
use std::ops::Range;

const MARGIN: f64 = 24.0;
const BEND: f64 = 60.0;
const REACH: f64 = 240.0;
const CACHE_LIMIT: usize = 4096;
const DIRS: [Pt; 4] = [Pt::new(1.0, 0.0), Pt::new(-1.0, 0.0), Pt::new(0.0, 1.0), Pt::new(0.0, -1.0)];

pub fn segment_hits(a: Pt, b: Pt, r: &Rect) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-d.x, a.x - r.x), (d.x, r.right() - a.x), (-d.y, a.y - r.y), (d.y, r.bottom() - a.y)] {
        if p.abs() < 1e-12 {
            if q <= 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 >= t1 {
                return false;
            }
        }
    }
    t1 - t0 > 1e-9
}

pub fn crosses(points: &[Pt], obstacles: &[Rect]) -> bool {
    points.windows(2).any(|w| obstacles.iter().any(|r| segment_hits(w[0], w[1], &r.inflate(-1.0))))
}

fn ports(r: &Rect) -> [(Pt, usize); 4] {
    let c = r.center();
    [(Pt::new(r.right(), c.y), 0), (Pt::new(r.x, c.y), 1), (Pt::new(c.x, r.bottom()), 2), (Pt::new(c.x, r.y), 3)]
}


#[derive(Clone, Copy, PartialEq)]
struct State {
    cost: f64,
    g: f64,
    node: usize,
    dir: usize,
}

impl Eq for State {}

impl Ord for State {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost.total_cmp(&self.cost)
    }
}

impl PartialOrd for State {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

fn simplify(pts: Vec<Pt>) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_some_and(|l| l.dist(p) < 0.5) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let straight = ((a.x - b.x).abs() < 0.5 && (b.x - p.x).abs() < 0.5) || ((a.y - b.y).abs() < 0.5 && (b.y - p.y).abs() < 0.5);
            if straight {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

fn span(values: &[f64], lo: f64, hi: f64) -> Range<usize> {
    values.partition_point(|v| *v <= lo)..values.partition_point(|v| *v < hi)
}

struct Grid {
    xs: Vec<f64>,
    ys: Vec<f64>,
    free: Vec<bool>,
    right: Vec<bool>,
    down: Vec<bool>,
}

impl Grid {
    fn new(mut xs: Vec<f64>, mut ys: Vec<f64>, window: Rect, blocked: &[Rect]) -> Self {
        for (v, lo, hi) in [(&mut xs, window.x, window.right()), (&mut ys, window.y, window.bottom())] {
            v.retain(|x| (lo..=hi).contains(x));
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        }
        let (nx, ny) = (xs.len(), ys.len());
        let (mut free, mut right, mut down) = (vec![true; nx * ny], vec![true; nx * ny], vec![true; nx * ny]);
        for r in blocked {
            let (cx, cy) = (span(&xs, r.x, r.right()), span(&ys, r.y, r.bottom()));
            let ex = cx.start.saturating_sub(1)..cx.end.min(nx.saturating_sub(1));
            let ey = cy.start.saturating_sub(1)..cy.end.min(ny.saturating_sub(1));
            for iy in cy {
                cx.clone().for_each(|ix| free[iy * nx + ix] = false);
                ex.clone().for_each(|ix| right[iy * nx + ix] = false);
            }
            for iy in ey {
                cx.clone().for_each(|ix| down[iy * nx + ix] = false);
            }
        }
        Self { xs, ys, free, right, down }
    }

    fn at(&self, i: usize) -> Pt {
        let nx = self.xs.len();
        Pt::new(self.xs[i % nx], self.ys[i / nx])
    }

    fn index(&self, p: Pt) -> Option<usize> {
        let ix = self.xs.partition_point(|x| *x < p.x - 0.5);
        let iy = self.ys.partition_point(|y| *y < p.y - 0.5);
        let near = (self.xs.get(ix)? - p.x).abs() < 0.5 && (self.ys.get(iy)? - p.y).abs() < 0.5;
        near.then_some(iy * self.xs.len() + ix)
    }

    fn step(&self, node: usize, dir: usize) -> Option<usize> {
        let (nx, ny) = (self.xs.len(), self.ys.len());
        let (ix, iy) = (node % nx, node / nx);
        let next = match dir {
            0 => (ix + 1 < nx && self.right[node]).then(|| node + 1),
            1 => (ix > 0 && self.right[node - 1]).then(|| node - 1),
            2 => (iy + 1 < ny && self.down[node]).then(|| node + nx),
            _ => (iy > 0 && self.down[node - nx]).then(|| node - nx),
        }?;
        self.free[next].then_some(next)
    }
}

fn search(a: &Rect, b: &Rect, obstacles: &[Rect], window: Rect) -> Option<Vec<Pt>> {
    let blocked: Vec<Rect> = obstacles.iter().chain([a, b]).map(|r| r.inflate(MARGIN - 1.0)).collect();
    let starts = ports(a).map(|(p, d)| (p, p + DIRS[d] * MARGIN, d));
    let ends = ports(b).map(|(p, d)| (p, p + DIRS[d] * MARGIN, d));
    let (mut xs, mut ys) = (vec![window.x, window.right()], vec![window.y, window.bottom()]);
    for r in obstacles.iter().chain([a, b]) {
        let o = r.inflate(MARGIN);
        xs.extend([o.x, o.right()]);
        ys.extend([o.y, o.bottom()]);
    }
    for (_, q, _) in starts.iter().chain(ends.iter()) {
        xs.push(q.x);
        ys.push(q.y);
    }
    xs.push((a.center().x + b.center().x) / 2.0);
    ys.push((a.center().y + b.center().y) / 2.0);
    let grid = Grid::new(xs, ys, window, &blocked);
    let goal: Vec<(usize, usize, Pt)> = ends.iter().filter_map(|(p, q, d)| Some((grid.index(*q)?, *d, *p))).collect();
    let marks: Vec<Pt> = goal.iter().map(|g| grid.at(g.0)).collect();
    let h = |n: usize| {
        let p = grid.at(n);
        marks.iter().map(|q| (p.x - q.x).abs() + (p.y - q.y).abs()).fold(f64::INFINITY, f64::min)
    };
    let mut best = vec![f64::INFINITY; grid.free.len() * 4];
    let mut prev: Vec<Option<(usize, usize)>> = vec![None; grid.free.len() * 4];
    let mut heap = BinaryHeap::new();
    for (p, q, d) in starts {
        let Some(n) = grid.index(q).filter(|&n| grid.free[n]) else { continue };
        let g = p.dist(q);
        if g < best[n * 4 + d] {
            best[n * 4 + d] = g;
            heap.push(State { cost: g + h(n), g, node: n, dir: d });
        }
    }
    let mut done: Option<(usize, usize, Pt, f64)> = None;
    while let Some(State { cost, g, node, dir }) = heap.pop() {
        if g > best[node * 4 + dir] {
            continue;
        }
        if done.is_some_and(|d| cost >= d.3) {
            break;
        }
        for &(gn, gd, gp) in &goal {
            if gn == node {
                let total = g + grid.at(node).dist(gp) + if dir == gd ^ 1 { 0.0 } else { BEND };
                if done.is_none_or(|d| total < d.3) {
                    done = Some((node, dir, gp, total));
                }
            }
        }
        for d in (0..4).filter(|&d| d != dir ^ 1) {
            let Some(next) = grid.step(node, d) else { continue };
            let c = g + grid.at(node).dist(grid.at(next)) + if d == dir { 0.0 } else { BEND };
            if c < best[next * 4 + d] {
                best[next * 4 + d] = c;
                prev[next * 4 + d] = Some((node, dir));
                heap.push(State { cost: c + h(next), g: c, node: next, dir: d });
            }
        }
    }
    let (node, dir, end, _) = done?;
    let mut rev = vec![end, grid.at(node)];
    let mut cur = (node, dir);
    while let Some(p) = prev[cur.0 * 4 + cur.1] {
        rev.push(grid.at(p.0));
        cur = p;
    }
    let first = grid.at(cur.0);
    let start = starts.iter().find(|(_, q, d)| q.dist(first) < 0.5 && *d == cur.1).map(|(p, _, _)| *p)?;
    rev.push(start);
    rev.reverse();
    Some(simplify(rev))
}

thread_local! {
    static ROUTES: RefCell<HashMap<u64, Option<Vec<Pt>>>> = RefCell::new(HashMap::new());
}

fn key(a: &Rect, b: &Rect, obstacles: &[Rect]) -> u64 {
    let hash = |r: &Rect, salt: u8| {
        let mut h = DefaultHasher::new();
        salt.hash(&mut h);
        [r.x, r.y, r.w, r.h].map(f64::to_bits).hash(&mut h);
        h.finish()
    };
    obstacles.iter().fold(hash(a, 1) ^ hash(b, 2).rotate_left(1), |k, r| k.wrapping_add(hash(r, 0)))
}

fn remember(key: u64, find: impl FnOnce() -> Option<Vec<Pt>>) -> Option<Vec<Pt>> {
    if let Some(hit) = ROUTES.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let found = find();
    ROUTES.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHE_LIMIT {
            c.clear();
        }
        c.insert(key, found.clone());
    });
    found
}

pub fn avoid(a: &Rect, b: &Rect, obstacles: &[Rect]) -> Option<Vec<Pt>> {
    let reach = a.union(b).inflate(REACH);
    let near: Vec<Rect> = obstacles.iter().filter(|r| r.intersects(&reach)).copied().collect();
    if let Some(found) = remember(key(a, b, &near), || search(a, b, &near, reach)) {
        return Some(found);
    }
    if near.len() == obstacles.len() {
        return None;
    }
    let all = obstacles.iter().fold(a.union(b), |u, r| u.union(r)).inflate(2.0 * MARGIN);
    remember(key(a, b, obstacles), || search(a, b, obstacles, all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_around_a_blocking_class() {
        let a = Rect::new(0.0, 0.0, 100.0, 50.0);
        let b = Rect::new(0.0, 300.0, 100.0, 50.0);
        let wall = Rect::new(-20.0, 120.0, 140.0, 80.0);
        let pts = avoid(&a, &b, &[wall]).expect("route");
        assert!(!crosses(&pts, &[wall]));
        assert!(pts.windows(2).all(|w| (w[0].x - w[1].x).abs() < 0.5 || (w[0].y - w[1].y).abs() < 0.5));
    }

    #[test]
    fn detects_crossings() {
        let r = Rect::new(10.0, 10.0, 20.0, 20.0);
        assert!(segment_hits(Pt::new(0.0, 20.0), Pt::new(40.0, 20.0), &r));
        assert!(!segment_hits(Pt::new(0.0, 0.0), Pt::new(40.0, 0.0), &r));
    }
}
