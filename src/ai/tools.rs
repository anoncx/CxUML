use crate::editor::Editor;
use crate::export::{self, mermaid, Format};
use crate::geom::Rect;
use crate::model::er::{self, Cardinality};
use crate::model::text::{format_attribute, format_column_full, format_operation, parse_attribute, parse_column, parse_operation};
use crate::model::{
    new_id, Aggregation, Attribute, Diagram, DiagramKind, Element, Geom, Kind, LineStyle, Navigability, Operation, Project, RefAction,
    View,
};
use crate::sql::{self, Dialect};
use crate::{io, render};
use serde_json::{json, Value};
use std::path::PathBuf;

const NODE_KINDS: &str = "class, interface, enumeration, data-type, object, package, note, text, actor, use-case, subject, component, artifact, node, initial, activity-final, flow-final, action, object-node, decision, merge, fork, join, swimlane, state, final-state, choice, junction, history, lifeline, entity, terminator, process, flow-decision, input-output, document, predefined, connector, db-view";
const RELATION_KINDS: &str = "association, generalization, dependency, interface-realization, realization, include, extend, note-link, control-flow, object-flow, transition, message-sync, message-async, message-reply, message-create, communication-path, link, relationship, flow";
const REF_ACTIONS: &str = "no-action, restrict, cascade, set-null, set-default";
const DIAGRAM_KINDS: &str = "class, package, object, use-case, component, deployment, activity, state-machine, sequence, er, flowchart";

fn dialects() -> String {
    Dialect::ALL.map(Dialect::id).join(", ")
}

