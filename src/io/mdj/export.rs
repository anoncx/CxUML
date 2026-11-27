use super::{diagram_type, line_code, ELEMENTS, MESSAGE_SORTS, PSEUDOSTATES};
use crate::geom::Pt;
use crate::model::text::{format_attribute, format_operation};
use crate::model::{
    new_id, Aggregation, Attribute, Diagram, DiagramKind, Element, End, Geom, Kind, Navigability, Operation, Project, View,
    Visibility,
};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

type Obj = Map<String, Value>;

fn r(id: &str) -> Value {
    json!({ "$ref": id })
}

fn put(o: &mut Obj, key: &str, v: impl Into<Value>) {
    o.insert(key.into(), v.into());
}

fn put_str(o: &mut Obj, key: &str, v: &str) {
    if !v.is_empty() {
        put(o, key, v);
    }
}

fn put_true(o: &mut Obj, key: &str, v: bool) {
    if v {
        put(o, key, true);
    }
}

fn put_visibility(o: &mut Obj, v: Visibility) {
    if v != Visibility::Public {
        put(o, "visibility", v.word());
    }
}

fn split_length(ty: &str) -> (&str, &str) {
    match (ty.strip_suffix(')'), ty.find('(')) {
        (Some(inner), Some(i)) => (ty[..i].trim_end(), &inner[i + 1..]),
        _ => (ty, ""),
    }
}

fn base(ty: &str, id: &str, parent: &str) -> Obj {
    let mut o = Obj::new();
    put(&mut o, "_type", ty);
    put(&mut o, "_id", id);
    put(&mut o, "_parent", r(parent));
    o
}

fn element_type(e: &Element, diagram: Option<DiagramKind>) -> &'static str {
    let state_machine = diagram == Some(DiagramKind::StateMachine);
    match e.kind {
        Kind::Initial | Kind::Fork | Kind::Join if state_machine => "UMLPseudostate",
        Kind::Note | Kind::Text | Kind::NoteLink => "",
        k => ELEMENTS.iter().find(|(x, _, _)| *x == k).map(|(_, t, _)| *t).unwrap_or("UMLClass"),
    }
}

fn view_type(e: &Element, diagram: DiagramKind) -> &'static str {
    match e.kind {
        Kind::Note => "UMLNoteView",
        Kind::Text => "UMLTextView",
        Kind::NoteLink => "UMLNoteLinkView",
        Kind::Initial | Kind::Fork | Kind::Join if diagram == DiagramKind::StateMachine => "UMLPseudostateView",
        k => ELEMENTS.iter().find(|(x, _, _)| *x == k).map(|(_, _, v)| *v).unwrap_or("UMLClassView"),
    }
}

