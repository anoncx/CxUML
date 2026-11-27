use super::{flags, Drag, Editor};
use crate::color::Color;
use crate::geom::{Pt, Rect};
use crate::model::{
    er, new_id, Aggregation, Attribute, Diagram, DiagramKind, Element, Geom, Id, Kind, LineStyle, MemberKind, Navigability,
    Operation, RefAction, Style, View, Visibility,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub struct Clip {
    elements: Vec<Element>,
    views: Vec<View>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    SpreadX,
    SpreadY,
    SameWidth,
    SameHeight,
}

fn parse_bool(v: &str) -> bool {
    v == "true" || v == "1"
}

fn nav(i: usize) -> Navigability {
    [Navigability::Unspecified, Navigability::Navigable, Navigability::NonNavigable].get(i).copied().unwrap_or_default()
}

fn agg(i: usize) -> Aggregation {
    [Aggregation::None, Aggregation::Shared, Aggregation::Composite].get(i).copied().unwrap_or_default()
}

impl Editor {
    pub fn selected_nodes(&self) -> Vec<Id> {
        self.selection.iter().filter(|id| self.node_hit(id).is_some()).cloned().collect()
    }

    pub fn primary(&self) -> Option<&View> {
        self.selection.first().and_then(|id| self.diagram().view(id))
    }

    pub fn select_all(&mut self) {
        let all = self.diagram().views.iter().map(|v| v.id.clone()).collect();
        self.select(all);
    }

    pub fn delete_selection(&mut self, from_model: bool) {
        if self.selection.is_empty() {
            return;
        }
        self.record();
        let ids: HashSet<Id> = self.selection.iter().cloned().collect();
        let removed = self.diagram_mut().remove_views(&ids);
        let elements: Vec<Id> = removed.iter().map(|v| v.element.clone()).collect();
        if from_model {
            self.project.remove_elements(elements);
        } else {
            self.project.prune_orphans(elements);
        }
        self.selection.clear();
        self.changed_model();
    }

    pub fn delete_elements(&mut self, ids: Vec<Id>) {
        self.record();
        self.project.remove_elements(ids);
        self.ensure_diagram();
        self.changed_model();
    }

    pub fn nudge(&mut self, d: Pt) {
        let ids = self.contained(&self.selected_nodes());
        if ids.is_empty() {
            return;
        }
        self.record_keyed("nudge");
        let diagram = self.diagram_mut();
        for id in &ids {
            if let Some(r) = diagram.view_mut(id).and_then(View::rect_mut) {
                *r = r.translate(d);
            }
        }
        self.changed_model();
    }

    pub fn copy(&mut self) -> bool {
        let d = self.diagram();
        let ids: HashSet<&str> = self.selection.iter().map(String::as_str).collect();
        let mut views: Vec<View> = d.views.iter().filter(|v| ids.contains(v.id.as_str()) && !v.is_edge()).cloned().collect();
        let nodes: HashSet<&str> = views.iter().map(|v| v.id.as_str()).collect();
        let edges: Vec<View> = d
            .views
            .iter()
            .filter(|v| v.ends().is_some_and(|(s, t)| nodes.contains(s) && nodes.contains(t)))
            .cloned()
            .collect();
        views.extend(edges);
        if views.is_empty() {
            return false;
        }
        let elements = views.iter().filter_map(|v| self.project.element(&v.element).cloned()).collect();
        self.clipboard = Some(Clip { elements, views });
        self.pastes = 0;
        true
    }

    pub fn cut(&mut self) {
        if self.copy() {
            self.delete_selection(false);
        }
    }

    pub fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else { return };
        self.pastes += 1;
        let offset = Pt::new(20.0, 20.0) * self.pastes as f64;
        self.insert_clip(clip, offset);
    }

    pub fn duplicate(&mut self) {
        if self.copy() {
            self.paste();
        }
    }

    fn insert_clip(&mut self, clip: Clip, offset: Pt) {
        self.record();
        let mut map: HashMap<Id, Id> = HashMap::new();
        for e in &clip.elements {
            map.entry(e.id.clone()).or_insert_with(new_id);
        }
        for v in &clip.views {
            map.insert(v.id.clone(), new_id());
        }
        let remap = |id: &Option<Id>| id.as_ref().map(|i| map.get(i).cloned().unwrap_or_else(|| i.clone()));
        let mut seen = HashSet::new();
        for e in &clip.elements {
            if !seen.insert(e.id.clone()) {
                continue;
            }
            let mut n = e.clone();
            n.id = map[&e.id].clone();
            n.source = remap(&e.source);
            n.target = remap(&e.target);
            n.owner = e.owner.as_ref().filter(|o| self.project.element(o).is_some()).cloned();
            n.attributes.iter_mut().for_each(|a| a.id = new_id());
            n.operations.iter_mut().for_each(|o| o.id = new_id());
            self.project.add(n);
        }
        let mut selection = Vec::new();
        for v in clip.views {
            let mut n = v.clone();
            n.id = map[&v.id].clone();
            n.element = map[&v.element].clone();
            n.style.hidden.clear();
            match &mut n.geom {
                Geom::Node { rect } => *rect = rect.translate(offset),
                Geom::Edge { source, target, points, .. } => {
                    *source = map.get(source).cloned().unwrap_or_default();
                    *target = map.get(target).cloned().unwrap_or_default();
                    points.iter_mut().for_each(|p| *p = *p + offset);
                }
            }
            selection.push(n.id.clone());
            self.diagram_mut().views.push(n);
        }
        self.selection = selection;
        self.changed_model();
    }

    pub fn align(&mut self, how: Align) {
        let ids = self.selected_nodes();
        let rects: Vec<(Id, Rect)> = ids.iter().filter_map(|id| self.node_hit(id).map(|n| (id.clone(), n.rect))).collect();
        if rects.len() < 2 {
            return;
        }
        let bounds = rects.iter().map(|(_, r)| *r).reduce(|a, b| a.union(&b)).unwrap_or_default();
        let first = rects[0].1;
        let mut placed: Vec<(Id, Rect)> = rects.clone();
        match how {
            Align::Left => placed.iter_mut().for_each(|(_, r)| r.x = bounds.x),
            Align::Right => placed.iter_mut().for_each(|(_, r)| r.x = bounds.right() - r.w),
            Align::Center => placed.iter_mut().for_each(|(_, r)| r.x = bounds.center().x - r.w / 2.0),
            Align::Top => placed.iter_mut().for_each(|(_, r)| r.y = bounds.y),
            Align::Bottom => placed.iter_mut().for_each(|(_, r)| r.y = bounds.bottom() - r.h),
            Align::Middle => placed.iter_mut().for_each(|(_, r)| r.y = bounds.center().y - r.h / 2.0),
            Align::SameWidth => placed.iter_mut().for_each(|(_, r)| r.w = first.w),
            Align::SameHeight => placed.iter_mut().for_each(|(_, r)| r.h = first.h),
            Align::SpreadX | Align::SpreadY => {
                let horizontal = how == Align::SpreadX;
                placed.sort_by(|a, b| if horizontal { a.1.x.total_cmp(&b.1.x) } else { a.1.y.total_cmp(&b.1.y) });
                let total: f64 = placed.iter().map(|(_, r)| if horizontal { r.w } else { r.h }).sum();
                let span = if horizontal { bounds.w } else { bounds.h };
                let gap = (span - total) / (placed.len() - 1) as f64;
                let mut cursor = if horizontal { bounds.x } else { bounds.y };
                for (_, r) in placed.iter_mut() {
                    if horizontal {
                        r.x = cursor;
                        cursor += r.w + gap;
                    } else {
                        r.y = cursor;
                        cursor += r.h + gap;
                    }
                }
            }
        }
        self.record();
        let d = self.diagram_mut();
        for (id, r) in placed {
            if let Some(rect) = d.view_mut(&id).and_then(View::rect_mut) {
                *rect = Rect::new(r.x.round(), r.y.round(), r.w, r.h);
            }
        }
        self.changed_model();
    }

    pub fn auto_size(&mut self) {
        let ids = self.selected_nodes();
        if ids.is_empty() {
            return;
        }
        self.record();
        let d = self.diagram_mut();
        for id in &ids {
            if let Some(r) = d.view_mut(id).and_then(View::rect_mut) {
                r.w = 1.0;
                r.h = 1.0;
            }
        }
        self.rebuild();
        let sizes: Vec<(Id, Rect)> = ids.iter().filter_map(|id| self.node_hit(id).map(|n| (id.clone(), n.rect))).collect();
        let d = self.diagram_mut();
        for (id, rect) in sizes {
            if let Some(r) = d.view_mut(&id).and_then(View::rect_mut) {
                *r = rect;
            }
        }
        self.changed_model();
    }

    fn clear_routes(&mut self, only: Option<&HashSet<Id>>) {
        let project = &self.project;
        let keep: HashSet<Id> = self
            .diagram()
            .views
            .iter()
            .filter(|v| project.element(&v.element).is_some_and(|e| e.kind.is_message()))
            .map(|v| v.id.clone())
            .collect();
        for v in &mut self.diagram_mut().views {
            if let Geom::Edge { points, .. } = &mut v.geom {
                if !keep.contains(&v.id) && only.is_none_or(|ids| ids.contains(&v.id)) {
                    points.clear();
                }
            }
        }
    }

    pub fn reset_routes(&mut self) {
        let ids: HashSet<Id> = self.selection.iter().cloned().collect();
        self.record();
        self.clear_routes(if ids.is_empty() { None } else { Some(&ids) });
        self.changed_model();
    }

    fn with_primary_element(&mut self, key: &str, f: impl FnOnce(&mut Element)) {
        let Some(id) = self.primary().map(|v| v.element.clone()) else { return };
        self.record_keyed(key);
        if let Some(e) = self.project.element_mut(&id) {
            f(e);
        }
        self.changed_model();
    }

    fn with_styles(&mut self, key: &str, f: impl Fn(&mut Style)) {
        if self.selection.is_empty() {
            return;
        }
        self.record_keyed(key);
        let ids: HashSet<Id> = self.selection.iter().cloned().collect();
        for v in &mut self.diagram_mut().views {
            if ids.contains(&v.id) {
                f(&mut v.style);
            }
        }
        self.changed_model();
    }

    pub fn set_field(&mut self, key: &str, value: &str) {
        let index = value.parse::<usize>().unwrap_or(0);
        let on = parse_bool(value);
        let color = Color::parse(value);
        let v = value.to_string();
        match key {
            "name" => self.with_primary_element(key, |e| e.name = v),
            "stereotype" => self.with_primary_element(key, |e| e.stereotype = v.trim_matches(['«', '»', '<', '>']).to_string()),
            "documentation" => self.with_primary_element(key, |e| e.documentation = v),
            "visibility" => self.with_primary_element(key, |e| e.visibility = Visibility::ALL[index.min(3)]),
            "abstract" => self.with_primary_element(key, |e| e.is_abstract = on),
            "end0-name" | "end1-name" | "end0-multiplicity" | "end1-multiplicity" => {
                let i = (key.as_bytes()[3] - b'0') as usize;
                let name = key.ends_with("name");
                self.with_primary_element(key, |e| {
                    if name {
                        e.ends[i].name = v;
                    } else {
                        e.ends[i].multiplicity = v;
                    }
                })
            }
            "end0-navigable" | "end1-navigable" => {
                let i = (key.as_bytes()[3] - b'0') as usize;
                self.with_primary_element(key, |e| e.ends[i].navigable = nav(index))
            }
            "end0-aggregation" | "end1-aggregation" => {
                let i = (key.as_bytes()[3] - b'0') as usize;
                self.with_primary_element(key, |e| e.ends[i].aggregation = agg(index))
            }
            "end0-visibility" | "end1-visibility" => {
                let i = (key.as_bytes()[3] - b'0') as usize;
                self.with_primary_element(key, |e| e.ends[i].visibility = Visibility::ALL[index.min(3)])
            }
            "end0-cardinality" | "end1-cardinality" => {
                let i = (key.as_bytes()[3] - b'0') as usize;
                let cardinality = er::Cardinality::ALL[index.min(er::Cardinality::ALL.len() - 1)];
                self.edit_relationship(key, |e| e.ends[i].multiplicity = cardinality.as_str().into())
            }
            "identifying" => self.edit_relationship(key, |e| e.identifying = on),
            "on-delete" => self.with_primary_element(key, |e| e.on_delete = RefAction::ALL[index.min(RefAction::ALL.len() - 1)]),
            "on-update" => self.with_primary_element(key, |e| e.on_update = RefAction::ALL[index.min(RefAction::ALL.len() - 1)]),
            "column-type" | "column-default" | "column-comment" | "column-auto-increment" | "column-reference" => {
                self.set_column(key, value)
            }
            "swap-ends" => self.swap_ends(),
            "line-style" => {
                let style = LineStyle::ALL[index.min(3)];
                let ids: HashSet<Id> = self.selection.iter().cloned().collect();
                self.record();
                for view in &mut self.diagram_mut().views {
                    if let Geom::Edge { line, .. } = &mut view.geom {
                        if ids.contains(&view.id) {
                            *line = style;
                        }
                    }
                }
                self.changed_model();
            }
            "fill" => self.with_styles(key, |s| s.fill = color.filter(|c| *c != Color::WHITE)),
            "line" => self.with_styles(key, |s| s.line = color.filter(|c| *c != Color::BLACK)),
            "text" => self.with_styles(key, |s| s.text = color.filter(|c| *c != Color::BLACK)),
            "font-size" => {
                let size = value.parse::<f64>().unwrap_or(13.0).clamp(6.0, 72.0);
                self.with_styles(key, |s| s.font_size = size)
            }
            "show-attributes" => self.with_styles(key, |s| s.show_attributes = on),
            "show-operations" => self.with_styles(key, |s| s.show_operations = on),
            "show-visibility" => self.with_styles(key, |s| s.show_visibility = on),
            "show-signature" => self.with_styles(key, |s| s.show_signature = on),
            "keys-only" => self.with_styles(key, |s| s.keys_only = on),
            "icon" => self.with_styles(key, |s| s.icon = on),
            "show-hidden" => self.with_styles(key, |s| s.hidden.clear()),
            "diagram-name" => {
                self.record_keyed(key);
                self.diagram_mut().name = v;
                self.changed_model();
            }
            "project-name" => {
                self.record_keyed(key);
                self.project.name = v;
                self.changed_model();
            }
            _ => {}
        }
    }

    fn edit_relationship(&mut self, key: &str, f: impl FnOnce(&mut Element)) {
        let Some(id) = self.primary_element_id() else { return };
        self.record_keyed(key);
        if let Some(e) = self.project.element_mut(&id) {
            f(e);
        }
        er::sync_foreign_key(&mut self.project, &id);
        self.changed_model();
    }

    fn set_column(&mut self, key: &str, value: &str) {
        let Some(index) = self.inspected_column else { return };
        let reference = value
            .parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.reference_options().into_iter().nth(i))
            .map(|(id, _)| id);
        let (key_name, text) = (key.to_string(), value.to_string());
        self.with_primary_element(key, |e| {
            let Some(a) = e.attributes.get_mut(index) else { return };
            match key_name.as_str() {
                "column-type" => a.ty = text,
                "column-default" => a.default = text,
                "column-comment" => a.comment = text,
                "column-auto-increment" => a.auto_increment = parse_bool(&text),
                _ => {
                    a.foreign = reference.is_some();
                    a.reference = reference;
                }
            }
        })
    }

    pub fn reference_options(&self) -> Vec<(Id, String)> {
        self.project
            .elements
            .values()
            .filter(|e| e.kind.is_table())
            .flat_map(|t| er::primary_keys(t).into_iter().map(move |a| (a.id.clone(), format!("{}.{}", t.display_name(), a.name))))
            .collect()
    }

    pub fn inspect_column(&mut self, index: Option<usize>) {
        if self.inspected_column != index {
            self.inspected_column = index;
            self.mark(flags::SELECTION);
        }
    }

    pub(super) fn notify_foreign_keys(&mut self, rel_id: &str, added: &[Id]) {
        let Some(rel) = self.project.element(rel_id) else { return };
        let child = if er::child_end(rel) == 0 { &rel.source } else { &rel.target };
        let Some(child) = child.as_deref().and_then(|id| self.project.element(id)) else { return };
        let names: Vec<&str> = child.attributes.iter().filter(|a| added.contains(&a.id)).map(|a| a.name.as_str()).collect();
        if names.is_empty() {
            return;
        }
        let msg = format!("Added foreign key{} {} to {}", if names.len() > 1 { "s" } else { "" }, names.join(", "), child.display_name());
        self.notify(msg);
    }

    pub fn add_foreign_key(&mut self) {
        let Some(rel_id) = self.primary_element_id().filter(|id| self.project.element(id).is_some_and(|e| e.kind == Kind::Relationship))
        else {
            self.notify("Select a relationship between two tables");
            return;
        };
        self.record();
        let added = er::link_foreign_key(&mut self.project, &rel_id);
        self.changed_model();
        if added.is_empty() {
            self.notify("No foreign key to add");
        } else {
            self.notify_foreign_keys(&rel_id, &added);
        }
    }

    pub fn make_junction(&mut self) {
        let Some(view) = self.primary().cloned() else { return };
        let Geom::Edge { source, target, line, .. } = &view.geom else {
            self.notify("Select a many-to-many relationship");
            return;
        };
        let before = self.snapshot();
        let Some((junction, rels)) = er::make_junction(&mut self.project, &view.element) else {
            self.notify("Select a many-to-many relationship between two different tables");
            return;
        };
        self.history.record(before);
        let (Some(a), Some(b)) = (self.node_hit(source).map(|n| n.rect), self.node_hit(target).map(|n| n.rect)) else { return };
        let (w, h) = Kind::Entity.default_size();
        let mid = (a.center() + b.center()) * 0.5;
        let node = View::node(&junction, Rect::new(self.snap_value(mid.x - w / 2.0), self.snap_value(mid.y - h / 2.0), w, h));
        let node_id = node.id.clone();
        let edges: Vec<View> = rels.iter().zip([source, target]).map(|(rel, end)| View::edge(rel, end, &node_id, *line)).collect();
        for d in &mut self.project.diagrams {
            d.views.retain(|v| v.element != view.element);
        }
        let d = self.diagram_mut();
        d.views.push(node);
        d.views.extend(edges);
        self.selection = vec![node_id];
        self.changed_model();
        let name = self.project.element(&junction).map(|e| e.name.clone()).unwrap_or_default();
        self.notify(format!("Created junction table {name}"));
    }

    fn swap_ends(&mut self) {
        let Some(view) = self.primary().cloned() else { return };
        self.record();
        if let Some(e) = self.project.element_mut(&view.element) {
            std::mem::swap(&mut e.source, &mut e.target);
            e.ends.swap(0, 1);
        }
        if let Some(Geom::Edge { source, target, points, .. }) = self.diagram_mut().view_mut(&view.id).map(|v| &mut v.geom) {
            std::mem::swap(source, target);
            points.reverse();
        }
        self.changed_model();
    }

    fn primary_element_id(&self) -> Option<Id> {
        self.primary().map(|v| v.element.clone())
    }

    pub fn add_member(&mut self, kind: MemberKind) {
        let Some(id) = self.primary_element_id() else { return };
        let Some(view) = self.selection.first().cloned() else { return };
        self.record();
        let Some(e) = self.project.element_mut(&id) else { return };
        let index = e.member_count(kind);
        match kind {
            MemberKind::Attribute => {
                let entity = e.kind.is_table();
                let mut a = Attribute { id: new_id(), name: if entity { "column" } else { "attribute" }.into(), ..Default::default() };
                if entity {
                    a.ty = "VARCHAR(255)".into();
                    a.nullable = true;
                } else if e.kind != Kind::Object {
                    a.visibility = Visibility::Private;
                    a.ty = "int".into();
                }
                e.attributes.push(a);
            }
            MemberKind::Operation => e.operations.push(Operation { id: new_id(), name: "operation".into(), ..Default::default() }),
            MemberKind::Literal => e.literals.push(format!("LITERAL{}", index + 1)),
        }
        if let Some(v) = self.diagram_mut().view_mut(&view) {
            match kind {
                MemberKind::Attribute => v.style.show_attributes = true,
                MemberKind::Operation => v.style.show_operations = true,
                MemberKind::Literal => {}
            }
        }
        self.inspected_column = (kind == MemberKind::Attribute).then_some(index);
        self.changed_model();
        self.start_edit_view(&view, Some((kind, index)));
    }

    pub fn set_member(&mut self, kind: MemberKind, index: usize, value: &str) {
        let Some(id) = self.primary_element_id() else { return };
        self.record_keyed(&format!("member-{kind:?}-{index}"));
        if value.trim().is_empty() {
            return;
        }
        self.apply_member_text(&id, kind, index, value);
        self.changed_model();
    }

    pub fn remove_member(&mut self, kind: MemberKind, index: usize) {
        let Some(id) = self.primary_element_id() else { return };
        self.record();
        self.inspected_column = None;
        if let Some(e) = self.project.element_mut(&id) {
            match kind {
                MemberKind::Attribute if index < e.attributes.len() => drop(e.attributes.remove(index)),
                MemberKind::Operation if index < e.operations.len() => drop(e.operations.remove(index)),
                MemberKind::Literal if index < e.literals.len() => drop(e.literals.remove(index)),
                _ => {}
            }
        }
        self.changed_model();
    }

    pub fn move_member(&mut self, kind: MemberKind, index: usize, up: bool) {
        let Some(id) = self.primary_element_id() else { return };
        let Some(e) = self.project.element(&id) else { return };
        let len = e.member_count(kind);
        let target = if up { index.checked_sub(1) } else { Some(index + 1).filter(|t| *t < len) };
        let Some(target) = target else { return };
        self.record();
        self.inspected_column = None;
        if let Some(e) = self.project.element_mut(&id) {
            match kind {
                MemberKind::Attribute => e.attributes.swap(index, target),
                MemberKind::Operation => e.operations.swap(index, target),
                MemberKind::Literal => e.literals.swap(index, target),
            }
        }
        self.changed_model();
    }

    pub fn toggle_member(&mut self, kind: MemberKind, index: usize, flag: &str) {
        let Some(id) = self.primary_element_id() else { return };
        self.record();
        if let Some(e) = self.project.element_mut(&id) {
            match kind {
                MemberKind::Attribute => {
                    if let Some(a) = e.attributes.get_mut(index) {
                        match flag {
                            "static" => a.is_static = !a.is_static,
                            "primary" => {
                                a.primary = !a.primary;
                                a.nullable &= !a.primary;
                            }
                            "foreign" => a.foreign = !a.foreign,
                            "unique" => a.unique = !a.unique,
                            "nullable" => a.nullable = !a.nullable && !a.primary,
                            "auto-increment" => a.auto_increment = !a.auto_increment,
                            _ => {}
                        }
                    }
                }
                MemberKind::Operation => {
                    if let Some(o) = e.operations.get_mut(index) {
                        match flag {
                            "static" => o.is_static = !o.is_static,
                            "abstract" => o.is_abstract = !o.is_abstract,
                            _ => {}
                        }
                    }
                }
                MemberKind::Literal => {}
            }
        }
        self.changed_model();
    }

    pub fn new_diagram(&mut self, kind: DiagramKind) {
        self.record();
        let name = self.project.unique_diagram_name(kind.label());
        let d = Diagram::new(kind, &name);
        let id = d.id.clone();
        self.project.diagrams.push(d);
        self.open_diagram(&id);
        self.dirty = true;
        self.mark(flags::MODEL);
    }

    pub fn delete_diagram(&mut self, id: &str) {
        if self.project.diagrams.len() <= 1 {
            self.notify("A project needs at least one diagram");
            return;
        }
        self.record();
        let shown: Vec<Id> = self.project.diagram(id).map(|d| d.views.iter().map(|v| v.element.clone()).collect()).unwrap_or_default();
        self.project.diagrams.retain(|d| d.id != id);
        self.project.prune_orphans(shown);
        self.tabs.retain(|t| t != id);
        if self.diagram == id {
            self.diagram.clear();
            self.ensure_diagram();
            self.selection.clear();
            self.drag = Drag::None;
            self.fit(false);
        }
        self.changed_model();
    }

    pub fn place_element(&mut self, element: &str) {
        let Some(e) = self.project.element(element) else { return };
        if let Some(v) = self.diagram().view_of(element) {
            let id = v.id.clone();
            let center = self.node_hit(&id).map(|n| n.rect.center());
            self.select(vec![id]);
            if let Some(c) = center {
                self.center_on(c);
            }
            return;
        }
        if e.kind.is_relation() {
            return;
        }
        let (w, h) = e.kind.default_size();
        let c = self.view.visible().center();
        self.record();
        let view = View::node(element, Rect::new((c.x - w / 2.0).round(), (c.y - h / 2.0).round(), w, h));
        let vid = view.id.clone();
        self.diagram_mut().views.push(view);
        let shown: HashSet<Id> = self.diagram().views.iter().map(|v| v.element.clone()).collect();
        let node_of: HashMap<Id, Id> = self.diagram().views.iter().filter(|v| !v.is_edge()).map(|v| (v.element.clone(), v.id.clone())).collect();
        let relations: Vec<View> = self
            .project
            .elements
            .values()
            .filter(|r| r.kind.is_relation() && !shown.contains(&r.id))
            .filter(|r| r.source.as_deref() == Some(element) || r.target.as_deref() == Some(element))
            .filter_map(|r| {
                let s = node_of.get(r.source.as_ref()?)?;
                let t = node_of.get(r.target.as_ref()?)?;
                Some(View::edge(&r.id, s, t, LineStyle::Rectilinear))
            })
            .collect();
        self.diagram_mut().views.extend(relations);
        self.selection = vec![vid];
        self.changed_model();
    }

    pub fn auto_layout(&mut self) {
        self.record();
        let placed = super::layout::layered(self);
        let d = self.diagram_mut();
        for (id, p) in placed {
            if let Some(r) = d.view_mut(&id).and_then(View::rect_mut) {
                r.x = p.x;
                r.y = p.y;
            }
        }
        self.clear_routes(None);
        self.changed_model();
        self.fit(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Mods;

    fn editor() -> Editor {
        Editor::new(crate::model::Project::new("t"), None).with_er_diagram()
    }

    impl Editor {
        fn with_er_diagram(mut self) -> Self {
            self.new_diagram(DiagramKind::Er);
            self
        }

        fn click(&mut self, tool: &str, at: Pt) {
            self.set_tool(tool);
            self.pointer_down(at, 0, Mods::default(), false);
            self.pointer_up(at);
            self.cancel_edit();
        }

        fn drag(&mut self, tool: &str, from: Pt, to: Pt) {
            self.set_tool(tool);
            self.pointer_down(from, 0, Mods::default(), false);
            self.pointer_move(to, Mods::default());
            self.pointer_up(to);
        }

        fn table(&self, name: &str) -> &Element {
            self.project.elements.values().find(|e| e.kind == Kind::Entity && e.name == name).unwrap()
        }
    }

    fn two_tables(ed: &mut Editor) {
        ed.click("entity", Pt::new(200.0, 200.0));
        ed.set_field("name", "Customer");
        ed.click("entity", Pt::new(600.0, 200.0));
        ed.set_field("name", "Order");
    }

    #[test]
    fn new_table_has_id_column() {
        let mut ed = editor();
        ed.click("entity", Pt::new(200.0, 200.0));
        let table = ed.project.elements.values().find(|e| e.kind == Kind::Entity).unwrap();
        assert_eq!(table.attributes.len(), 1);
        assert!(table.attributes[0].primary && table.attributes[0].auto_increment);
        ed.click("db-view", Pt::new(600.0, 200.0));
        let view = ed.project.elements.values().find(|e| e.kind == Kind::DbView).unwrap();
        assert!(view.attributes.is_empty());
    }

    #[test]
    fn editing_column_text_sets_exactly_the_flags_it_shows() {
        let mut ed = editor();
        ed.click("entity", Pt::new(200.0, 200.0));
        ed.set_member(MemberKind::Attribute, 0, "code: CHAR(3) UNIQUE");
        let column = &ed.project.elements.values().find(|e| e.kind == Kind::Entity).unwrap().attributes[0];
        assert_eq!((column.name.as_str(), column.ty.as_str()), ("code", "CHAR(3)"));
        assert!(column.unique && !column.primary && !column.auto_increment && !column.nullable);
    }

    #[test]
    fn drawing_one_to_many_adds_foreign_key_and_undo_removes_it() {
        let mut ed = editor();
        two_tables(&mut ed);
        ed.drag("er-many", Pt::new(200.0, 220.0), Pt::new(600.0, 220.0));
        let fk = ed.table("Order").attributes.iter().find(|a| a.foreign).unwrap().clone();
        assert_eq!(fk.name, "customer_id");
        assert!(fk.reference.is_some() && !fk.primary);
        assert!(ed.status.as_deref().is_some_and(|s| s.contains("customer_id")));
        ed.undo();
        assert!(ed.table("Order").attributes.iter().all(|a| !a.foreign));
        assert!(!ed.project.elements.values().any(|e| e.kind == Kind::Relationship));
    }

    #[test]
    fn cardinality_and_identifying_changes_sync_foreign_key() {
        let mut ed = editor();
        two_tables(&mut ed);
        ed.drag("er-many", Pt::new(200.0, 220.0), Pt::new(600.0, 220.0));
        assert!(!ed.table("Order").attributes[1].nullable);
        ed.set_field("end0-cardinality", "1");
        assert!(ed.table("Order").attributes[1].nullable);
        ed.set_field("identifying", "true");
        let fk = &ed.table("Order").attributes[1];
        assert!(fk.primary && !fk.nullable);
    }

    #[test]
    fn make_junction_replaces_many_to_many_in_one_undo_step() {
        let mut ed = editor();
        two_tables(&mut ed);
        ed.drag("er-many-many", Pt::new(200.0, 220.0), Pt::new(600.0, 220.0));
        ed.make_junction();
        let relationships = ed.project.elements.values().filter(|e| e.kind == Kind::Relationship).count();
        let tables = ed.project.elements.values().filter(|e| e.kind == Kind::Entity).count();
        assert_eq!((tables, relationships), (3, 2));
        let diagram = ed.diagram();
        assert_eq!(diagram.views.iter().filter(|v| v.is_edge()).count(), 2);
        assert_eq!(diagram.views.len(), 5);
        ed.undo();
        let relationships = ed.project.elements.values().filter(|e| e.kind == Kind::Relationship).count();
        assert_eq!(relationships, 1);
        assert_eq!(ed.diagram().views.len(), 3);
    }

    #[test]
    fn make_junction_on_other_selection_changes_nothing() {
        let mut ed = editor();
        two_tables(&mut ed);
        ed.drag("er-many", Pt::new(200.0, 220.0), Pt::new(600.0, 220.0));
        ed.make_junction();
        assert_eq!(ed.project.elements.values().filter(|e| e.kind == Kind::Entity).count(), 2);
        ed.undo();
        assert!(!ed.project.elements.values().any(|e| e.kind == Kind::Relationship));
    }

    #[test]
    fn toggling_primary_clears_nullable_and_column_details_apply() {
        let mut ed = editor();
        ed.click("entity", Pt::new(200.0, 200.0));
        ed.add_member(MemberKind::Attribute);
        ed.commit_edit();
        assert!(ed.table("Entity").attributes[1].nullable);
        ed.toggle_member(MemberKind::Attribute, 1, "primary");
        assert!(ed.table("Entity").attributes[1].primary && !ed.table("Entity").attributes[1].nullable);
        ed.toggle_member(MemberKind::Attribute, 1, "nullable");
        assert!(!ed.table("Entity").attributes[1].nullable);
        ed.inspect_column(Some(1));
        ed.set_field("column-type", "TEXT");
        ed.set_field("column-default", "x");
        ed.set_field("column-reference", "1");
        let column = &ed.table("Entity").attributes[1];
        assert_eq!((column.ty.as_str(), column.default.as_str()), ("TEXT", "x"));
        assert!(column.foreign && column.reference.is_some());
    }
}
