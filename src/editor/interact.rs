use super::tools::{configure, Tool};
use super::{flags, Editor, InlineEdit, Target, GRID};
use crate::geom::{seg_dist, snap, Pt, Rect};
use crate::model::{er, new_id, text, Attribute, DiagramKind, Element, Geom, Kind, LineStyle, MemberKind, View};

const DRAG_SLOP: f64 = 3.0;
const HANDLE: f64 = 7.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Default = 0,
    Move = 2,
    Crosshair = 3,
    Grab = 4,
    Grabbing = 5,
    ResizeNs = 6,
    ResizeEw = 7,
    ResizeNwse = 8,
    ResizeNesw = 9,
}

#[derive(Clone, Debug, Default)]
pub enum Drag {
    #[default]
    None,
    Pan {
        last: Pt,
    },
    Move {
        origin: Pt,
        nodes: Vec<(String, Rect)>,
        edges: Vec<(String, Vec<Pt>)>,
        moved: bool,
    },
    Resize {
        view: String,
        handle: (i8, i8),
        origin: Pt,
        start: Rect,
    },
    Rubber {
        origin: Pt,
        current: Pt,
        base: Vec<String>,
    },
    Create {
        tool: Tool,
        origin: Pt,
        current: Pt,
    },
    Connect {
        tool: Tool,
        source: String,
        origin: Pt,
        current: Pt,
        target: Option<String>,
    },
    Waypoint {
        view: String,
        index: usize,
        route: Vec<Pt>,
    },
    Segment {
        view: String,
        index: usize,
        origin: Pt,
        route: Vec<Pt>,
    },
    Message {
        view: String,
        origin: f64,
        start: f64,
    },
}

pub fn handles(r: &Rect) -> [((i8, i8), Pt); 8] {
    let (x0, x1, xm) = (r.x, r.right(), r.center().x);
    let (y0, y1, ym) = (r.y, r.bottom(), r.center().y);
    [
        ((-1, -1), Pt::new(x0, y0)),
        ((0, -1), Pt::new(xm, y0)),
        ((1, -1), Pt::new(x1, y0)),
        ((1, 0), Pt::new(x1, ym)),
        ((1, 1), Pt::new(x1, y1)),
        ((0, 1), Pt::new(xm, y1)),
        ((-1, 1), Pt::new(x0, y1)),
        ((-1, 0), Pt::new(x0, ym)),
    ]
}

fn handle_cursor(h: (i8, i8)) -> Cursor {
    match h {
        (0, _) => Cursor::ResizeNs,
        (_, 0) => Cursor::ResizeEw,
        (a, b) if a == b => Cursor::ResizeNwse,
        _ => Cursor::ResizeNesw,
    }
}

fn interior(route: &[Pt]) -> Vec<Pt> {
    if route.len() > 2 {
        route[1..route.len() - 1].to_vec()
    } else {
        Vec::new()
    }
}

fn default_line(kind: DiagramKind) -> LineStyle {
    match kind {
        DiagramKind::UseCase | DiagramKind::StateMachine => LineStyle::Oblique,
        _ => LineStyle::Rectilinear,
    }
}

impl Editor {
    pub(super) fn snap_value(&self, v: f64) -> f64 {
        if self.snap {
            snap(v, GRID)
        } else {
            v
        }
    }

    fn snap_pt(&self, p: Pt) -> Pt {
        Pt::new(self.snap_value(p.x), self.snap_value(p.y))
    }

    fn handle_at(&self, p: Pt) -> Option<(String, (i8, i8), Rect)> {
        let [id] = self.selection.as_slice() else { return None };
        let node = self.node_hit(id)?;
        let tol = HANDLE / self.view.zoom;
        handles(&node.rect).into_iter().find(|(_, h)| h.dist(p) <= tol).map(|(k, _)| (id.clone(), k, node.rect))
    }

    fn selected_edge_route(&self) -> Option<(String, Vec<Pt>)> {
        let [id] = self.selection.as_slice() else { return None };
        self.edge_hit(id).map(|e| (id.clone(), e.points.clone()))
    }

    fn waypoint_at(&self, p: Pt) -> Option<(String, usize, Vec<Pt>)> {
        let (id, route) = self.selected_edge_route()?;
        let tol = HANDLE / self.view.zoom;
        let n = route.len();
        (1..n.saturating_sub(1)).find(|i| route[*i].dist(p) <= tol).map(|i| (id, i, route))
    }

