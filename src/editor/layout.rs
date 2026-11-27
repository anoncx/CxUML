use super::Editor;
use crate::geom::Pt;
use crate::model::{Geom, Id, Kind};
use std::collections::HashMap;

const GAP_X: f64 = 50.0;
const GAP_Y: f64 = 80.0;

pub fn layered(ed: &Editor) -> Vec<(Id, Pt)> {
    let nodes: Vec<_> = ed
        .scene
        .nodes
        .iter()
        .filter(|n| ed.element_of(&n.view).is_some_and(|e| !e.kind.is_container()))
        .collect();
    let index: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.view.as_str(), i)).collect();
    let mut links: Vec<(usize, usize)> = Vec::new();
    for v in &ed.diagram().views {
        let Geom::Edge { source, target, .. } = &v.geom else { continue };
        let (Some(&s), Some(&t)) = (index.get(source.as_str()), index.get(target.as_str())) else { continue };
        if s == t {
            continue;
        }
        let upward = ed
            .project
            .element(&v.element)
            .is_some_and(|e| matches!(e.kind, Kind::Generalization | Kind::InterfaceRealization | Kind::Realization));
        links.push(if upward { (t, s) } else { (s, t) });
    }
    let n = nodes.len();
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for &(a, b) in &links {
            if rank[b] < rank[a] + 1 && rank[a] + 1 < n {
                rank[b] = rank[a] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let depth = rank.iter().copied().max().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for i in 0..n {
        rows[rank[i]].push(i);
    }
    for row in &mut rows {
        row.sort_by(|a, b| nodes[*a].rect.x.total_cmp(&nodes[*b].rect.x));
    }
    let mut pos = vec![0.0f64; n];
    let reposition = |rows: &Vec<Vec<usize>>, pos: &mut Vec<f64>| {
        for row in rows {
            for (k, &i) in row.iter().enumerate() {
                pos[i] = k as f64;
            }
        }
    };
    reposition(&rows, &mut pos);
    for sweep in 0..6 {
        let down = sweep % 2 == 0;
        for r in 0..depth {
            let row = if down { r } else { depth - 1 - r };
            let mut scored: Vec<(f64, usize)> = rows[row]
                .iter()
                .map(|&i| {
                    let nbrs: Vec<f64> = links
                        .iter()
                        .filter_map(|&(a, b)| match (a == i, b == i) {
                            (true, _) if rank[b] != rank[i] => Some(pos[b]),
                            (_, true) if rank[a] != rank[i] => Some(pos[a]),
                            _ => None,
                        })
                        .collect();
                    let bary = if nbrs.is_empty() { pos[i] } else { nbrs.iter().sum::<f64>() / nbrs.len() as f64 };
                    (bary, i)
                })
                .collect();
            scored.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows[row] = scored.into_iter().map(|(_, i)| i).collect();
            reposition(&rows, &mut pos);
        }
    }
    let origin = nodes.iter().map(|n| n.rect).reduce(|a, b| a.union(&b)).map(|r| Pt::new(r.x, r.y)).unwrap_or_default();
    let widths: Vec<f64> = rows
        .iter()
        .map(|row| row.iter().map(|&i| nodes[i].rect.w).sum::<f64>() + GAP_X * row.len().saturating_sub(1) as f64)
        .collect();
    let widest = widths.iter().copied().fold(0.0, f64::max);
    let mut out = Vec::with_capacity(n);
    let mut y = origin.y;
    for (row, w) in rows.iter().zip(&widths) {
        let mut x = origin.x + (widest - w) / 2.0;
        let h = row.iter().map(|&i| nodes[i].rect.h).fold(0.0, f64::max);
        for &i in row {
            out.push((nodes[i].view.clone(), Pt::new(x.round(), y.round())));
            x += nodes[i].rect.w + GAP_X;
        }
        y += h + GAP_Y;
    }
    out
}
