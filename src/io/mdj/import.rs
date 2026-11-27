use super::{diagram_kind, kind_of_element, line_style, MESSAGE_SORTS, PSEUDOSTATES};
use crate::color::Color;
use crate::geom::{Pt, Rect};
use crate::model::{
    new_id, Aggregation, Attribute, Diagram, DiagramKind, Element, End, Geom, Id, Kind, LineStyle, Navigability, Operation,
    Param, Project, Style, View, Visibility,
};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

type Obj = Map<String, Value>;

fn text<'a>(o: &'a Obj, key: &str) -> &'a str {
    o.get(key).and_then(Value::as_str).unwrap_or("")
}

fn flag(o: &Obj, key: &str) -> Option<bool> {
    o.get(key).and_then(Value::as_bool)
}

fn number(o: &Obj, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn reference<'a>(o: &'a Obj, key: &str) -> Option<&'a str> {
    o.get(key)?.get("$ref")?.as_str()
}

fn objects<'a>(o: &'a Obj, key: &str) -> impl Iterator<Item = &'a Obj> {
    o.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object)
}

fn resolve_kind(o: &Obj) -> Option<Kind> {
    let ty = text(o, "_type");
    let lookup = |table: &[(&str, Kind)], key: &str, fallback: Kind| {
        table.iter().find(|(k, _)| *k == text(o, key)).map(|(_, v)| *v).unwrap_or(fallback)
    };
    match ty {
        "UMLPseudostate" => Some(lookup(PSEUDOSTATES, "kind", Kind::Initial)),
        "UMLMessage" => Some(lookup(MESSAGE_SORTS, "messageSort", Kind::MessageSync)),
        _ => kind_of_element(ty),
    }
}