    fn is_message(&self, view: &str) -> bool {
        self.element_of(view).is_some_and(|e| e.kind.is_message())
    }

    fn line_of(&self, view: &str) -> LineStyle {
        match self.diagram().view(view).map(|v| &v.geom) {
            Some(Geom::Edge { line, .. }) => *line,
            _ => LineStyle::Oblique,
        }
    }

    pub(super) fn contained(&self, ids: &[String]) -> Vec<String> {
        let mut out: Vec<String> = ids.iter().filter(|id| self.node_hit(id).is_some()).cloned().collect();
        let containers: Vec<Rect> = out
            .iter()
            .filter(|id| self.element_of(id).is_some_and(|e| e.kind.is_container()))
            .filter_map(|id| self.node_hit(id).map(|n| n.rect))
            .collect();
        for n in &self.scene.nodes {
            if !out.contains(&n.view) && containers.iter().any(|c| c.contains_rect(&n.rect)) {
                out.push(n.view.clone());
            }
        }
        out
    }

    fn start_move(&mut self, origin: Pt) {
        let nodes = self.contained(&self.selection.clone());
        let set: std::collections::HashSet<String> = nodes.iter().cloned().collect();
        let d = self.diagram();
        let edges = d
            .views
            .iter()
            .filter_map(|v| match &v.geom {
                Geom::Edge { source, target, points, .. } if set.contains(source) && set.contains(target) && !points.is_empty() => {
                    Some((v.id.clone(), points.clone()))
                }
                _ => None,
            })
            .collect();
        let nodes = nodes.into_iter().filter_map(|id| d.view(&id).and_then(|v| v.rect()).map(|r| (id, r))).collect();
        self.begin();
        self.drag = Drag::Move { origin, nodes, edges, moved: false };
    }

    pub fn pointer_down(&mut self, screen: Pt, button: u8, mods: Mods, panning: bool) {
        let p = self.view.world(screen);
        self.commit_edit();
        if button == 2 || panning {
            self.drag = Drag::Pan { last: screen };
            self.cursor = Cursor::Grabbing;
            return;
        }
        if button != 0 {
            return;
        }
        if let Some(tool) = self.tool {
            if tool.kind.is_relation() {
                if let Some(n) = self.hit_node(p) {
                    self.drag = Drag::Connect { tool, source: n.view.clone(), origin: p, current: p, target: None };
                    self.mark(flags::OVERLAY);
                }
            } else {
                self.drag = Drag::Create { tool, origin: self.snap_pt(p), current: self.snap_pt(p) };
                self.mark(flags::OVERLAY);
            }
            return;
        }
        if let Some((view, handle, start)) = self.handle_at(p) {
            self.begin();
            self.drag = Drag::Resize { view, handle, origin: p, start };
            return;
        }
        if let Some((view, index, route)) = self.waypoint_at(p) {
            self.begin();
            self.drag = Drag::Waypoint { view, index, route };
            return;
        }
        let Some(id) = self.hit(p) else {
            if !mods.shift && !mods.ctrl {
                self.select(Vec::new());
            }
            let base = if mods.shift || mods.ctrl { self.selection.clone() } else { Vec::new() };
            self.drag = Drag::Rubber { origin: p, current: p, base };
            return;
        };
        if mods.shift || mods.ctrl {
            let mut sel = self.selection.clone();
            if let Some(i) = sel.iter().position(|s| s == &id) {
                sel.remove(i);
            } else {
                sel.push(id.clone());
            }
            self.select(sel);
            if !self.selection.contains(&id) {
                return;
            }
        } else if !self.selection.contains(&id) {
            self.select(vec![id.clone()]);
        }
        if self.edge_hit(&id).is_some() {
            if self.selection.len() == 1 {
                self.start_edge_drag(&id, p);
            }
            return;
        }
        self.start_move(p);
    }