fn reverse<'a>(table: &'a [(&'a str, Kind)], kind: Kind) -> Option<&'a str> {
    table.iter().find(|(_, k)| *k == kind).map(|(s, _)| *s)
}

fn font(size: f64, bold: bool) -> String {
    format!("Arial;{};{}", size, bold as u8)
}

struct Exporter<'a> {
    project: &'a Project,
    homes: HashMap<&'a str, DiagramKind>,
}

impl<'a> Exporter<'a> {
    fn attribute(&self, a: &Attribute, parent: &str, kind: Kind) -> Value {
        let ty = match kind {
            k if k.is_table() => "ERDColumn",
            Kind::Object => "UMLSlot",
            _ => "UMLAttribute",
        };
        let mut o = base(ty, &a.id, parent);
        put_str(&mut o, "name", &a.name);
        match kind {
            k if k.is_table() => {
                let (ty, length) = split_length(&a.ty);
                put_str(&mut o, "type", ty);
                put_str(&mut o, "length", length);
                put_str(&mut o, "documentation", &a.comment);
                put_true(&mut o, "primaryKey", a.primary);
                put_true(&mut o, "foreignKey", a.foreign);
                put_true(&mut o, "nullable", a.nullable);
                put_true(&mut o, "unique", a.unique);
                if let Some(target) = &a.reference {
                    put(&mut o, "referenceTo", r(target));
                }
            }
            Kind::Object => put_str(&mut o, "value", &a.default),
            _ => {
                put_visibility(&mut o, a.visibility);
                put_true(&mut o, "isStatic", a.is_static);
                put_true(&mut o, "isReadOnly", a.read_only);
                put_str(&mut o, "type", &a.ty);
                put_str(&mut o, "multiplicity", &a.multiplicity);
                put_str(&mut o, "defaultValue", &a.default);
            }
        }
        Value::Object(o)
    }

    fn operation(&self, op: &Operation, parent: &str) -> Value {
        let mut o = base("UMLOperation", &op.id, parent);
        put_str(&mut o, "name", &op.name);
        put_visibility(&mut o, op.visibility);
        put_true(&mut o, "isStatic", op.is_static);
        put_true(&mut o, "isAbstract", op.is_abstract);
        let mut params: Vec<Value> = op
            .params
            .iter()
            .map(|p| {
                let mut x = base("UMLParameter", &new_id(), &op.id);
                put_str(&mut x, "name", &p.name);
                put_str(&mut x, "type", &p.ty);
                put_str(&mut x, "defaultValue", &p.default);
                Value::Object(x)
            })
            .collect();
        if !op.ret.is_empty() {
            let mut x = base("UMLParameter", &new_id(), &op.id);
            put(&mut x, "type", op.ret.as_str());
            put(&mut x, "direction", "return");
            params.push(Value::Object(x));
        }
        if !params.is_empty() {
            put(&mut o, "parameters", params);
        }
        Value::Object(o)
    }

    fn end(&self, e: &Element, i: usize, reference: Option<&str>) -> Value {
        let end: &End = &e.ends[i];
        let er = e.kind == Kind::Relationship;
        let mut o = base(if er { "ERDRelationshipEnd" } else { "UMLAssociationEnd" }, &format!("{}-end{}", e.id, i + 1), &e.id);
        if let Some(target) = reference {
            put(&mut o, "reference", r(target));
        }
        put_str(&mut o, "name", &end.name);
        if er {
            put_str(&mut o, "cardinality", &end.multiplicity);
            return Value::Object(o);
        }
        put_visibility(&mut o, end.visibility);
        put_str(&mut o, "multiplicity", &end.multiplicity);
        match end.navigable {
            Navigability::Navigable => put(&mut o, "navigable", "navigable"),
            Navigability::NonNavigable => put(&mut o, "navigable", "nonnavigable"),
            Navigability::Unspecified => {}
        }
        match end.aggregation {
            Aggregation::Shared => put(&mut o, "aggregation", "shared"),
            Aggregation::Composite => put(&mut o, "aggregation", "composite"),
            Aggregation::None => {}
        }
        Value::Object(o)
    }

    fn element(&self, e: &Element, parent: &str) -> Option<Value> {
        let ty = element_type(e, self.homes.get(e.id.as_str()).copied());
        if ty.is_empty() {
            return None;
        }
        let mut o = base(ty, &e.id, parent);
        put_str(&mut o, "name", &e.name);
        put_str(&mut o, "stereotype", if e.kind == Kind::DbView && e.stereotype.is_empty() { "view" } else { &e.stereotype });
        put_visibility(&mut o, e.visibility);
        put_true(&mut o, "isAbstract", e.is_abstract);
        put_str(&mut o, "documentation", &e.documentation);
        put_true(&mut o, "identifying", e.identifying);
        if ty == "UMLPseudostate" {
            put(&mut o, "kind", reverse(PSEUDOSTATES, e.kind).unwrap_or("initial"));
        }
        if e.kind.is_message() {
            put(&mut o, "messageSort", reverse(MESSAGE_SORTS, e.kind).unwrap_or("synchCall"));
        }
        let key = match e.kind {
            k if k.is_table() => "columns",
            Kind::Object => "slots",
            _ => "attributes",
        };
        if !e.attributes.is_empty() {
            put(&mut o, key, e.attributes.iter().map(|a| self.attribute(a, &e.id, e.kind)).collect::<Vec<_>>());
        }
        if !e.operations.is_empty() {
            put(&mut o, "operations", e.operations.iter().map(|x| self.operation(x, &e.id)).collect::<Vec<_>>());
        }
        if !e.literals.is_empty() {
            let lits: Vec<Value> = e
                .literals
                .iter()
                .map(|l| {
                    let mut x = base("UMLEnumerationLiteral", &new_id(), &e.id);
                    put(&mut x, "name", l.as_str());
                    Value::Object(x)
                })
                .collect();
            put(&mut o, "literals", lits);
        }
        if matches!(e.kind, Kind::Association | Kind::Link | Kind::CommunicationPath | Kind::Relationship) {
            put(&mut o, "end1", self.end(e, 0, e.source.as_deref()));
            put(&mut o, "end2", self.end(e, 1, e.target.as_deref()));
        } else if e.kind.is_relation() {
            if let Some(s) = &e.source {
                put(&mut o, "source", r(s));
            }
            if let Some(t) = &e.target {
                put(&mut o, "target", r(t));
            }
        }
        let children: Vec<Value> = self
            .project
            .elements
            .values()
            .filter(|c| self.parent_of(c) == e.id)
            .filter_map(|c| self.element(c, &e.id))
            .chain(self.project.diagrams.iter().filter(|d| d.owner.as_deref() == Some(&e.id)).map(|d| self.diagram(d, &e.id)))
            .collect();
        if !children.is_empty() {
            put(&mut o, "ownedElements", children);
        }
        Some(Value::Object(o))
    }

    fn parent_of(&self, e: &Element) -> String {
        if e.kind.is_relation() {
            if let Some(s) = e.source.as_ref().filter(|s| self.project.element(s).is_some_and(|x| !x.kind.is_relation())) {
                return s.clone();
            }
        }
        e.owner.clone().unwrap_or_default()
    }

    fn label(&self, parent: &str, text: &str, size: f64, bold: bool, visible: bool) -> (String, Value) {
        let id = new_id();
        let mut o = base("LabelView", &id, parent);
        if !visible {
            put(&mut o, "visible", false);
        }
        put(&mut o, "font", font(size, bold));
        put_str(&mut o, "text", text);
        (id, Value::Object(o))
    }

    fn name_compartment(&self, view: &str, e: &Element, size: f64) -> (String, Value) {
        let id = new_id();
        let mut o = base("UMLNameCompartmentView", &id, view);
        put(&mut o, "model", r(&e.id));
        let stereo = !e.stereotype.is_empty();
        let labels = [
            ("stereotypeLabel", self.label(&id, &format!("«{}»", e.stereotype), size, false, stereo)),
            ("nameLabel", self.label(&id, &e.name, size, true, true)),
            ("namespaceLabel", self.label(&id, "", size, false, false)),
            ("propertyLabel", self.label(&id, "", size, false, false)),
        ];
        let mut subs = Vec::new();
        for (key, (lid, v)) in labels {
            put(&mut o, key, r(&lid));
            subs.push(v);
        }
        put(&mut o, "subViews", subs);
        put(&mut o, "font", font(size, false));
        (id, Value::Object(o))
    }

    fn compartment(&self, ty: &str, view: &str, e: &Element, items: Vec<(String, &str, String, bool, bool)>, size: f64) -> (String, Value) {
        let id = new_id();
        let mut o = base(ty, &id, view);
        put(&mut o, "model", r(&e.id));
        put(&mut o, "font", font(size, false));
        let subs: Vec<Value> = items
            .into_iter()
            .map(|(item_ty, model, text, hidden, underline)| {
                let mut s = base(&item_ty, &new_id(), &id);
                put(&mut s, "model", r(model));
                if hidden {
                    put(&mut s, "visible", false);
                }
                put(&mut s, "font", font(size, false));
                put_true(&mut s, "underline", underline);
                put(&mut s, "text", text);
                put(&mut s, "horizontalAlignment", 0);
                Value::Object(s)
            })
            .collect();
        if !subs.is_empty() {
            put(&mut o, "subViews", subs);
        }
        (id, Value::Object(o))
    }

    fn classifier_parts(&self, o: &mut Obj, v: &View, e: &Element) {
        let size = v.style.font_size;
        let hidden = |id: &str| v.style.hidden.iter().any(|h| h == id);
        let mut subs = Vec::new();
        let (name_id, name) = self.name_compartment(&v.id, e, size);
        put(o, "nameCompartment", r(&name_id));
        subs.push(name);
        let attrs = e
            .attributes
            .iter()
            .map(|a| ("UMLAttributeView".to_string(), a.id.as_str(), format_attribute(a, v.style.show_visibility), hidden(&a.id), a.is_static))
            .collect();
        let ops = e
            .operations
            .iter()
            .map(|x| {
                let text = format_operation(x, v.style.show_visibility, v.style.show_signature);
                ("UMLOperationView".to_string(), x.id.as_str(), text, hidden(&x.id), x.is_static)
            })
            .collect();
        for (key, ty, items) in [
            ("attributeCompartment", "UMLAttributeCompartmentView", attrs),
            ("operationCompartment", "UMLOperationCompartmentView", ops),
            ("receptionCompartment", "UMLReceptionCompartmentView", Vec::new()),
            ("templateParameterCompartment", "UMLTemplateParameterCompartmentView", Vec::new()),
        ] {
            let (id, c) = self.compartment(ty, &v.id, e, items, size);
            put(o, key, r(&id));
            subs.push(c);
        }
        if e.kind == Kind::Enumeration {
            let (id, c) = self.compartment("UMLEnumerationLiteralCompartmentView", &v.id, e, Vec::new(), size);
            put(o, "enumerationLiteralCompartment", r(&id));
            subs.push(c);
        }
        put(o, "subViews", subs);
        put_true(o, "suppressAttributes", !v.style.show_attributes);
        put_true(o, "suppressOperations", !v.style.show_operations);
        if !v.style.show_visibility {
            put(o, "showVisibility", false);
        }
        if !v.style.show_signature {
            put(o, "showOperationSignature", false);
        }
        if e.kind == Kind::Interface {
            put(o, "stereotypeDisplay", if v.style.icon { "icon" } else { "label" });
        }
    }

    fn view(&self, d: &Diagram, v: &View, route: Option<&Vec<Pt>>) -> Option<Value> {
        let e = self.project.element(&v.element)?;
        let mut o = base(view_type(e, d.kind), &v.id, &d.id);
        if !matches!(e.kind, Kind::Note | Kind::Text | Kind::NoteLink) {
            put(&mut o, "model", r(&e.id));
        }
        put(&mut o, "font", font(v.style.font_size, false));
        for (key, c) in [("fillColor", v.style.fill), ("lineColor", v.style.line), ("fontColor", v.style.text)] {
            if let Some(c) = c {
                put(&mut o, key, c.hex());
            }
        }
        match &v.geom {
            Geom::Node { rect } => {
                put(&mut o, "left", rect.x.round());
                put(&mut o, "top", rect.y.round());
                put(&mut o, "width", rect.w.round());
                put(&mut o, "height", rect.h.round());
                if matches!(e.kind, Kind::Note | Kind::Text) {
                    put(&mut o, "text", e.name.as_str());
                }
                if matches!(e.kind, Kind::Class | Kind::Interface | Kind::Enumeration | Kind::DataType) {
                    self.classifier_parts(&mut o, v, e);
                }
            }
            Geom::Edge { source, target, line, .. } => {
                put(&mut o, "tail", r(source));
                put(&mut o, "head", r(target));
                put(&mut o, "lineStyle", line_code(*line));
                if let Some(pts) = route {
                    let joined: Vec<String> = pts.iter().map(|p| format!("{}:{}", p.x.round(), p.y.round())).collect();
                    put(&mut o, "points", joined.join(";"));
                }
            }
        }
        Some(Value::Object(o))
    }

    fn diagram(&self, d: &Diagram, parent: &str) -> Value {
        let mut o = base(diagram_type(d.kind), &d.id, parent);
        put(&mut o, "name", d.name.as_str());
        if self.project.diagrams.first().is_some_and(|f| f.id == d.id) {
            put(&mut o, "defaultDiagram", true);
        }
        let routes: HashMap<String, Vec<Pt>> =
            crate::render::build(self.project, d).edges.into_iter().map(|h| (h.view, h.points)).collect();
        let views: Vec<Value> = d.views.iter().filter_map(|v| self.view(d, v, routes.get(&v.id))).collect();
        put(&mut o, "ownedViews", views);
        Value::Object(o)
    }
}

pub fn export(project: &Project) -> String {
    let mut homes = HashMap::new();
    for d in &project.diagrams {
        for v in &d.views {
            homes.entry(v.element.as_str()).or_insert(d.kind);
        }
    }
    let ex = Exporter { project, homes };
    let pid = new_id();
    let mid = new_id();
    let mut model = base("UMLModel", &mid, &pid);
    put(&mut model, "name", "Model");
    let mut owned: Vec<Value> = project.diagrams.iter().filter(|d| d.owner.is_none()).map(|d| ex.diagram(d, &mid)).collect();
    owned.extend(project.elements.values().filter(|e| ex.parent_of(e).is_empty()).filter_map(|e| ex.element(e, &mid)));
    put(&mut model, "ownedElements", owned);
    let root = json!({
        "_type": "Project",
        "_id": pid,
        "name": project.name,
        "ownedElements": [Value::Object(model)],
    });
    serde_json::to_string_pretty(&root).unwrap_or_default()
}
