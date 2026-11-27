pub mod batch;
mod edges;
pub mod look;
pub mod metrics;
mod nodes;
pub mod path;
mod router;
pub mod scene;

pub use look::{Look, Palette};
pub use nodes::Placed;
pub use scene::{Align, EdgeHit, NodeHit, Prim, Scene, Stroke};

use crate::geom::{Outline, Rect};
use crate::model::{Diagram, Geom, Id, Kind, LineStyle, Project};
use scene::Painter;
use std::collections::HashMap;

pub fn layout(project: &Project, diagram: &Diagram, pal: &Palette) -> HashMap<Id, Placed> {
    diagram
        .views
        .iter()
        .filter(|v| !v.is_edge())
        .filter_map(|v| project.element(&v.element).map(|e| (v.id.clone(), nodes::place(e, v, pal))))
        .collect()
}

fn span(painter: &Painter, start: usize, edge: bool) -> scene::Span {
    let bounds = painter.bounds_from(start).unwrap_or_default();
    scene::Span { start, end: painter.prims.len(), bounds, edge }
}

pub fn build(project: &Project, diagram: &Diagram) -> Scene {
    build_with(project, diagram, Look::CLASSIC)
}

pub fn build_with(project: &Project, diagram: &Diagram, look: Look) -> Scene {
    let pal = look.palette();
    let placed = layout(project, diagram, &pal);
    let mut painter = Painter::default();
    let mut scene = Scene::default();
    for v in diagram.views.iter().filter(|v| !v.is_edge()) {
        if let (Some(e), Some(p)) = (project.element(&v.element), placed.get(&v.id)) {
            let start = painter.prims.len();
            scene.nodes.push(nodes::paint(&mut painter, e, v, p, &pal));
            scene.spans.push(span(&painter, start, false));
        }
    }
    let framing = |id: &Id, p: &Placed| p.container && placed.iter().any(|(o, q)| o != id && p.anchor.contains_rect(&q.anchor));
    let solid: Vec<(&Id, Rect)> = placed.iter().filter(|(id, p)| !framing(id, p)).map(|(id, p)| (id, p.anchor)).collect();
    let mut obstacles: Vec<Rect> = Vec::with_capacity(solid.len());
    let mut routed = Vec::new();
    let mut lines = Vec::new();
    for v in &diagram.views {
        let Geom::Edge { source, target, points, line } = &v.geom else { continue };
        let (Some(e), Some(s), Some(t)) = (project.element(&v.element), placed.get(source), placed.get(target)) else {
            continue;
        };
        obstacles.clear();
        obstacles.extend(solid.iter().filter(|(id, _)| *id != source && *id != target).map(|(_, r)| *r));
        let pts = edges::route(e.kind, s, t, source == target, points, *line, &obstacles);
        let auto = points.is_empty()
            && source != target
            && !e.kind.is_message()
            && !(s.lifeline && t.lifeline)
            && matches!(line, LineStyle::Rectilinear | LineStyle::Rounded);
        routed.push((v, e, *line));
        let trunk = matches!(e.kind, Kind::Generalization | Kind::InterfaceRealization | Kind::Realization);
        let pinned = [s.outline != Outline::Rect, trunk || t.outline != Outline::Rect];
        lines.push(edges::Line { points: pts, source: s.anchor, target: t.anchor, auto, trunk, pinned });
    }
    edges::spread(&mut lines);
    edges::nudge(&mut lines, &solid.iter().map(|(_, r)| *r).collect::<Vec<_>>());
    for ((v, e, line), l) in routed.into_iter().zip(&lines) {
        let start = painter.prims.len();
        scene.edges.push(edges::paint(&mut painter, e, v, &l.points, line, &pal));
        scene.spans.push(span(&painter, start, true));
    }
    scene.bounds = painter.bounds().unwrap_or_default();
    scene.prims = painter.prims;
    scene
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::model::{Attribute, DiagramKind, Element, Kind, LineStyle, Operation, View};

    fn gallery() -> (Project, Diagram, usize, usize) {
        let mut p = Project::new("Gallery");
        let mut d = Diagram::new(DiagramKind::Class, "All");
        let mut all: Vec<Kind> = DiagramKind::ALL
            .iter()
            .flat_map(|d| {
                let (n, r) = crate::editor::tools::palette(*d);
                n.iter().chain(r).map(|t| t.kind)
            })
            .collect();
        all.sort();
        all.dedup();
        let (relations, kinds): (Vec<Kind>, Vec<Kind>) = all.into_iter().partition(|k| k.is_relation());
        let mut ids = Vec::new();
        for (i, k) in kinds.iter().enumerate() {
            let mut e = Element::new(*k);
            if k.has_members() {
                e.attributes.push(Attribute { id: "a".into(), name: "id".into(), ty: "int".into(), primary: true, ..Default::default() });
                e.operations.push(Operation { id: "o".into(), name: "run".into(), ret: "void".into(), ..Default::default() });
                e.literals.push("RED".into());
            }
            let (w, h) = k.default_size();
            let v = View::node(&e.id, Rect::new(40.0 + (i % 6) as f64 * 280.0, 40.0 + (i / 6) as f64 * 220.0, w.min(220.0), h.min(160.0)));
            ids.push((e.id.clone(), v.id.clone()));
            p.add(e);
            d.views.push(v);
        }
        for (i, k) in relations.iter().enumerate() {
            let (a, b) = (&ids[i % ids.len()], &ids[(i + 7) % ids.len()]);
            let mut e = Element::relation(*k, &a.0, &b.0);
            e.name = k.label().into();
            e.ends[0].multiplicity = "1".into();
            e.ends[1].multiplicity = "0..*".into();
            let v = View::edge(&e.id, &a.1, &b.1, LineStyle::ALL[i % 4]);
            p.add(e);
            d.views.push(v);
        }
        (p, d, ids.len(), relations.len())
    }

    #[test]
    fn every_kind_renders() {
        let (p, d, nodes, edges) = gallery();
        let scene = build(&p, &d);
        assert_eq!(scene.nodes.len(), nodes);
        assert_eq!(scene.edges.len(), edges);
        assert!(scene.edges.iter().all(|e| e.points.len() >= 2));
        if let Ok(out) = std::env::var("CXUML_GALLERY") {
            crate::export::write(&scene, crate::export::Format::Png, std::path::Path::new(&out)).unwrap();
        }
    }

    #[test]
    fn staruml_roundtrip_keeps_model() {
        let (mut p, d, nodes, _) = gallery();
        p.diagrams = vec![d];
        let text = crate::io::mdj::export(&p);
        let back = crate::io::mdj::import(&text).unwrap();
        let count = |p: &Project, f: fn(&Kind) -> bool| p.elements.values().filter(|e| f(&e.kind)).count();
        assert_eq!(count(&back, |k| !k.is_relation()), count(&p, |k| !k.is_relation()));
        let shown = back.diagrams[0].views.iter().filter(|v| !v.is_edge()).count();
        assert_eq!(shown, nodes);
        let original = build(&p, &p.diagrams[0]);
        let restored = build(&back, &back.diagrams[0]);
        assert_eq!(original.nodes.iter().map(|n| n.rect).collect::<Vec<_>>(), restored.nodes.iter().map(|n| n.rect).collect::<Vec<_>>());
    }

    #[test]
    fn large_example_keeps_lines_clear_of_classes() {
        let project = crate::io::parse(include_str!("../../examples/cxuml-architecture.cxuml")).unwrap();
        let diagram = &project.diagrams[0];
        let timed = |p: &Project, d: &Diagram, what: &str| {
            let started = std::time::Instant::now();
            let scene = build(p, d);
            eprintln!("{what}: {} nodes, {} edges in {:?}", scene.nodes.len(), scene.edges.len(), started.elapsed());
            scene
        };
        let scene = timed(&project, diagram, "cold");
        timed(&project, diagram, "warm");
        let mut moved = diagram.clone();
        if let Some(r) = moved.views.iter_mut().find(|v| project.element(&v.element).is_some_and(|e| e.name == "Scene")).and_then(View::rect_mut) {
            r.x += 30.0;
        }
        timed(&project, &moved, "one class moved");
        let solid: Vec<(&str, Rect)> = scene
            .nodes
            .iter()
            .filter(|n| project.element(&diagram.view(&n.view).unwrap().element).is_some_and(|e| !e.kind.is_container()))
            .map(|n| (n.view.as_str(), n.rect))
            .collect();
        let crossing = scene.edges.iter().filter(|hit| {
            let Some(Geom::Edge { source, target, .. }) = diagram.view(&hit.view).map(|v| &v.geom) else { return false };
            let others: Vec<Rect> = solid.iter().filter(|(id, _)| id != source && id != target).map(|(_, r)| *r).collect();
            router::crosses(&hit.points, &others)
        });
        assert_eq!(crossing.count(), 0);
    }

    #[test]
    fn modern_look_keeps_classic_geometry() {
        let project = crate::io::parse(include_str!("../../examples/cxuml-architecture.cxuml")).unwrap();
        let rects = |look: Look| build_with(&project, &project.diagrams[0], look).nodes.iter().map(|n| n.rect).collect::<Vec<_>>();
        let classic = rects(Look::CLASSIC);
        assert_eq!(rects(Look { modern: true, dark: false }), classic);
        assert_eq!(rects(Look { modern: true, dark: true }), classic);
    }
}