    fn start_edge_drag(&mut self, id: &str, p: Pt) {
        let Some(route) = self.edge_hit(id).map(|e| e.points.clone()) else { return };
        self.begin();
        if self.is_message(id) {
            let start = route.first().map(|q| q.y).unwrap_or(p.y);
            self.drag = Drag::Message { view: id.into(), origin: p.y, start };
            return;
        }
        let Some(index) = (0..route.len().saturating_sub(1)).min_by(|a, b| {
            seg_dist(p, route[*a], route[*a + 1]).total_cmp(&seg_dist(p, route[*b], route[*b + 1]))
        }) else {
            return;
        };
        match self.line_of(id) {
            LineStyle::Rectilinear | LineStyle::Rounded => {
                self.drag = Drag::Segment { view: id.into(), index, origin: p, route };
            }
            _ => {
                let mut route = route;
                route.insert(index + 1, p);
                self.drag = Drag::Waypoint { view: id.into(), index: index + 1, route };
            }
        }
    }

    fn set_points(&mut self, view: &str, pts: Vec<Pt>) {
        if let Some(Geom::Edge { points, .. }) = self.diagram_mut().view_mut(view).map(|v| &mut v.geom) {
            *points = pts;
        }
    }

    pub fn pointer_move(&mut self, screen: Pt, mods: Mods) {
        let p = self.view.world(screen);
        let zoom = self.view.zoom;
        match std::mem::take(&mut self.drag) {
            Drag::None => {
                self.drag = Drag::None;
                self.update_hover(p);
            }
            Drag::Pan { last } => {
                self.pan_by(screen - last);
                self.drag = Drag::Pan { last: screen };
            }
            Drag::Move { origin, nodes, edges, moved } => {
                let mut d = p - origin;
                if !moved && d.len() * zoom < DRAG_SLOP {
                    self.drag = Drag::Move { origin, nodes, edges, moved };
                    return;
                }
                if let Some((_, first)) = nodes.first() {
                    d = Pt::new(self.snap_value(first.x + d.x) - first.x, self.snap_value(first.y + d.y) - first.y);
                }
                if mods.shift {
                    if d.x.abs() > d.y.abs() {
                        d.y = 0.0;
                    } else {
                        d.x = 0.0;
                    }
                }
                let diagram = self.diagram_mut();
                for (id, r) in &nodes {
                    if let Some(rect) = diagram.view_mut(id).and_then(View::rect_mut) {
                        rect.x = r.x + d.x;
                        rect.y = r.y + d.y;
                    }
                }
                for (id, pts) in &edges {
                    if let Some(Geom::Edge { points, .. }) = diagram.view_mut(id).map(|v| &mut v.geom) {
                        *points = pts.iter().map(|q| *q + d).collect();
                    }
                }
                self.cursor = Cursor::Move;
                self.rebuild();
                self.drag = Drag::Move { origin, nodes, edges, moved: true };
            }
            Drag::Resize { view, handle, origin, start } => {
                let d = p - origin;
                let (mut x0, mut y0, mut x1, mut y1) = (start.x, start.y, start.right(), start.bottom());
                match handle.0 {
                    -1 => x0 = self.snap_value(x0 + d.x).min(x1 - 10.0),
                    1 => x1 = self.snap_value(x1 + d.x).max(x0 + 10.0),
                    _ => {}
                }
                match handle.1 {
                    -1 => y0 = self.snap_value(y0 + d.y).min(y1 - 10.0),
                    1 => y1 = self.snap_value(y1 + d.y).max(y0 + 10.0),
                    _ => {}
                }
                if let Some(rect) = self.diagram_mut().view_mut(&view).and_then(View::rect_mut) {
                    *rect = Rect::new(x0, y0, x1 - x0, y1 - y0);
                }
                self.cursor = handle_cursor(handle);
                self.rebuild();
                self.drag = Drag::Resize { view, handle, origin, start };
            }
            Drag::Rubber { origin, base, .. } => {
                let band = Rect::spanning(origin, p);
                let mut sel = base.clone();
                for n in &self.scene.nodes {
                    if band.intersects(&n.rect) && !sel.contains(&n.view) {
                        sel.push(n.view.clone());
                    }
                }
                for e in &self.scene.edges {
                    if band.contains_rect(&Rect::bounding(&e.points)) && !sel.contains(&e.view) {
                        sel.push(e.view.clone());
                    }
                }
                self.select(sel);
                self.drag = Drag::Rubber { origin, current: p, base };
                self.mark(flags::OVERLAY);
            }
            Drag::Create { tool, origin, .. } => {
                self.drag = Drag::Create { tool, origin, current: self.snap_pt(p) };
                self.mark(flags::OVERLAY);
            }
            Drag::Connect { tool, source, origin, .. } => {
                let target = self.hit_node(p).map(|n| n.view.clone()).filter(|t| t != &source || origin.dist(p) * zoom > 24.0);
                self.drag = Drag::Connect { tool, source, origin, current: p, target };
                self.mark(flags::OVERLAY);
            }
            Drag::Waypoint { view, index, mut route } => {
                route[index] = self.snap_pt(p);
                self.set_points(&view, interior(&route));
                self.rebuild();
                self.drag = Drag::Waypoint { view, index, route };
            }
            Drag::Segment { view, index, origin, route } => {
                let d = p - origin;
                let mut r = route.clone();
                let (a, b) = (r[index], r[index + 1]);
                if (a.y - b.y).abs() <= (a.x - b.x).abs() {
                    let y = self.snap_value(a.y + d.y);
                    r[index].y = y;
                    r[index + 1].y = y;
                } else {
                    let x = self.snap_value(a.x + d.x);
                    r[index].x = x;
                    r[index + 1].x = x;
                }
                let n = r.len();
                let mut pts = interior(&r);
                if index == 0 {
                    pts.insert(0, r[0]);
                }
                if index + 2 == n {
                    pts.push(r[n - 1]);
                }
                self.set_points(&view, pts);
                self.rebuild();
                self.drag = Drag::Segment { view, index, origin, route };
            }
            Drag::Message { view, origin, start } => {
                let y = self.snap_value(start + p.y - origin);
                self.set_points(&view, vec![Pt::new(0.0, y)]);
                self.rebuild();
                self.drag = Drag::Message { view, origin, start };
            }
        }
    }