fn parse_points(s: &str) -> Vec<Pt> {
    s.split(';')
        .filter_map(|p| {
            let (x, y) = p.split_once(':')?;
            Some(Pt::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect()
}

fn color(o: &Obj, key: &str, default: Color) -> Option<Color> {
    Color::parse(text(o, key)).filter(|c| *c != default)
}

struct Importer<'a> {
    index: HashMap<&'a str, &'a Obj>,
    project: Project,
    diagrams: Vec<(&'a Obj, DiagramKind, Option<Id>)>,
}

impl<'a> Importer<'a> {
    fn collect(&mut self, v: &'a Value) {
        match v {
            Value::Array(a) => a.iter().for_each(|x| self.collect(x)),
            Value::Object(o) => {
                if let Some(id) = o.get("_id").and_then(Value::as_str) {
                    self.index.insert(id, o);
                }
                o.iter().filter(|(k, _)| k.as_str() != "_parent").for_each(|(_, x)| self.collect(x));
            }
            _ => {}
        }
    }

    fn get(&self, id: Option<&str>) -> Option<&'a Obj> {
        id.and_then(|i| self.index.get(i).copied())
    }

    fn name_of(&self, v: Option<&Value>) -> String {
        match v {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Object(o)) => {
                self.get(o.get("$ref").and_then(Value::as_str)).map(|r| text(r, "name").to_string()).unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    fn walk(&mut self, v: &'a Value, owner: Option<Id>) {
        match v {
            Value::Array(a) => a.iter().for_each(|x| self.walk(x, owner.clone())),
            Value::Object(o) => {
                let mut owner = owner;
                if o.contains_key("_id") {
                    let ty = text(o, "_type");
                    if let Some(kind) = diagram_kind(ty) {
                        self.diagrams.push((o, kind, owner));
                        return;
                    }
                    let parent = self.get(reference(o, "_parent"));
                    let root_model = ty == "UMLModel" && parent.is_some_and(|p| text(p, "_type") == "Project");
                    if !root_model {
                        if let Some(kind) = resolve_kind(o) {
                            let e = self.element(o, kind, owner.clone());
                            if kind == Kind::Package {
                                owner = Some(e.id.clone());
                            }
                            self.project.add(e);
                        }
                    }
                }
                for (k, x) in o {
                    if k != "_parent" {
                        self.walk(x, owner.clone());
                    }
                }
            }
            _ => {}
        }
    }

    fn attribute(&self, o: &Obj) -> Attribute {
        Attribute {
            id: text(o, "_id").to_string(),
            name: text(o, "name").to_string(),
            ty: self.name_of(o.get("type")),
            visibility: Visibility::from_word(text(o, "visibility")),
            is_static: flag(o, "isStatic").unwrap_or(false),
            read_only: flag(o, "isReadOnly").unwrap_or(false),
            multiplicity: text(o, "multiplicity").to_string(),
            default: text(o, "defaultValue").to_string(),
            primary: flag(o, "primaryKey").unwrap_or(false),
            foreign: flag(o, "foreignKey").unwrap_or(false),
            ..Attribute::default()
        }
    }

    fn column(&self, o: &Obj) -> Attribute {
        let mut a = Attribute {
            nullable: flag(o, "nullable").unwrap_or(false),
            unique: flag(o, "unique").unwrap_or(false),
            reference: reference(o, "referenceTo").map(str::to_string),
            comment: text(o, "documentation").to_string(),
            ..self.attribute(o)
        };
        let length = match o.get("length") {
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        };
        if !length.is_empty() && length != "0" {
            a.ty = format!("{}({length})", a.ty);
        }
        a
    }

    fn operation(&self, o: &Obj) -> Operation {
        let mut op = Operation {
            id: text(o, "_id").to_string(),
            name: text(o, "name").to_string(),
            visibility: Visibility::from_word(text(o, "visibility")),
            is_static: flag(o, "isStatic").unwrap_or(false),
            is_abstract: flag(o, "isAbstract").unwrap_or(false),
            ..Operation::default()
        };
        for p in objects(o, "parameters") {
            let ty = self.name_of(p.get("type"));
            if text(p, "direction") == "return" {
                op.ret = ty;
            } else {
                op.params.push(Param { name: text(p, "name").into(), ty, default: text(p, "defaultValue").into() });
            }
        }
        op
    }

    fn end(&self, o: Option<&Obj>) -> (Option<Id>, End) {
        let Some(o) = o else { return (None, End::default()) };
        let navigable = match o.get("navigable") {
            Some(Value::String(s)) if s == "navigable" => Navigability::Navigable,
            Some(Value::String(s)) if s == "nonnavigable" => Navigability::NonNavigable,
            Some(Value::Bool(false)) => Navigability::NonNavigable,
            _ => Navigability::Unspecified,
        };
        let aggregation = match text(o, "aggregation") {
            "shared" => Aggregation::Shared,
            "composite" => Aggregation::Composite,
            _ => Aggregation::None,
        };
        let multiplicity = [text(o, "multiplicity"), text(o, "cardinality")].into_iter().find(|s| !s.is_empty()).unwrap_or("");
        let end = End {
            name: text(o, "name").to_string(),
            multiplicity: multiplicity.to_string(),
            navigable,
            aggregation,
            visibility: Visibility::from_word(text(o, "visibility")),
        };
        (reference(o, "reference").map(str::to_string), end)
    }

    fn element(&self, o: &'a Obj, kind: Kind, owner: Option<Id>) -> Element {
        let mut e = Element::new(kind);
        e.id = text(o, "_id").to_string();
        e.owner = owner;
        e.name = text(o, "name").to_string();
        e.stereotype = self.name_of(o.get("stereotype"));
        e.visibility = Visibility::from_word(text(o, "visibility"));
        e.is_abstract = flag(o, "isAbstract").unwrap_or(false);
        e.documentation = text(o, "documentation").to_string();
        e.identifying = flag(o, "identifying").unwrap_or(false);
        if kind == Kind::Entity && e.stereotype.eq_ignore_ascii_case("view") {
            e.kind = Kind::DbView;
            e.stereotype.clear();
        }
        e.attributes = objects(o, "attributes").map(|a| self.attribute(a)).collect();
        e.attributes.extend(objects(o, "columns").map(|c| self.column(c)));
        e.attributes.extend(objects(o, "slots").map(|s| Attribute {
            default: text(s, "value").to_string(),
            ..self.attribute(s)
        }));
        e.operations = objects(o, "operations").map(|p| self.operation(p)).collect();
        e.literals = objects(o, "literals").map(|l| text(l, "name").to_string()).collect();
        e.source = reference(o, "source").map(str::to_string);
        e.target = reference(o, "target").map(str::to_string);
        if o.contains_key("end1") || o.contains_key("end2") {
            let (s, a) = self.end(o.get("end1").and_then(Value::as_object));
            let (t, b) = self.end(o.get("end2").and_then(Value::as_object));
            let legacy = [o.get("end1"), o.get("end2")].iter().any(|x| x.and_then(|v| v.get("navigable")).is_some_and(Value::is_boolean));
            e.ends = [a, b];
            if legacy {
                let [x, y] = &mut e.ends;
                let (nx, ny) = (x.navigable, y.navigable);
                x.navigable = if ny == Navigability::NonNavigable && nx != Navigability::NonNavigable { Navigability::Navigable } else { Navigability::Unspecified };
                y.navigable = if nx == Navigability::NonNavigable && ny != Navigability::NonNavigable { Navigability::Navigable } else { Navigability::Unspecified };
            }
            e.source = s.or(e.source);
            e.target = t.or(e.target);
        }
        match kind {
            Kind::Lifeline => {
                let ty = self.get(reference(o, "represent")).map(|r| self.name_of(r.get("type"))).unwrap_or_default();
                if !ty.is_empty() {
                    e.name = format!("{}: {ty}", e.name);
                }
            }
            Kind::Object => {
                let class = self.name_of(o.get("classifier"));
                if !class.is_empty() {
                    e.name = format!("{}: {class}", e.name);
                }
            }
            Kind::Transition | Kind::ControlFlow | Kind::ObjectFlow => {
                let triggers: Vec<String> = objects(o, "triggers").map(|t| text(t, "name").to_string()).collect();
                let effects: Vec<String> = objects(o, "effects").map(|t| text(t, "name").to_string()).collect();
                let mut label = if triggers.is_empty() { e.name.clone() } else { triggers.join(", ") };
                let guard = text(o, "guard");
                if !guard.is_empty() {
                    label = format!("{label} [{guard}]").trim().to_string();
                }
                if !effects.is_empty() {
                    label = format!("{label} / {}", effects.join(", ")).trim().to_string();
                }
                e.name = label;
            }
            _ => {}
        }
        e
    }

    fn style(&self, v: &Obj, kind: Option<Kind>, element: Option<&Element>) -> Style {
        let mut s = Style {
            fill: color(v, "fillColor", Color::WHITE),
            line: color(v, "lineColor", Color::BLACK),
            text: color(v, "fontColor", Color::BLACK),
            ..Style::default()
        };
        if let Some(size) = text(v, "font").split(';').nth(1).and_then(|x| x.trim().parse::<f64>().ok()) {
            s.font_size = size;
        }
        s.show_attributes = !flag(v, "suppressAttributes").unwrap_or(false) && !flag(v, "suppressColumns").unwrap_or(false);
        s.show_operations = !flag(v, "suppressOperations").unwrap_or(false);
        s.show_visibility = flag(v, "showVisibility").unwrap_or(true);
        s.show_signature = flag(v, "showOperationSignature").unwrap_or(true);
        s.icon = kind == Some(Kind::Interface) && matches!(text(v, "stereotypeDisplay"), "" | "icon" | "icon-label");
        if let Some(e) = element {
            let members: HashSet<&str> = e.attributes.iter().map(|a| a.id.as_str()).chain(e.operations.iter().map(|o| o.id.as_str())).collect();
            let mut hidden = Vec::new();
            hidden_members(v, &members, &mut hidden);
            s.hidden = hidden;
        }
        s
    }

    fn node_rect(&self, v: &Obj) -> Rect {
        let mut r = Rect::new(
            number(v, "left").unwrap_or(0.0),
            number(v, "top").unwrap_or(0.0),
            number(v, "width").unwrap_or(0.0),
            number(v, "height").unwrap_or(0.0),
        );
        if let Some(part) = self.get(reference(v, "linePart")) {
            let bottom = number(part, "top").unwrap_or(0.0) + number(part, "height").unwrap_or(0.0);
            r.h = r.h.max(bottom - r.y);
        }
        r
    }

    fn diagram(&mut self, o: &'a Obj, kind: DiagramKind, owner: Option<Id>) -> Diagram {
        let mut d = Diagram::new(kind, text(o, "name"));
        d.id = text(o, "_id").to_string();
        d.owner = owner.filter(|id| self.project.element(id).is_some_and(|e| e.kind == Kind::Package));
        let mut views = Vec::new();
        collect_views(o.get("ownedViews"), &mut views);
        let mut nodes: HashSet<&str> = HashSet::new();
        for v in views.iter().copied().filter(|v| !v.contains_key("head")) {
            let ty = text(v, "_type");
            let id = text(v, "_id");
            let element = if ty.ends_with("NoteView") || ty.ends_with("TextView") || ty.ends_with("TextBoxView") {
                let mut e = Element::new(if ty.ends_with("NoteView") { Kind::Note } else { Kind::Text });
                e.name = text(v, "text").to_string();
                Some(self.project.add(e))
            } else {
                reference(v, "model").filter(|m| self.project.element(m).is_some_and(|e| !e.kind.is_relation())).map(str::to_string)
            };
            let Some(element) = element else { continue };
            let e = self.project.element(&element);
            let style = self.style(v, e.map(|e| e.kind), e);
            nodes.insert(id);
            d.views.push(View { id: id.into(), element, geom: Geom::Node { rect: self.node_rect(v) }, style });
        }
        for v in views.into_iter().filter(|v| v.contains_key("head")) {
            let ty = text(v, "_type");
            let (Some(tail), Some(head)) = (self.owner_view(reference(v, "tail"), &nodes), self.owner_view(reference(v, "head"), &nodes)) else {
                continue;
            };
            let element = if ty.ends_with("NoteLinkView") || ty.ends_with("ConstraintLinkView") {
                let element_of = |view: &str| d.view(view).map(|x| x.element.clone()).unwrap_or_default();
                self.project.add(Element::relation(Kind::NoteLink, &element_of(tail), &element_of(head)))
            } else {
                match reference(v, "model").filter(|m| self.project.element(m).is_some()) {
                    Some(m) => m.to_string(),
                    None => continue,
                }
            };
            let kind = self.project.element(&element).map(|e| e.kind).unwrap_or(Kind::Association);
            let raw = parse_points(text(v, "points"));
            let mut line = number(v, "lineStyle").map(|c| line_style(c as i64)).unwrap_or(LineStyle::Oblique);
            let points = if kind.is_message() {
                line = LineStyle::Oblique;
                raw.first().map(|p| vec![*p]).unwrap_or_default()
            } else if raw.len() > 2 {
                raw[1..raw.len() - 1].to_vec()
            } else if raw.len() == 2 && matches!(line, LineStyle::Rectilinear | LineStyle::Rounded) {
                vec![raw[0].lerp(raw[1], 0.5)]
            } else {
                Vec::new()
            };
            let style = self.style(v, Some(kind), None);
            d.views.push(View {
                id: text(v, "_id").into(),
                element,
                geom: Geom::Edge { source: tail.into(), target: head.into(), points, line },
                style,
            });
        }
        d
    }

    fn owner_view(&self, mut id: Option<&'a str>, nodes: &HashSet<&'a str>) -> Option<&'a str> {
        for _ in 0..8 {
            let cur = id?;
            if nodes.contains(cur) {
                return Some(cur);
            }
            id = self.get(Some(cur)).and_then(|o| reference(o, "_parent"));
        }
        None
    }
}

fn collect_views<'a>(v: Option<&'a Value>, out: &mut Vec<&'a Obj>) {
    match v {
        Some(Value::Array(a)) => a.iter().for_each(|x| collect_views(Some(x), out)),
        Some(Value::Object(o)) => {
            let ty = text(o, "_type");
            let is_view = ty.ends_with("View") && !ty.ends_with("CompartmentView") && !matches!(ty, "LabelView" | "EdgeLabelView" | "NodeLabelView");
            let is_part = ty.contains("Attribute") || ty.contains("Operation") || ty.contains("Literal") || ty.contains("Column") || ty.contains("LinePart");
            if is_view && !is_part && o.contains_key("_id") {
                out.push(o);
            }
            collect_views(o.get("subViews"), out);
        }
        _ => {}
    }
}

fn hidden_members(v: &Obj, members: &HashSet<&str>, out: &mut Vec<Id>) {
    for sub in objects(v, "subViews") {
        if flag(sub, "visible") == Some(false) {
            if let Some(m) = reference(sub, "model").filter(|m| members.contains(m)) {
                out.push(m.to_string());
            }
        }
        hidden_members(sub, members, out);
    }
}

pub fn import(json: &str) -> Result<Project, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| format!("not a valid StarUML file: {e}"))?;
    let obj = root.as_object().ok_or("not a valid StarUML file")?;
    let mut im = Importer { index: HashMap::new(), project: Project::default(), diagrams: Vec::new() };
    im.project.name = text(obj, "name").to_string();
    im.collect(&root);
    im.walk(&root, None);
    let pending = std::mem::take(&mut im.diagrams);
    let mut diagrams: Vec<(bool, Diagram)> = pending
        .into_iter()
        .map(|(o, kind, owner)| (flag(o, "defaultDiagram").unwrap_or(false), im.diagram(o, kind, owner)))
        .collect();
    diagrams.sort_by_key(|(default, _)| !default);
    im.project.diagrams = diagrams.into_iter().map(|(_, d)| d).collect();
    if im.project.diagrams.is_empty() {
        im.project.diagrams.push(Diagram::new(DiagramKind::Class, "Main"));
    }
    if im.project.name.is_empty() {
        im.project.name = "Untitled".into();
    }
    for d in &mut im.project.diagrams {
        if d.id.is_empty() {
            d.id = new_id();
        }
    }
    Ok(im.project)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"_type":"Project","_id":"P","name":"Demo","ownedElements":[{"_type":"UMLModel","_id":"M","_parent":{"$ref":"P"},"name":"Model","ownedElements":[
        {"_type":"UMLClassDiagram","_id":"D","_parent":{"$ref":"M"},"name":"Main","defaultDiagram":true,"ownedViews":[
            {"_type":"UMLClassView","_id":"VA","model":{"$ref":"A"},"left":10,"top":20,"width":150,"height":70,"font":"Arial;12;0"},
            {"_type":"UMLClassView","_id":"VB","model":{"$ref":"B"},"left":10,"top":200,"width":150,"height":70},
            {"_type":"UMLGeneralizationView","_id":"VG","model":{"$ref":"G"},"tail":{"$ref":"VB"},"head":{"$ref":"VA"},"lineStyle":1,"points":"85:200;85:90"}
        ]},
        {"_type":"UMLClass","_id":"A","name":"Tier","isAbstract":true,"operations":[{"_type":"UMLOperation","_id":"O","name":"gibLaut","isAbstract":true,"parameters":[{"_type":"UMLParameter","_id":"R","type":"string","direction":"return"}]}]},
        {"_type":"UMLClass","_id":"B","name":"Hund","ownedElements":[{"_type":"UMLGeneralization","_id":"G","source":{"$ref":"B"},"target":{"$ref":"A"}}]}
    ]}]}"#;

    #[test]
    fn imports_classes_and_generalization() {
        let p = import(SAMPLE).unwrap();
        assert_eq!(p.name, "Demo");
        assert_eq!(p.elements.len(), 3);
        let tier = p.element("A").unwrap();
        assert!(tier.is_abstract);
        assert_eq!(tier.operations[0].ret, "string");
        let d = &p.diagrams[0];
        assert_eq!(d.views.len(), 3);
        assert_eq!(d.view("VA").unwrap().style.font_size, 12.0);
        let Geom::Edge { source, target, points, line } = &d.view("VG").unwrap().geom else { panic!() };
        assert_eq!((source.as_str(), target.as_str()), ("VB", "VA"));
        assert_eq!(*line, LineStyle::Rectilinear);
        assert_eq!(points.len(), 1);
    }

    const ERD: &str = r#"{"_type":"Project","_id":"P","name":"Shop","ownedElements":[{"_type":"UMLModel","_id":"M","_parent":{"$ref":"P"},"name":"Model","ownedElements":[
        {"_type":"ERDEntity","_id":"C","name":"Customer","columns":[
            {"_type":"ERDColumn","_id":"CI","name":"id","type":"INTEGER","primaryKey":true},
            {"_type":"ERDColumn","_id":"CE","name":"email","type":"VARCHAR","length":"255","unique":true,"nullable":true,"documentation":"login"},
            {"_type":"ERDColumn","_id":"CP","name":"price","type":"DECIMAL","length":"10, 2"}]},
        {"_type":"ERDEntity","_id":"O","name":"Orders","stereotype":"view","columns":[
            {"_type":"ERDColumn","_id":"OC","name":"customer_id","type":"INTEGER","foreignKey":true,"referenceTo":{"$ref":"CI"}}]},
        {"_type":"ERDRelationship","_id":"R","identifying":true,
            "end1":{"_type":"ERDRelationshipEnd","_id":"E1","reference":{"$ref":"C"},"cardinality":"1"},
            "end2":{"_type":"ERDRelationshipEnd","_id":"E2","reference":{"$ref":"O"},"cardinality":"0..*"}}
    ]}]}"#;

    #[test]
    fn imports_er_columns_and_relationship() {
        let p = import(ERD).unwrap();
        let customer = p.element("C").unwrap();
        assert_eq!(customer.attributes[1].ty, "VARCHAR(255)");
        assert!(customer.attributes[1].unique && customer.attributes[1].nullable);
        assert_eq!(customer.attributes[1].comment, "login");
        assert_eq!(customer.attributes[2].ty, "DECIMAL(10, 2)");
        let orders = p.element("O").unwrap();
        assert_eq!(orders.kind, Kind::DbView);
        assert!(orders.stereotype.is_empty());
        assert_eq!(orders.attributes[0].reference.as_deref(), Some("CI"));
        assert!(p.element("R").unwrap().identifying);
    }

    #[test]
    fn er_model_survives_export_and_import() {
        let first = import(ERD).unwrap();
        let json = crate::io::mdj::export(&first);
        assert!(json.contains("\"length\": \"255\"") && json.contains("\"referenceTo\""));
        let second = import(&json).unwrap();
        assert_eq!(first.elements, second.elements);
    }
}