fn schema(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn string(desc: &str) -> Value {
    json!({ "type": "string", "description": desc })
}

fn number(desc: &str) -> Value {
    json!({ "type": "number", "description": desc })
}

fn strings(desc: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": desc })
}

pub fn list() -> Value {
    let element = string("Element id or exact element name");
    let diagram = string("Diagram id or name; defaults to the diagram that is open");
    json!([
        { "name": "get_project", "description": "Overview of the open project: name, file, diagrams and model elements.", "inputSchema": schema(json!({}), &[]) },
        { "name": "get_diagram", "description": "Every element and relation drawn on a diagram, with positions, members and relation ends.", "inputSchema": schema(json!({ "diagram": diagram }), &[]) },
        { "name": "get_selection", "description": "Elements the user currently has selected in CxUML.", "inputSchema": schema(json!({}), &[]) },
        { "name": "open_diagram", "description": "Switch the editor to a diagram.", "inputSchema": schema(json!({ "diagram": diagram }), &["diagram"]) },
        { "name": "rename_diagram", "description": "Rename a diagram.", "inputSchema": schema(json!({ "diagram": diagram, "name": string("New name") }), &["name"]) },
        { "name": "create_diagram", "description": "Create a new diagram and open it.", "inputSchema": schema(json!({ "kind": string(&format!("One of: {DIAGRAM_KINDS}")), "name": string("Diagram name") }), &["kind"]) },
        { "name": "add_element", "description": "Create a model element and place it on the open diagram. Members use UML text, e.g. \"-name: String\" and \"+area(scale: double): double\". Position is chosen automatically when x/y are omitted.", "inputSchema": schema(json!({
            "kind": string(&format!("One of: {NODE_KINDS}")),
            "name": string("Element name, or the text of a note"),
            "package": string("Package (id or name) that owns the element in the model tree"),
            "stereotype": string("Stereotype without guillemets"),
            "abstract": { "type": "boolean" },
            "attributes": strings("Attributes (or object slots \"name = value\")"),
            "columns": strings("Table columns for entity and db-view, e.g. \"id: INTEGER PK AI\", \"email: VARCHAR(255) UNIQUE\", \"note: TEXT NULL DEFAULT ''\", \"customer_id: INTEGER FK\". Flags: PK, FK, UNIQUE, NULL, NOT NULL, AI, DEFAULT x"),
            "comment": string("Documentation text (table comment)"),
            "operations": strings("Operations"),
            "literals": strings("Enumeration literals"),
            "x": number("Left position"), "y": number("Top position"), "width": number("Width"), "height": number("Height")
        }), &["kind"]) },
        { "name": "update_element", "description": "Change an element. Member lists replace the existing members entirely.", "inputSchema": schema(json!({
            "element": element.clone(), "name": string("New name"), "stereotype": string("Stereotype"), "abstract": { "type": "boolean" },
            "documentation": string("Documentation text"), "attributes": strings("Attributes"), "columns": strings("Table columns, same syntax as add_element"), "operations": strings("Operations"), "literals": strings("Literals")
        }), &["element"]) },
        { "name": "add_relation", "description": "Connect two elements on the open diagram. Elements not yet on the diagram are placed automatically. For ER relationships the multiplicities are cardinalities (1, 0..1, 1..*, 0..*); the foreign key column is added to the table at the many end and its name returned.", "inputSchema": schema(json!({
            "kind": string(&format!("One of: {RELATION_KINDS}")),
            "source": element.clone(), "target": element.clone(), "name": string("Relation label"),
            "source_role": string("Role name at the source end"), "target_role": string("Role name at the target end"),
            "source_multiplicity": string("e.g. 1, 0..1, 0..*, 1..*"), "target_multiplicity": string("e.g. 1, 0..1, 0..*, 1..*"),
            "navigable": string("source, target or both (associations)"), "aggregation": string("shared or composite, drawn at the source end"),
            "identifying": { "type": "boolean", "description": "ER relationship: the foreign key is part of the child's primary key (solid line)" },
            "on_delete": string(&format!("ER relationship referential action, one of: {REF_ACTIONS}")),
            "on_update": string(&format!("ER relationship referential action, one of: {REF_ACTIONS}")),
            "foreign_key": { "type": "boolean", "description": "ER relationship: add the foreign key column to the child table (default true)" },
            "junction": { "type": "boolean", "description": "ER many-to-many relationship: create a junction table instead of a direct line" }
        }), &["kind", "source", "target"]) },
        { "name": "add_columns", "description": "Append columns to a table (entity or db-view), e.g. \"id: INTEGER PK AI\" or \"email: VARCHAR(255) UNIQUE NULL\".", "inputSchema": schema(json!({
            "element": element.clone(), "columns": strings("Columns in the add_element column syntax")
        }), &["element", "columns"]) },
        { "name": "move_element", "description": "Move or resize an element on the open diagram.", "inputSchema": schema(json!({
            "element": element.clone(), "x": number("Left"), "y": number("Top"), "width": number("Width"), "height": number("Height")
        }), &["element"]) },
        { "name": "delete", "description": "Delete elements or relations (by id or name). from_model also removes them from every diagram.", "inputSchema": schema(json!({
            "elements": strings("Element or relation ids/names"), "from_model": { "type": "boolean" }
        }), &["elements"]) },
        { "name": "auto_layout", "description": "Arrange the open diagram in layers and reroute lines around classes.", "inputSchema": schema(json!({}), &[]) },
        { "name": "undo", "description": "Undo the last change.", "inputSchema": schema(json!({}), &[]) },
        { "name": "redo", "description": "Redo the last undone change.", "inputSchema": schema(json!({}), &[]) },
        { "name": "export_diagram", "description": "Export the open diagram in classic UML style.", "inputSchema": schema(json!({
            "path": string("Output file path"), "format": string("png, jpg, svg or pdf; defaults to the file extension")
        }), &["path"]) },
        { "name": "export_sql", "description": "Generate SQL DDL (CREATE TABLE, foreign keys, indexes) for the tables of an ER diagram. Returns the SQL, and writes it to path when given.", "inputSchema": schema(json!({
            "dialect": string(&format!("One of: {}; default postgres", dialects())), "diagram": diagram.clone(), "path": string("Optional .sql file to write")
        }), &[]) },
        { "name": "export_mermaid", "description": "Generate Mermaid code for a diagram, or a Markdown document with a mermaid block per diagram when all is true. Returns the text, and writes it to path when given; a .md path always gets Markdown.", "inputSchema": schema(json!({
            "diagram": diagram.clone(), "all": { "type": "boolean" }, "path": string("Optional .md or .mmd file to write")
        }), &[]) },
        { "name": "import_sql", "description": "Parse SQL DDL (CREATE TABLE, ALTER TABLE ADD FOREIGN KEY, CREATE INDEX, CREATE VIEW) into tables and relationships on a new auto-laid-out ER diagram, which becomes the open diagram. Returns counts and warnings.", "inputSchema": schema(json!({
            "sql": string("The SQL text; or pass path"), "path": string("A .sql file to read"),
            "dialect": string(&format!("One of: {}; tried in turn when omitted", dialects())), "diagram_name": string("Name of the new diagram")
        }), &[]) },
        { "name": "save_project", "description": "Save the project (.cxuml, or .mdj for StarUML). Without a path the current file is used.", "inputSchema": schema(json!({ "path": string("Target path") }), &[]) },
        { "name": "open_project", "description": "Open a .cxuml or StarUML .mdj project.", "inputSchema": schema(json!({ "path": string("Project file") }), &["path"]) },
        { "name": "new_project", "description": "Start a new empty project with one class diagram.", "inputSchema": schema(json!({ "name": string("Project name") }), &[]) }
    ])
}

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn num(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

fn list_of(args: &Value, key: &str) -> Option<Vec<String>> {
    args.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

fn flag(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

fn ref_action(args: &Value, key: &str) -> Result<RefAction, String> {
    text(args, key).map_or(Ok(RefAction::NoAction), |name| kind_of(name, REF_ACTIONS))
}

fn dialect_of(args: &Value) -> Result<Option<Dialect>, String> {
    text(args, "dialect")
        .map(|d| Dialect::from_id(d).ok_or(format!("unknown dialect \"{d}\"; use one of: {}", dialects())))
        .transpose()
}

fn kind_of<T: serde::de::DeserializeOwned>(name: &str, allowed: &str) -> Result<T, String> {
    serde_json::from_value(Value::String(name.trim().to_lowercase().replace([' ', '_'], "-")))
        .map_err(|_| format!("unknown kind \"{name}\"; use one of: {allowed}"))
}

fn find_element(p: &Project, r: &str) -> Result<String, String> {
    if p.element(r).is_some() {
        return Ok(r.to_string());
    }
    let matches: Vec<&Element> = p.elements.values().filter(|e| e.name == r).collect();
    match matches.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => Err(format!("no element named \"{r}\"")),
        _ => Err(format!("\"{r}\" is ambiguous; use one of the ids {:?}", matches.iter().map(|e| &e.id).collect::<Vec<_>>())),
    }
}

fn find_diagram(ed: &Editor, r: Option<&str>) -> Result<String, String> {
    match r {
        None => Ok(ed.diagram.clone()),
        Some(r) => ed
            .project
            .diagrams
            .iter()
            .find(|d| d.id == r || d.name == r)
            .map(|d| d.id.clone())
            .ok_or_else(|| format!("no diagram \"{r}\"")),
    }
}

fn members(e: &Element) -> Value {
    let attributes: Vec<String> =
        e.attributes.iter().map(|a| if e.kind.is_table() { format_column_full(a) } else { format_attribute(a, true) }).collect();
    json!({
        "attributes": attributes,
        "operations": e.operations.iter().map(|o| format_operation(o, true, true)).collect::<Vec<_>>(),
        "literals": e.literals,
    })
}

fn describe_diagram(ed: &Editor, id: &str) -> Result<Value, String> {
    let d = ed.project.diagram(id).ok_or("diagram not found")?;
    let scene = render::build(&ed.project, d);
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for v in &d.views {
        let Some(e) = ed.project.element(&v.element) else { continue };
        match &v.geom {
            Geom::Node { .. } => {
                let r = scene.nodes.iter().find(|n| n.view == v.id).map(|n| n.rect).unwrap_or_default();
                let mut node = json!({
                    "element": e.id, "kind": e.kind, "name": e.name,
                    "x": r.x.round(), "y": r.y.round(), "width": r.w.round(), "height": r.h.round(),
                });
                if !e.stereotype.is_empty() {
                    node["stereotype"] = json!(e.stereotype);
                }
                if e.is_abstract {
                    node["abstract"] = json!(true);
                }
                if e.kind.has_members() {
                    node["members"] = members(e);
                }
                nodes.push(node);
            }
            Geom::Edge { .. } => {
                let mut edge = json!({ "element": e.id, "kind": e.kind, "source": e.source, "target": e.target });
                if !e.name.is_empty() {
                    edge["name"] = json!(e.name);
                }
                if e.kind == Kind::Relationship {
                    edge["identifying"] = json!(e.identifying);
                    edge["on_delete"] = json!(e.on_delete.sql());
                    edge["on_update"] = json!(e.on_update.sql());
                }
                if e.ends.iter().any(|x| !x.name.is_empty() || !x.multiplicity.is_empty() || x.aggregation != Aggregation::None) {
                    edge["ends"] = json!(e.ends);
                }
                edges.push(edge);
            }
        }
    }
    Ok(json!({ "id": d.id, "name": d.name, "kind": d.kind, "nodes": nodes, "edges": edges }))
}

fn free_spot(ed: &Editor, w: f64, h: f64) -> Rect {
    let taken: Vec<Rect> = ed.scene.nodes.iter().map(|n| n.rect.inflate(40.0)).collect();
    let b = ed.scene.bounds;
    let (x0, y0) = if taken.is_empty() { (60.0, 60.0) } else { (b.x.max(0.0), b.y.max(0.0)) };
    let span = b.w.max(900.0);
    let mut y = y0;
    loop {
        let mut x = x0;
        while x <= x0 + span {
            let r = Rect::new(x, y, w, h);
            if !taken.iter().any(|t| t.intersects(&r)) {
                return r;
            }
            x += 40.0;
        }
        y += 40.0;
    }
}

fn place(ed: &mut Editor, element: &str) -> String {
    if let Some(v) = ed.diagram().view_of(element) {
        return v.id.clone();
    }
    let kind = ed.project.element(element).map(|e| e.kind).unwrap_or(Kind::Class);
    let (w, h) = kind.default_size();
    let rect = free_spot(ed, w, h);
    let view = View::node(element, rect);
    let id = view.id.clone();
    ed.diagram_mut().views.push(view);
    ed.rebuild();
    id
}

fn natural_rect(ed: &Editor, element: &str) -> Rect {
    let probe = Diagram { views: vec![View::node(element, Rect::new(0.0, 0.0, 1.0, 1.0))], ..ed.diagram().clone() };
    render::build(&ed.project, &probe).nodes.first().map(|n| n.rect).unwrap_or_default()
}

fn apply_members(e: &mut Element, args: &Value) {
    let columns = if e.kind.is_table() { list_of(args, "columns") } else { None };
    if let Some(list) = columns.or_else(|| list_of(args, "attributes")) {
        e.attributes = list
            .iter()
            .map(|t| {
                let base = Attribute { id: new_id(), ..Default::default() };
                if e.kind == Kind::Object {
                    let (n, v) = t.split_once('=').map(|(a, b)| (a.trim(), b.trim())).unwrap_or((t.trim(), ""));
                    Attribute { name: n.into(), default: v.into(), ..base }
                } else if e.kind.is_table() {
                    parse_column(t, &base)
                } else {
                    parse_attribute(t, &base)
                }
            })
            .collect();
    }
    if let Some(list) = list_of(args, "operations") {
        e.operations = list.iter().map(|t| parse_operation(t, &Operation { id: new_id(), ..Default::default() })).collect();
    }
    if let Some(list) = list_of(args, "literals") {
        e.literals = list;
    }
    if let Some(s) = text(args, "stereotype") {
        e.stereotype = s.trim_matches(['«', '»', '<', '>']).to_string();
    }
    if let Some(a) = args.get("abstract").and_then(Value::as_bool) {
        e.is_abstract = a;
    }
    if let Some(d) = text(args, "documentation").or_else(|| text(args, "comment")) {
        e.documentation = d.to_string();
    }
}

fn add_element(ed: &mut Editor, args: &Value) -> Result<Value, String> {
    let kind: Kind = kind_of(text(args, "kind").ok_or("kind is required")?, NODE_KINDS)?;
    if kind.is_relation() {
        return Err("that is a relation kind; use add_relation".into());
    }
    let owner = text(args, "package").map(|p| find_element(&ed.project, p)).transpose()?;
    ed.record();
    let mut e = Element::new(kind);
    e.owner = owner;
    if let Some(n) = text(args, "name") {
        e.name = n.to_string();
    }
    apply_members(&mut e, args);
    let id = ed.project.add(e);
    let natural = natural_rect(ed, &id);
    let (dw, dh) = kind.default_size();
    let w = num(args, "width").unwrap_or(natural.w.max(dw));
    let h = num(args, "height").unwrap_or(natural.h.max(dh));
    let rect = match (num(args, "x"), num(args, "y")) {
        (Some(x), Some(y)) => Rect::new(x, y, w, h),
        _ => free_spot(ed, w, h),
    };
    let view = View::node(&id, rect);
    let vid = view.id.clone();
    let d = ed.diagram_mut();
    if kind.is_container() {
        d.views.insert(0, view);
    } else {
        d.views.push(view);
    }
    ed.selection = vec![vid.clone()];
    ed.changed_model();
    Ok(json!({ "element": id, "view": vid, "x": rect.x, "y": rect.y }))
}

fn add_relation(ed: &mut Editor, args: &Value) -> Result<Value, String> {
    let kind: Kind = kind_of(text(args, "kind").ok_or("kind is required")?, RELATION_KINDS)?;
    if !kind.is_relation() {
        return Err("that is an element kind; use add_element".into());
    }
    let source = find_element(&ed.project, text(args, "source").ok_or("source is required")?)?;
    let target = find_element(&ed.project, text(args, "target").ok_or("target is required")?)?;
    ed.record();
    let sv = place(ed, &source);
    let tv = place(ed, &target);
    let mut e = Element::relation(kind, &source, &target);
    if let Some(n) = text(args, "name") {
        e.name = n.into();
    }
    if let Some(s) = text(args, "stereotype") {
        e.stereotype = s.into();
    }
    e.ends[0].name = text(args, "source_role").unwrap_or("").into();
    e.ends[1].name = text(args, "target_role").unwrap_or("").into();
    let multiplicity = |key: &str| {
        text(args, key).map(|m| if kind == Kind::Relationship { Cardinality::parse(m).as_str() } else { m }).unwrap_or("").to_string()
    };
    e.ends[0].multiplicity = multiplicity("source_multiplicity");
    e.ends[1].multiplicity = multiplicity("target_multiplicity");
    if kind == Kind::Relationship {
        e.identifying = flag(args, "identifying").unwrap_or(false);
        e.on_delete = ref_action(args, "on_delete")?;
        e.on_update = ref_action(args, "on_update")?;
    }
    match text(args, "navigable") {
        Some("source") => e.ends[0].navigable = Navigability::Navigable,
        Some("target") => e.ends[1].navigable = Navigability::Navigable,
        Some("both") => {
            e.ends[0].navigable = Navigability::Navigable;
            e.ends[1].navigable = Navigability::Navigable;
        }
        _ => {}
    }
    match text(args, "aggregation") {
        Some("shared") => e.ends[0].aggregation = Aggregation::Shared,
        Some("composite") => e.ends[0].aggregation = Aggregation::Composite,
        _ => {}
    }
    let id = ed.project.add(e);
    if flag(args, "junction").unwrap_or(false) {
        if let Some(result) = add_junction(ed, &id) {
            return Ok(result);
        }
    }
    let foreign_keys = if kind == Kind::Relationship && flag(args, "foreign_key").unwrap_or(true) {
        let added = er::link_foreign_key(&mut ed.project, &id);
        foreign_key_names(&ed.project, &id, &added)
    } else {
        Vec::new()
    };
    let line = match ed.diagram().kind {
        DiagramKind::UseCase | DiagramKind::StateMachine => LineStyle::Oblique,
        _ => LineStyle::Rectilinear,
    };
    let mut view = View::edge(&id, &sv, &tv, line);
    if kind.is_message() {
        let y = ed.diagram().views.iter().filter(|v| v.is_edge()).count() as f64 * 40.0;
        let top = ed.node_hit(&sv).map(|n| n.rect.y + 70.0).unwrap_or(100.0);
        if let Geom::Edge { points, .. } = &mut view.geom {
            points.push(crate::geom::Pt::new(0.0, top + y));
        }
    }
    let vid = view.id.clone();
    ed.diagram_mut().views.push(view);
    ed.changed_model();
    Ok(json!({ "element": id, "view": vid, "foreign_keys": foreign_keys }))
}

fn foreign_key_names(project: &Project, rel_id: &str, added: &[String]) -> Vec<String> {
    let Some(rel) = project.element(rel_id) else { return Vec::new() };
    let child = if er::child_end(rel) == 0 { &rel.source } else { &rel.target };
    let Some(table) = child.as_deref().and_then(|c| project.element(c)) else { return Vec::new() };
    table.attributes.iter().filter(|a| added.contains(&a.id)).map(|a| format!("{}.{}", table.name, a.name)).collect()
}

fn add_junction(ed: &mut Editor, rel_id: &str) -> Option<Value> {
    let (table, rels) = er::make_junction(&mut ed.project, rel_id)?;
    let parents: Vec<String> = rels.iter().filter_map(|r| ed.project.element(r)?.source.clone()).collect();
    let views: Vec<String> = parents.iter().filter_map(|p| Some(ed.diagram().view_of(p)?.id.clone())).collect();
    let [first, second] = views.as_slice() else { return None };
    let (a, b) = (ed.node_hit(first)?.rect.center(), ed.node_hit(second)?.rect.center());
    let size = natural_rect(ed, &table);
    let view = View::node(&table, Rect::new((a.x + b.x - size.w) / 2.0, (a.y + b.y - size.h) / 2.0, size.w, size.h));
    let junction_view = view.id.clone();
    let diagram = ed.diagram_mut();
    diagram.views.retain(|v| v.element != rel_id);
    diagram.views.push(view);
    for (rel, parent_view) in rels.iter().zip(&views) {
        diagram.views.push(View::edge(rel, parent_view, &junction_view, LineStyle::Rectilinear));
    }
    ed.selection = vec![junction_view.clone()];
    ed.changed_model();
    Some(json!({ "junction": table, "view": junction_view, "relationships": rels }))
}

fn update_element(ed: &mut Editor, args: &Value) -> Result<Value, String> {
    let id = find_element(&ed.project, text(args, "element").ok_or("element is required")?)?;
    ed.record();
    let e = ed.project.element_mut(&id).ok_or("element not found")?;
    if let Some(n) = text(args, "name") {
        e.name = n.into();
    }
    apply_members(e, args);
    let snapshot = members(e);
    ed.changed_model();
    Ok(json!({ "element": id, "members": snapshot }))
}

fn move_element(ed: &mut Editor, args: &Value) -> Result<Value, String> {
    let id = find_element(&ed.project, text(args, "element").ok_or("element is required")?)?;
    let view = ed.diagram().view_of(&id).map(|v| v.id.clone()).ok_or("element is not on the open diagram")?;
    ed.record();
    if let Some(r) = ed.diagram_mut().view_mut(&view).and_then(View::rect_mut) {
        r.x = num(args, "x").unwrap_or(r.x);
        r.y = num(args, "y").unwrap_or(r.y);
        r.w = num(args, "width").unwrap_or(r.w);
        r.h = num(args, "height").unwrap_or(r.h);
    }
    ed.changed_model();
    Ok(json!({ "element": id }))
}

fn delete(ed: &mut Editor, args: &Value) -> Result<Value, String> {
    let refs = list_of(args, "elements").ok_or("elements is required")?;
    let ids = refs.iter().map(|r| find_element(&ed.project, r)).collect::<Result<Vec<_>, _>>()?;
    if args.get("from_model").and_then(Value::as_bool).unwrap_or(false) {
        ed.delete_elements(ids.clone());
    } else {
        ed.selection = ed.diagram().views.iter().filter(|v| ids.contains(&v.element)).map(|v| v.id.clone()).collect();
        ed.delete_selection(false);
    }
    Ok(json!({ "deleted": ids }))
}

fn add_columns(ed: &mut Editor, args: &Value) -> Result<Value, String> {
    let id = find_element(&ed.project, text(args, "element").ok_or("element is required")?)?;
    let columns = list_of(args, "columns").ok_or("columns is required")?;
    if !ed.project.element(&id).is_some_and(|e| e.kind.is_table()) {
        return Err("add_columns works on entity and db-view elements".into());
    }
    ed.record();
    let e = ed.project.element_mut(&id).ok_or("element not found")?;
    e.attributes.extend(columns.iter().map(|c| parse_column(c, &Attribute { id: new_id(), nullable: true, ..Default::default() })));
    let snapshot = members(e);
    ed.changed_model();
    Ok(json!({ "element": id, "members": snapshot }))
}

fn export_sql(ed: &Editor, args: &Value) -> Result<Value, String> {
    let id = find_diagram(ed, text(args, "diagram"))?;
    let diagram = ed.project.diagram(&id).ok_or("diagram not found")?;
    if diagram.kind != DiagramKind::Er {
        return Err(format!("\"{}\" is not an ER diagram", diagram.name));
    }
    let sql = sql::export(&ed.project, &id, dialect_of(args)?.unwrap_or(Dialect::Postgres));
    let Some(path) = text(args, "path") else { return Ok(json!({ "sql": sql })) };
    require_sql_file(path)?;
    std::fs::write(path, &sql).map_err(|e| format!("could not write {path}: {e}"))?;
    Ok(json!({ "sql": sql, "written": path }))
}

fn export_mermaid(ed: &Editor, args: &Value) -> Result<Value, String> {
    let path = text(args, "path");
    let extension = path.map(|p| std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()));
    if let (Some(path), Some(extension)) = (path, &extension) {
        if !matches!(extension.as_deref(), Some("md" | "mmd")) {
            return Err(format!("{path} is not a .md or .mmd file"));
        }
    }
    let markdown = extension.flatten().as_deref() == Some("md");
    let text = if flag(args, "all").unwrap_or(false) {
        mermaid::export_markdown(&ed.project, &ed.project.diagrams.iter().collect::<Vec<_>>())
    } else {
        let id = find_diagram(ed, text(args, "diagram"))?;
        let diagram = ed.project.diagram(&id).ok_or("diagram not found")?;
        if markdown {
            mermaid::export_markdown(&ed.project, &[diagram])
        } else {
            mermaid::export(&ed.project, diagram)
        }
    };
    let Some(path) = path else { return Ok(json!({ "mermaid": text })) };
    std::fs::write(path, &text).map_err(|e| format!("could not write {path}: {e}"))?;
    Ok(json!({ "mermaid": text, "written": path }))
}

pub fn import_sql(ed: &mut Editor, sql: &str, dialect: Option<Dialect>, name: &str) -> Result<sql::Imported, String> {
    let mut project = ed.project.clone();
    let (imported, ids) = sql::import(&mut project, sql, dialect)?;
    if imported.tables == 0 {
        return Err("no CREATE TABLE statements found".into());
    }
    ed.record();
    ed.project = project;
    let (tables, relations): (Vec<&String>, Vec<&String>) =
        ids.iter().partition(|id| ed.project.element(id).is_some_and(|e| e.kind.is_table()));
    let mut diagram = Diagram::new(DiagramKind::Er, &ed.project.unique_diagram_name(name));
    diagram.views = tables.iter().map(|id| View::node(id, Rect::new(0.0, 0.0, 1.0, 1.0))).collect();
    let sizes: Vec<(String, Rect)> = render::build(&ed.project, &diagram).nodes.iter().map(|n| (n.view.clone(), n.rect)).collect();
    for (view, size) in sizes {
        if let Some(r) = diagram.view_mut(&view).and_then(View::rect_mut) {
            (r.w, r.h) = (size.w, size.h);
        }
    }
    for id in relations {
        let Some(rel) = ed.project.element(id) else { continue };
        let ends = [&rel.source, &rel.target].map(|end| end.as_deref().and_then(|e| diagram.view_of(e)).map(|v| v.id.clone()));
        if let [Some(source), Some(target)] = ends {
            diagram.views.push(View::edge(id, &source, &target, LineStyle::Rectilinear));
        }
    }
    let diagram_id = diagram.id.clone();
    ed.project.diagrams.push(diagram);
    ed.open_diagram(&diagram_id);
    ed.auto_layout();
    Ok(imported)
}

fn require_sql_file(path: &str) -> Result<(), String> {
    let sql = std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("sql"));
    if sql {
        Ok(())
    } else {
        Err(format!("{path} is not a .sql file"))
    }
}

fn import_sql_tool(ed: &mut Editor, args: &Value) -> Result<Value, String> {
    let sql = match (text(args, "sql"), text(args, "path")) {
        (Some(sql), _) => sql.to_string(),
        (None, Some(path)) => require_sql_file(path).and_then(|_| std::fs::read_to_string(path).map_err(|e| format!("could not read {path}: {e}")))?,
        (None, None) => return Err("pass sql or path".into()),
    };
    let imported = import_sql(ed, &sql, dialect_of(args)?, text(args, "diagram_name").unwrap_or("Database"))?;
    Ok(json!({ "diagram": ed.diagram, "tables": imported.tables, "relationships": imported.relationships, "warnings": imported.warnings }))
}

fn project_summary(ed: &Editor) -> Value {
    let elements: Vec<Value> = ed
        .project
        .elements
        .values()
        .filter(|e| e.kind.in_explorer())
        .map(|e| json!({ "id": e.id, "kind": e.kind, "name": e.name }))
        .collect();
    let diagrams: Vec<Value> = ed
        .project
        .diagrams
        .iter()
        .map(|d| json!({ "id": d.id, "name": d.name, "kind": d.kind, "open": d.id == ed.diagram, "views": d.views.len() }))
        .collect();
    json!({
        "name": ed.project.name,
        "file": ed.path.as_ref().map(|p| p.display().to_string()),
        "unsaved_changes": ed.dirty,
        "diagrams": diagrams,
        "elements": elements,
    })
}

pub fn call(ed: &mut Editor, tool: &str, args: &Value) -> Result<Value, String> {
    let args = if args.is_null() { &json!({}) } else { args };
    match tool {
        "get_project" => Ok(project_summary(ed)),
        "get_diagram" => {
            let id = find_diagram(ed, text(args, "diagram"))?;
            describe_diagram(ed, &id)
        }
        "get_selection" => {
            let selected: Vec<Value> = ed
                .selection
                .iter()
                .filter_map(|v| ed.element_of(v))
                .map(|e| json!({ "element": e.id, "kind": e.kind, "name": e.name }))
                .collect();
            Ok(json!({ "selection": selected }))
        }
        "rename_diagram" => {
            let id = find_diagram(ed, text(args, "diagram"))?;
            let name = text(args, "name").ok_or("name is required")?;
            ed.record();
            if let Some(d) = ed.project.diagrams.iter_mut().find(|d| d.id == id) {
                d.name = name.into();
            }
            ed.changed_model();
            Ok(json!({ "diagram": id, "name": name }))
        }
        "open_diagram" => {
            let id = find_diagram(ed, text(args, "diagram"))?;
            ed.open_diagram(&id);
            Ok(json!({ "open": id }))
        }
        "create_diagram" => {
            let kind: DiagramKind = kind_of(text(args, "kind").ok_or("kind is required")?, DIAGRAM_KINDS)?;
            ed.new_diagram(kind);
            if let Some(n) = text(args, "name") {
                ed.diagram_mut().name = n.into();
                ed.changed_model();
            }
            Ok(json!({ "diagram": ed.diagram }))
        }
        "add_element" => add_element(ed, args),
        "update_element" => update_element(ed, args),
        "add_relation" => add_relation(ed, args),
        "add_columns" => add_columns(ed, args),
        "export_sql" => export_sql(ed, args),
        "export_mermaid" => export_mermaid(ed, args),
        "import_sql" => import_sql_tool(ed, args),
        "move_element" => move_element(ed, args),
        "delete" => delete(ed, args),
        "auto_layout" => {
            ed.auto_layout();
            Ok(json!({ "ok": true }))
        }
        "undo" => {
            ed.undo();
            Ok(json!({ "ok": true }))
        }
        "redo" => {
            ed.redo();
            Ok(json!({ "ok": true }))
        }
        "export_diagram" => {
            let path = PathBuf::from(text(args, "path").ok_or("path is required")?);
            let ext = text(args, "format")
                .map(str::to_string)
                .or_else(|| path.extension().map(|e| e.to_string_lossy().to_lowercase()))
                .unwrap_or_else(|| "png".into());
            let format = Format::ALL
                .into_iter()
                .find(|f| f.extension() == ext || (ext == "jpeg" && *f == Format::Jpeg))
                .ok_or(format!("unsupported format {ext}"))?;
            export::write(&render::build(&ed.project, ed.diagram()), format, &path)?;
            Ok(json!({ "written": path.display().to_string() }))
        }
        "save_project" => {
            let path = text(args, "path").map(PathBuf::from).or_else(|| ed.path.clone()).ok_or("this project has no file yet; pass a path")?;
            io::save(&ed.project, &path)?;
            if !io::is_staruml(&path) {
                ed.path = Some(path.clone());
                ed.dirty = false;
            }
            ed.mark(crate::editor::flags::MODEL);
            Ok(json!({ "saved": path.display().to_string() }))
        }
        "open_project" => {
            let path = PathBuf::from(text(args, "path").ok_or("path is required")?);
            let project = io::load(&path)?;
            let native = !io::is_staruml(&path);
            ed.reset(project, native.then(|| path.clone()));
            Ok(project_summary(ed))
        }
        "new_project" => {
            ed.reset(Project::new(text(args, "name").unwrap_or("Untitled")), None);
            Ok(project_summary(ed))
        }
        other => Err(format!("unknown tool {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn er_editor() -> Editor {
        let mut ed = Editor::new(Project::new("Shop"), None);
        call(&mut ed, "create_diagram", &json!({ "kind": "er" })).unwrap();
        ed
    }

    fn add_table(ed: &mut Editor, name: &str, columns: &[&str]) {
        call(ed, "add_element", &json!({ "kind": "entity", "name": name, "columns": columns })).unwrap();
    }

    #[test]
    fn one_to_many_adds_foreign_key_column() {
        let mut ed = er_editor();
        add_table(&mut ed, "Customer", &["id: INTEGER PK AI", "name: VARCHAR(100)"]);
        add_table(&mut ed, "Order", &["id: INTEGER PK AI"]);
        let out = call(
            &mut ed,
            "add_relation",
            &json!({ "kind": "relationship", "source": "Customer", "target": "Order", "source_multiplicity": "1", "target_multiplicity": "0..*" }),
        )
        .unwrap();
        assert_eq!(out["foreign_keys"], json!(["Order.customer_id"]));
        let order = ed.project.elements.values().find(|e| e.name == "Order").unwrap();
        let fk = order.attributes.iter().find(|a| a.name == "customer_id").unwrap();
        assert!(fk.foreign && !fk.primary && fk.reference.is_some());
    }

    #[test]
    fn identifying_relationship_reports_flags_and_makes_fk_primary() {
        let mut ed = er_editor();
        add_table(&mut ed, "Customer", &["id: INTEGER PK"]);
        add_table(&mut ed, "Order", &["id: INTEGER PK"]);
        call(
            &mut ed,
            "add_relation",
            &json!({ "kind": "relationship", "source": "Customer", "target": "Order", "target_multiplicity": "1..*", "identifying": true, "on_delete": "cascade" }),
        )
        .unwrap();
        let diagram = call(&mut ed, "get_diagram", &json!({})).unwrap();
        let edge = &diagram["edges"][0];
        assert_eq!(edge["identifying"], true);
        assert_eq!(edge["on_delete"], "CASCADE");
        let order = ed.project.elements.values().find(|e| e.name == "Order").unwrap();
        assert!(order.attributes.iter().any(|a| a.name == "customer_id" && a.primary));
        assert!(call(&mut ed, "add_relation", &json!({ "kind": "relationship", "source": "Customer", "target": "Order", "on_delete": "nope" })).is_err());
    }

    #[test]
    fn many_to_many_with_junction_creates_table_and_two_relationships() {
        let mut ed = er_editor();
        add_table(&mut ed, "Student", &["id: INTEGER PK"]);
        add_table(&mut ed, "Course", &["id: INTEGER PK"]);
        let out = call(
            &mut ed,
            "add_relation",
            &json!({ "kind": "relationship", "source": "Student", "target": "Course", "source_multiplicity": "0..*", "target_multiplicity": "0..*", "junction": true }),
        )
        .unwrap();
        assert_eq!(out["relationships"].as_array().unwrap().len(), 2);
        let diagram = call(&mut ed, "get_diagram", &json!({})).unwrap();
        assert_eq!(diagram["nodes"].as_array().unwrap().len(), 3);
        assert_eq!(diagram["edges"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn add_columns_appends_and_rejects_classes() {
        let mut ed = er_editor();
        add_table(&mut ed, "Customer", &["id: INTEGER PK"]);
        let out = call(&mut ed, "add_columns", &json!({ "element": "Customer", "columns": ["email: VARCHAR(255) UNIQUE"] })).unwrap();
        assert_eq!(out["members"]["attributes"], json!(["id: INTEGER PK", "email: VARCHAR(255) UNIQUE NULL"]));
        call(&mut ed, "add_element", &json!({ "kind": "class", "name": "Plain" })).unwrap();
        assert!(call(&mut ed, "add_columns", &json!({ "element": "Plain", "columns": ["x"] })).is_err());
    }

    #[test]
    fn export_sql_writes_create_table_with_foreign_key() {
        let mut ed = er_editor();
        add_table(&mut ed, "Customer", &["id: INTEGER PK AI"]);
        add_table(&mut ed, "Order", &["id: INTEGER PK AI"]);
        call(&mut ed, "add_relation", &json!({ "kind": "relationship", "source": "Customer", "target": "Order", "target_multiplicity": "0..*" })).unwrap();
        let sql = call(&mut ed, "export_sql", &json!({ "dialect": "mysql" })).unwrap()["sql"].as_str().unwrap().to_string();
        assert!(sql.contains("CREATE TABLE"), "{sql}");
        assert!(sql.contains("FOREIGN KEY"), "{sql}");
        assert!(sql.contains("`customer_id`"), "{sql}");
        assert!(call(&mut ed, "export_sql", &json!({ "dialect": "oracle" })).is_err());
    }

    #[test]
    fn export_sql_refuses_non_er_diagram() {
        let mut ed = Editor::new(Project::new("Plain"), None);
        assert!(call(&mut ed, "export_sql", &json!({})).is_err());
    }

    #[test]
    fn export_mermaid_returns_one_diagram_or_markdown_for_all() {
        let mut ed = er_editor();
        add_table(&mut ed, "user", &["id INTEGER PK"]);
        let one = call(&mut ed, "export_mermaid", &json!({})).unwrap()["mermaid"].as_str().unwrap().to_string();
        assert!(one.starts_with("erDiagram\n    user {\n        INTEGER id PK\n"));
        let all = call(&mut ed, "export_mermaid", &json!({ "all": true })).unwrap()["mermaid"].as_str().unwrap().to_string();
        assert_eq!(all.matches("```mermaid").count(), ed.project.diagrams.len());
        assert!(call(&mut ed, "export_mermaid", &json!({ "diagram": "missing" })).is_err());
        assert!(call(&mut ed, "export_mermaid", &json!({ "path": "/tmp/notes.txt" })).is_err());
        assert!(call(&mut ed, "export_mermaid", &json!({ "path": "/tmp/no-extension" })).is_err());
    }

    #[test]
    fn import_sql_builds_er_diagram_with_relationships() {
        let mut ed = Editor::new(Project::new("Empty"), None);
        let sql = "CREATE TABLE customer (id INTEGER PRIMARY KEY, name VARCHAR(50) NOT NULL);
                   CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customer(id));";
        let out = call(&mut ed, "import_sql", &json!({ "sql": sql, "dialect": "postgres", "diagram_name": "Shop DB" })).unwrap();
        assert_eq!((out["tables"].as_u64(), out["relationships"].as_u64()), (Some(2), Some(1)));
        assert_eq!(ed.diagram().name, "Shop DB");
        assert_eq!(ed.diagram().kind, DiagramKind::Er);
        let views = &ed.diagram().views;
        assert_eq!(views.iter().filter(|v| !v.is_edge()).count(), 2);
        assert_eq!(views.iter().filter(|v| v.is_edge()).count(), 1);
        ed.undo();
        ed.undo();
        assert_eq!(ed.project.diagrams.len(), 1);
    }

    #[test]
    fn import_sql_without_tables_changes_nothing() {
        let mut ed = Editor::new(Project::new("Empty"), None);
        assert!(call(&mut ed, "import_sql", &json!({ "sql": "SELECT 1;" })).is_err());
        assert_eq!(ed.project.diagrams.len(), 1);
        assert!(call(&mut ed, "import_sql", &json!({})).is_err());
    }
}