    fn update_hover(&mut self, p: Pt) {
        let hover = self.hit(p);
        let cursor = if self.tool.is_some() {
            Cursor::Crosshair
        } else if let Some((_, h, _)) = self.handle_at(p) {
            handle_cursor(h)
        } else if self.waypoint_at(p).is_some() {
            Cursor::Move
        } else {
            Cursor::Default
        };
        if hover != self.hover || cursor != self.cursor {
            self.hover = hover;
            self.cursor = cursor;
            self.mark(flags::OVERLAY);
        }
    }

    pub fn pointer_up(&mut self, screen: Pt) {
        let p = self.view.world(screen);
        match std::mem::take(&mut self.drag) {
            Drag::Create { tool, origin, current } => self.create_node(tool, origin, current),
            Drag::Connect { tool, source, origin, target: Some(target), .. } => self.create_edge(tool, &source, &target, origin),
            Drag::Move { .. } | Drag::Resize { .. } | Drag::Waypoint { .. } | Drag::Segment { .. } | Drag::Message { .. } => {
                self.commit()
            }
            _ => {}
        }
        self.cursor = Cursor::Default;
        self.update_hover(p);
        self.mark(flags::OVERLAY);
    }

    pub fn pointer_leave(&mut self) {
        if matches!(self.drag, Drag::None) && self.hover.take().is_some() {
            self.mark(flags::OVERLAY);
        }
    }

    pub fn cancel_drag(&mut self) -> bool {
        let active = !matches!(self.drag, Drag::None);
        if let Some(snap) = self.pending.take() {
            if snap.project != self.project {
                self.project = snap.project;
                self.rebuild();
            }
        }
        self.drag = Drag::None;
        self.mark(flags::OVERLAY);
        active
    }

    fn container_owner(&self, at: Pt) -> Option<String> {
        self.scene
            .nodes
            .iter()
            .rev()
            .filter(|n| n.rect.contains(at))
            .filter_map(|n| self.element_of(&n.view))
            .find(|e| e.kind == Kind::Package)
            .map(|e| e.id.clone())
    }

    fn create_node(&mut self, tool: Tool, origin: Pt, current: Pt) {
        self.record();
        let mut e = Element::new(tool.kind);
        configure(&tool, &mut e);
        if tool.kind == Kind::Entity {
            e.attributes.push(Attribute {
                id: new_id(),
                name: "id".into(),
                ty: "INTEGER".into(),
                primary: true,
                auto_increment: true,
                ..Default::default()
            });
        }
        let (w, h) = tool.kind.default_size();
        let dragged = origin.dist(current) * self.view.zoom > 8.0;
        let rect = if dragged {
            Rect::spanning(origin, current)
        } else {
            Rect::new(self.snap_value(origin.x - w / 2.0), self.snap_value(origin.y - h / 2.0), w, h)
        };
        if tool.kind != Kind::Package || dragged {
            e.owner = self.container_owner(rect.center()).filter(|o| *o != e.id);
        }
        let view = View::node(&e.id, rect);
        let vid = view.id.clone();
        let named = e.kind.has_name();
        let container = e.kind.is_container();
        self.project.add(e);
        let d = self.diagram_mut();
        if container {
            d.views.insert(0, view);
        } else {
            d.views.push(view);
        }
        self.tool = None;
        self.selection = vec![vid.clone()];
        self.changed_model();
        self.mark(flags::TOOL);
        if named {
            self.start_edit_view(&vid, None);
            if let Some(edit) = &mut self.edit {
                edit.fresh = true;
            }
        }
    }

    fn create_edge(&mut self, tool: Tool, source: &str, target: &str, origin: Pt) {
        let (Some(s), Some(t)) = (self.element_of(source).map(|e| e.id.clone()), self.element_of(target).map(|e| e.id.clone())) else {
            return;
        };
        self.record();
        let mut e = Element::relation(tool.kind, &s, &t);
        configure(&tool, &mut e);
        let mut view = View::edge(&e.id, source, target, default_line(self.diagram().kind));
        if tool.kind.is_message() {
            let floor = self.node_hit(source).map(|n| n.rect.y + 60.0).unwrap_or(origin.y);
            view.geom = Geom::Edge {
                source: source.into(),
                target: target.into(),
                points: vec![Pt::new(0.0, self.snap_value(origin.y.max(floor)))],
                line: LineStyle::Oblique,
            };
        }
        let vid = view.id.clone();
        let rel_id = self.project.add(e);
        self.diagram_mut().views.push(view);
        self.tool = None;
        self.selection = vec![vid];
        let added = if tool.kind == Kind::Relationship { er::link_foreign_key(&mut self.project, &rel_id) } else { Vec::new() };
        self.changed_model();
        self.mark(flags::TOOL);
        self.notify_foreign_keys(&rel_id, &added);
    }

    pub fn double_click(&mut self, screen: Pt) {
        let p = self.view.world(screen);
        self.commit_edit();
        if let Some((view, index, route)) = self.waypoint_at(p) {
            self.record();
            let mut r = route;
            r.remove(index);
            self.set_points(&view, interior(&r));
            self.changed_model();
            return;
        }
        if let Some(edge) = self.hit_edge(p).map(|e| e.view.clone()) {
            self.select(vec![edge.clone()]);
            self.start_edit_view(&edge, None);
            return;
        }
        let Some(node) = self.hit_node(p).cloned() else { return };
        self.select(vec![node.view.clone()]);
        let row = node.rows.iter().find(|r| r.rect.contains(p)).map(|r| (r.kind, r.index));
        self.start_edit_view(&node.view, row);
    }

    pub fn start_edit_view(&mut self, view: &str, member: Option<(MemberKind, usize)>) {
        let Some(e) = self.element_of(view).cloned() else { return };
        let style_font = self.diagram().view(view).map(|v| v.style.font_size).unwrap_or(13.0);
        if let Some((kind, index)) = member {
            let Some(row) = self.node_hit(view).and_then(|n| n.rows.iter().find(|r| r.kind == kind && r.index == index)) else {
                return;
            };
            let value = match kind {
                MemberKind::Attribute => e.attributes.get(index).map(|a| match e.kind {
                    Kind::Object => text::format_slot(a),
                    k if k.is_table() => text::format_column_full(a),
                    _ => text::format_attribute(a, true),
                }),
                MemberKind::Operation => e.operations.get(index).map(|o| text::format_operation(o, true, true)),
                MemberKind::Literal => e.literals.get(index).cloned(),
            };
            self.edit = Some(InlineEdit {
                target: Target::Member(e.id.clone(), kind, index),
                rect: row.rect,
                text: value.unwrap_or_default(),
                multiline: false,
                font: style_font,
                fresh: false,
            });
        } else {
            if e.kind == Kind::NoteLink || (!e.kind.has_name() && !e.kind.is_relation()) {
                return;
            }
            let multiline = matches!(e.kind, Kind::Note | Kind::Text);
            let rect = if let Some(n) = self.node_hit(view) {
                if multiline {
                    n.rect
                } else {
                    let h = (style_font + 10.0).max(n.label.h.min(style_font * 2.0 + 10.0));
                    let c = n.label.center();
                    let w = n.rect.w.max(140.0);
                    Rect::new(c.x - w / 2.0, c.y - h / 2.0, w, h)
                }
            } else if let Some(edge) = self.edge_hit(view) {
                let c = edge.label.center();
                Rect::new(c.x - 80.0, c.y - 12.0, 160.0, 24.0)
            } else {
                return;
            };
            self.edit = Some(InlineEdit { target: Target::Name(e.id.clone()), rect, text: e.name.clone(), multiline, font: style_font, fresh: false });
        }
        self.edit_serial += 1;
        self.mark(flags::EDIT);
    }

    pub fn set_edit_text(&mut self, text: String) {
        if let Some(e) = &mut self.edit {
            e.text = text;
        }
    }

    pub fn cancel_edit(&mut self) {
        if self.edit.take().is_some() {
            self.mark(flags::EDIT);
        }
    }

    pub fn commit_edit(&mut self) {
        let Some(edit) = self.edit.take() else { return };
        self.mark(flags::EDIT);
        let current = match &edit.target {
            Target::Name(id) => self.project.element(id).map(|e| e.name.clone()),
            Target::Member(..) => None,
        };
        if current.as_deref() == Some(edit.text.as_str()) {
            return;
        }
        if !edit.fresh {
            self.record();
        }
        match edit.target {
            Target::Name(id) => {
                if let Some(e) = self.project.element_mut(&id) {
                    e.name = edit.text;
                }
            }
            Target::Member(id, kind, index) => self.apply_member_text(&id, kind, index, &edit.text),
        }
        self.changed_model();
    }

    pub fn apply_member_text(&mut self, id: &str, kind: MemberKind, index: usize, value: &str) {
        let Some(e) = self.project.element_mut(id) else { return };
        let value = value.trim();
        let object = e.kind == Kind::Object;
        match kind {
            MemberKind::Attribute if index < e.attributes.len() => {
                if value.is_empty() {
                    e.attributes.remove(index);
                } else if object {
                    let (name, val) = value.split_once('=').map(|(a, b)| (a.trim(), b.trim())).unwrap_or((value, ""));
                    e.attributes[index].name = name.into();
                    e.attributes[index].default = val.into();
                } else if e.kind.is_table() {
                    let old = &e.attributes[index];
                    let base = Attribute { id: old.id.clone(), ty: old.ty.clone(), comment: old.comment.clone(), reference: old.reference.clone(), ..Default::default() };
                    let mut column = text::parse_column(value, &base);
                    if !column.foreign {
                        column.reference = None;
                    }
                    e.attributes[index] = column;
                } else {
                    e.attributes[index] = text::parse_attribute(value, &e.attributes[index]);
                }
            }
            MemberKind::Operation if index < e.operations.len() => {
                if value.is_empty() {
                    e.operations.remove(index);
                } else {
                    e.operations[index] = text::parse_operation(value, &e.operations[index]);
                }
            }
            MemberKind::Literal if index < e.literals.len() => {
                if value.is_empty() {
                    e.literals.remove(index);
                } else {
                    e.literals[index] = value.into();
                }
            }
            _ => {}
        }
    }

    pub fn preview_line(&self) -> Option<(Pt, Pt)> {
        match &self.drag {
            Drag::Connect { source, current, target, .. } => {
                let from = self.node_hit(source)?.rect.center();
                let to = target.as_ref().and_then(|t| self.node_hit(t)).map(|n| n.rect.center()).unwrap_or(*current);
                Some((from, to))
            }
            _ => None,
        }
    }

    pub fn preview_rect(&self) -> Option<(Rect, bool)> {
        match &self.drag {
            Drag::Rubber { origin, current, .. } => Some((Rect::spanning(*origin, *current), false)),
            Drag::Create { origin, current, .. } if origin.dist(*current) * self.view.zoom > 8.0 => {
                Some((Rect::spanning(*origin, *current), true))
            }
            _ => None,
        }
    }

    pub fn drop_target(&self) -> Option<&str> {
        match &self.drag {
            Drag::Connect { target, source, .. } => target.as_deref().or(Some(source.as_str())),
            _ => None,
        }
    }
}
