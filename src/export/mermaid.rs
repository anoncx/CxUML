use crate::geom::Rect;
use crate::model::er::Cardinality;
use crate::model::text::{format_attribute, format_operation, format_slot};
use crate::model::{Aggregation, Diagram, DiagramKind, Element, End, Geom, Kind, Navigability, Project, Style, View};
use std::collections::HashSet;

const RESERVED: &[&str] = &[
    "end", "graph", "flowchart", "subgraph", "style", "class", "classdef", "click", "linkstyle", "default", "direction",
    "state", "note", "namespace", "participant", "actor", "as", "create", "destroy", "loop", "alt", "else", "opt", "par",
    "and", "rect", "critical", "break", "box", "autonumber", "link", "links", "call", "href", "callback",
];

struct Node<'a> {
    id: String,
    element: &'a Element,
    view: &'a View,
    rect: Rect,
}

struct Edge<'a> {
    element: &'a Element,
    view: &'a View,
    source: usize,
    target: usize,
}

struct Drawn<'a> {
    nodes: Vec<Node<'a>>,
    edges: Vec<Edge<'a>>,
}

impl<'a> Drawn<'a> {
    fn new(project: &'a Project, diagram: &'a Diagram) -> Self {
        let mut taken = HashSet::new();
        let nodes: Vec<Node> = diagram
            .views
            .iter()
            .filter_map(|view| {
                let rect = view.rect()?;
                let element = project.element(&view.element)?;
                let name = if element.name.is_empty() { element.kind.label() } else { &element.name };
                Some(Node { id: mermaid_id(name, &mut taken), element, view, rect })
            })
            .collect();
        let index = |view_id: &str| nodes.iter().position(|n| n.view.id == view_id);
        let edges = diagram
            .views
            .iter()
            .filter_map(|view| {
                let (source, target) = view.ends()?;
                Some(Edge { element: project.element(&view.element)?, view, source: index(source)?, target: index(target)? })
            })
            .collect();
        Self { nodes, edges }
    }

    fn parents(&self, is_container: impl Fn(&Element) -> bool) -> Vec<Option<usize>> {
        let area = |r: &Rect| r.w * r.h;
        self.nodes
            .iter()
            .map(|node| {
                self.nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| is_container(c.element) && area(&c.rect) > area(&node.rect) && c.rect.contains_rect(&node.rect))
                    .min_by(|(_, a), (_, b)| area(&a.rect).total_cmp(&area(&b.rect)))
                    .map(|(j, _)| j)
            })
            .collect()
    }

    fn linked_notes(&self) -> Vec<(&Node<'a>, &Node<'a>)> {
        self.edges
            .iter()
            .filter(|e| e.element.kind == Kind::NoteLink)
            .filter_map(|e| {
                let (a, b) = (&self.nodes[e.source], &self.nodes[e.target]);
                match (is_note(a.element), is_note(b.element)) {
                    (true, false) => Some((a, b)),
                    (false, true) => Some((b, a)),
                    _ => None,
                }
            })
            .collect()
    }
}

pub fn export(project: &Project, diagram: &Diagram) -> String {
    let drawn = Drawn::new(project, diagram);
    match diagram.kind {
        DiagramKind::Class | DiagramKind::Object => class_diagram(&drawn),
        DiagramKind::Er => er_diagram(&drawn),
        DiagramKind::StateMachine => state_diagram(&drawn),
        DiagramKind::Sequence => sequence_diagram(&drawn),
        DiagramKind::Flowchart | DiagramKind::Activity => flowchart(&drawn, "TD"),
        DiagramKind::UseCase | DiagramKind::Component | DiagramKind::Deployment | DiagramKind::Package => flowchart(&drawn, "LR"),
    }
}

pub fn export_markdown(project: &Project, diagrams: &[&Diagram]) -> String {
    let mut out = format!("# {}\n", one_line(&project.name));
    for diagram in diagrams {
        out.push_str(&format!("\n## {}\n\n```mermaid\n{}```\n", one_line(&diagram.name), export(project, diagram)));
    }
    out
}

fn word(text: &str, keep: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if keep(c) {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

fn mermaid_id(name: &str, taken: &mut HashSet<String>) -> String {
    let mut base: String = word(name, |c| c.is_ascii_alphanumeric()).chars().take(32).collect();
    if !base.starts_with(|c: char| c.is_ascii_alphabetic()) {
        base.insert(0, 'n');
    }
    let mut id = base.clone();
    for i in 2.. {
        if !taken.contains(&id) && !RESERVED.contains(&id.to_ascii_lowercase().as_str()) {
            break;
        }
        id = format!("{base}_{i}");
    }
    taken.insert(id.clone());
    id
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn plain(text: &str) -> String {
    one_line(text).replace(';', "#59;").replace('%', "#37;")
}

fn plain_lines(text: &str) -> String {
    text.trim().lines().map(plain).collect::<Vec<_>>().join("<br>")
}

fn quoted(text: &str) -> String {
    let lines: Vec<String> = text.trim().lines().map(one_line).collect();
    format!("\"{}\"", lines.join("<br>").replace('"', "#quot;").replace('%', "#37;"))
}

fn is_note(e: &Element) -> bool {
    matches!(e.kind, Kind::Note | Kind::Text)
}

fn class_diagram(d: &Drawn) -> String {
    let parents = d.parents(|e| e.kind == Kind::Package);
    let is_class = |i: usize| !is_note(d.nodes[i].element) && !parents.contains(&Some(i));
    let mut out = String::from("classDiagram\n");
    for i in (0..d.nodes.len()).filter(|&i| is_class(i) && parents[i].is_none()) {
        class_block(&mut out, &d.nodes[i], "    ");
    }
    for (p, package) in d.nodes.iter().enumerate() {
        let members: Vec<usize> = (0..d.nodes.len()).filter(|&i| parents[i] == Some(p) && is_class(i)).collect();
        if members.is_empty() {
            continue;
        }
        out.push_str(&format!("    namespace {} {{\n", package.id));
        for i in members {
            class_block(&mut out, &d.nodes[i], "        ");
        }
        out.push_str("    }\n");
    }
    for edge in &d.edges {
        let namespace = |i: usize| parents.contains(&Some(i));
        if namespace(edge.source) || namespace(edge.target) {
            continue;
        }
        if let Some(line) = class_relation(d, edge) {
            out.push_str(&format!("    {line}\n"));
        }
    }
    let linked = d.linked_notes();
    for (note, target) in &linked {
        out.push_str(&format!("    note for {} {}\n", target.id, quoted(&note.element.name)));
    }
    for node in d.nodes.iter().filter(|n| is_note(n.element) && !linked.iter().any(|(note, _)| note.view.id == n.view.id)) {
        out.push_str(&format!("    note {}\n", quoted(&node.element.name)));
    }
    out
}

fn class_block(out: &mut String, node: &Node, indent: &str) {
    let e = node.element;
    let label = if e.name == node.id { String::new() } else { format!("[{}]", quoted(&e.display_name())) };
    let lines = class_lines(e, &node.view.style);
    if lines.is_empty() {
        out.push_str(&format!("{indent}class {}{label}\n", node.id));
        return;
    }
    out.push_str(&format!("{indent}class {}{label} {{\n", node.id));
    for line in lines {
        out.push_str(&format!("{indent}    {line}\n"));
    }
    out.push_str(&format!("{indent}}}\n"));
}

fn class_lines(e: &Element, style: &Style) -> Vec<String> {
    let stereotype = match e.shown_stereotype() {
        "" if e.is_abstract => "abstract".to_string(),
        "" if !e.kind.has_members() => e.kind.label().to_lowercase(),
        s => s.to_string(),
    };
    let mut lines = Vec::new();
    if !stereotype.is_empty() {
        lines.push(format!("<<{}>>", member_text(&stereotype)));
    }
    lines.extend(e.literals.iter().map(|l| member_text(l)));

    let visible = |id: &str| !style.hidden.iter().any(|h| h == id);
    let slots = matches!(e.kind, Kind::Object | Kind::Entity | Kind::DbView);
    if slots || style.show_attributes {
        for a in e.attributes.iter().filter(|a| visible(&a.id)) {
            let mut text = if e.kind == Kind::Object { format_slot(a) } else { format_attribute(a, style.show_visibility) };
            if a.is_static {
                text.push('$');
            }
            lines.push(member_text(&text));
        }
    }
    if style.show_operations && !slots {
        for o in e.operations.iter().filter(|o| visible(&o.id)) {
            let mut text = format_operation(o, style.show_visibility, style.show_signature);
            if let Some(head) = text.strip_suffix(&format!("): {}", o.ret)).filter(|_| !o.ret.is_empty()) {
                text = format!("{head}) {}", o.ret);
            }
            if o.is_abstract {
                text.push('*');
            } else if o.is_static {
                text.push('$');
            }
            lines.push(member_text(&text));
        }
    }
    lines
}

fn member_text(text: &str) -> String {
    one_line(text).replace('{', "«").replace('}', "»").replace('%', "#37;")
}

fn class_relation(d: &Drawn, edge: &Edge) -> Option<String> {
    let e = edge.element;
    let arrow = match e.kind {
        Kind::NoteLink => return None,
        Kind::Generalization => "--|>".to_string(),
        Kind::InterfaceRealization | Kind::Realization => "..|>".to_string(),
        Kind::Dependency | Kind::Include | Kind::Extend => "..>".to_string(),
        Kind::Association | Kind::Link | Kind::CommunicationPath => {
            format!("{}--{}", end_marker(&e.ends[0], "<"), end_marker(&e.ends[1], ">"))
        }
        _ => "-->".to_string(),
    };
    let multiplicity = |end: &End| (!end.multiplicity.is_empty()).then(|| quoted(&end.multiplicity));
    let parts: Vec<String> = [
        Some(d.nodes[edge.source].id.clone()),
        multiplicity(&e.ends[0]),
        Some(arrow),
        multiplicity(&e.ends[1]),
        Some(d.nodes[edge.target].id.clone()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut line = parts.join(" ");
    if !e.name.trim().is_empty() {
        line.push_str(&format!(" : {}", plain(&e.name)));
    }
    Some(line)
}

fn end_marker(end: &End, arrow: &'static str) -> &'static str {
    match (end.aggregation, end.navigable) {
        (Aggregation::Composite, _) => "*",
        (Aggregation::Shared, _) => "o",
        (Aggregation::None, Navigability::Navigable) => arrow,
        _ => "",
    }
}

fn er_diagram(d: &Drawn) -> String {
    let mut out = String::from("erDiagram\n");
    for node in d.nodes.iter().filter(|n| n.element.kind.is_table()) {
        let e = node.element;
        let label = if e.name == node.id { String::new() } else { format!("[{}]", quoted(&e.display_name())) };
        let style = &node.view.style;
        let columns: Vec<String> = e
            .attributes
            .iter()
            .filter(|a| !style.hidden.contains(&a.id) && (!style.keys_only || a.primary || a.foreign))
            .map(|a| {
                let ty = er_word(&a.ty);
                let ty = if ty.is_empty() { "untyped".to_string() } else { ty };
                let keys: Vec<&str> = [(a.primary, "PK"), (a.foreign, "FK"), (a.unique && !a.primary, "UK")]
                    .into_iter()
                    .filter_map(|(on, key)| on.then_some(key))
                    .collect();
                let mut line = format!("{ty} {}", er_word(&a.name));
                if !keys.is_empty() {
                    line.push_str(&format!(" {}", keys.join(", ")));
                }
                let renamed = (ty != a.ty.trim() && !a.ty.trim().is_empty()).then(|| one_line(&a.ty));
                let comment: Vec<String> = renamed.into_iter().chain((!a.comment.trim().is_empty()).then(|| one_line(&a.comment))).collect();
                if !comment.is_empty() {
                    line.push_str(&format!(" {}", quoted(&comment.join("; "))));
                }
                line
            })
            .collect();
        if columns.is_empty() {
            out.push_str(&format!("    {}{label}\n", node.id));
            continue;
        }
        out.push_str(&format!("    {}{label} {{\n", node.id));
        for column in columns {
            out.push_str(&format!("        {column}\n"));
        }
        out.push_str("    }\n");
    }
    for edge in d.edges.iter().filter(|e| e.element.kind == Kind::Relationship) {
        let (source, target) = (&d.nodes[edge.source], &d.nodes[edge.target]);
        if !source.element.kind.is_table() || !target.element.kind.is_table() {
            continue;
        }
        let e = edge.element;
        let card = |i: usize| Cardinality::parse(&e.ends[i].multiplicity);
        let left = match card(0) {
            Cardinality::One => "||",
            Cardinality::ZeroOne => "|o",
            Cardinality::OneMany => "}|",
            Cardinality::ZeroMany => "}o",
        };
        let right = match card(1) {
            Cardinality::One => "||",
            Cardinality::ZeroOne => "o|",
            Cardinality::OneMany => "|{",
            Cardinality::ZeroMany => "o{",
        };
        let line = if e.identifying { "--" } else { ".." };
        out.push_str(&format!("    {} {left}{line}{right} {} : {}\n", source.id, target.id, quoted(&e.name)));
    }
    out
}

fn er_word(text: &str) -> String {
    let mut out = word(text.trim(), |c| c.is_ascii_alphanumeric() || "_-()[]".contains(c));
    if out.starts_with(|c: char| !c.is_ascii_alphabetic()) {
        out.insert(0, '_');
    }
    out
}

fn is_pseudo_state(e: &Element) -> bool {
    matches!(e.kind, Kind::Initial | Kind::FinalState | Kind::ActivityFinal)
}

fn state_diagram(d: &Drawn) -> String {
    let parents = d.parents(|e| e.kind == Kind::State);
    let mut out = String::from("stateDiagram-v2\n");
    state_scope(&mut out, d, &parents, None, 1);
    for (note, target) in d.linked_notes() {
        if is_pseudo_state(target.element) {
            continue;
        }
        out.push_str(&format!("    note right of {} : {}\n", target.id, plain_lines(&note.element.name)));
    }
    out
}

fn state_scope(out: &mut String, d: &Drawn, parents: &[Option<usize>], scope: Option<usize>, depth: usize) {
    let indent = "    ".repeat(depth);
    let composite = |i: usize| (0..d.nodes.len()).any(|j| parents[j] == Some(i) && !is_note(d.nodes[j].element));
    let shown = |(i, n): &(usize, &Node)| parents[*i] == scope && !is_note(n.element) && !is_pseudo_state(n.element);
    for (i, node) in d.nodes.iter().enumerate().filter(shown) {
        let marker = match node.element.kind {
            Kind::Choice | Kind::Junction | Kind::Decision | Kind::Merge => Some("choice"),
            Kind::Fork => Some("fork"),
            Kind::Join => Some("join"),
            _ => None,
        };
        if let Some(marker) = marker {
            out.push_str(&format!("{indent}state {} <<{marker}>>\n", node.id));
            continue;
        }
        let label = if node.element.kind == Kind::History { "H".to_string() } else { node.element.display_name() };
        out.push_str(&format!("{indent}state {} as {}", quoted(&label), node.id));
        if !composite(i) {
            out.push('\n');
            continue;
        }
        out.push_str(" {\n");
        state_scope(out, d, parents, Some(i), depth + 1);
        out.push_str(&format!("{indent}}}\n"));
    }

    let pseudo = |i: usize| is_pseudo_state(d.nodes[i].element);
    let end = |i: usize| if pseudo(i) { "[*]".to_string() } else { d.nodes[i].id.clone() };
    for edge in d.edges.iter().filter(|e| e.element.kind != Kind::NoteLink) {
        let edge_scope = [edge.source, edge.target].into_iter().find(|&i| pseudo(i)).and_then(|i| parents[i]);
        if edge_scope != scope {
            continue;
        }
        out.push_str(&format!("{indent}{} --> {}", end(edge.source), end(edge.target)));
        if !edge.element.name.trim().is_empty() {
            out.push_str(&format!(" : {}", plain(&edge.element.name)));
        }
        out.push('\n');
    }
}

fn sequence_diagram(d: &Drawn) -> String {
    let mut participants: Vec<usize> =
        (0..d.nodes.len()).filter(|&i| matches!(d.nodes[i].element.kind, Kind::Lifeline | Kind::Actor)).collect();
    participants.sort_by(|&a, &b| d.nodes[a].rect.x.total_cmp(&d.nodes[b].rect.x));
    let declare = |i: usize| {
        let node = &d.nodes[i];
        let keyword = if node.element.kind == Kind::Actor { "actor" } else { "participant" };
        format!("{keyword} {} as {}", node.id, plain(&node.element.display_name()))
    };

    let height = |edge: &Edge| match &edge.view.geom {
        Geom::Edge { points, .. } if !points.is_empty() => points[0].y,
        _ => d.nodes[edge.source].rect.y.max(d.nodes[edge.target].rect.y),
    };
    let mut events: Vec<(f64, String)> = Vec::new();
    let mut created = HashSet::new();
    for edge in d.edges.iter().filter(|e| e.element.kind.is_message()) {
        let e = edge.element;
        let arrow = match e.kind {
            Kind::MessageAsync => "-)",
            Kind::MessageReply => "-->>",
            _ => "->>",
        };
        let (source, target) = (&d.nodes[edge.source], &d.nodes[edge.target]);
        let mut text = format!("{}{arrow}{}:", source.id, target.id);
        if !e.name.trim().is_empty() {
            text.push_str(&format!(" {}", plain(&e.name)));
        }
        if e.kind == Kind::MessageCreate && participants.contains(&edge.target) && created.insert(edge.target) {
            text = format!("create {}\n    {text}", declare(edge.target));
        }
        events.push((height(edge), text));
    }
    for (note, target) in d.linked_notes() {
        events.push((note.rect.y, format!("note over {}: {}", target.id, plain_lines(&note.element.name))));
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut out = String::from("sequenceDiagram\n");
    for &i in participants.iter().filter(|i| !created.contains(*i)) {
        out.push_str(&format!("    {}\n", declare(i)));
    }
    for (_, text) in events {
        out.push_str(&format!("    {text}\n"));
    }
    out
}

fn flowchart(d: &Drawn, direction: &str) -> String {
    let parents = d.parents(|e| e.kind.is_container());
    let mut out = format!("flowchart {direction}\n");
    flow_scope(&mut out, d, &parents, None, 1);
    for edge in &d.edges {
        let e = edge.element;
        let arrow = match e.kind {
            Kind::NoteLink => "-.-",
            Kind::Dependency | Kind::Realization | Kind::InterfaceRealization | Kind::Include | Kind::Extend => "-.->",
            Kind::Association | Kind::Link | Kind::CommunicationPath if e.ends[1].navigable != Navigability::Navigable => "---",
            _ => "-->",
        };
        let label = match e.kind {
            Kind::Include => "«include»".to_string(),
            Kind::Extend => "«extend»".to_string(),
            _ if !e.stereotype.is_empty() => format!("«{}» {}", e.stereotype, e.name),
            _ => e.name.clone(),
        };
        let label = if label.trim().is_empty() { String::new() } else { format!("|{}|", quoted(&label)) };
        out.push_str(&format!("    {} {arrow}{label} {}\n", d.nodes[edge.source].id, d.nodes[edge.target].id));
    }
    out
}

fn flow_scope(out: &mut String, d: &Drawn, parents: &[Option<usize>], scope: Option<usize>, depth: usize) {
    let indent = "    ".repeat(depth);
    for (i, node) in d.nodes.iter().enumerate().filter(|(i, _)| parents[*i] == scope) {
        if !parents.contains(&Some(i)) {
            out.push_str(&format!("{indent}{}{}\n", node.id, flow_shape(node.element)));
            continue;
        }
        out.push_str(&format!("{indent}subgraph {}[{}]\n", node.id, quoted(&flow_label(node.element))));
        flow_scope(out, d, parents, Some(i), depth + 1);
        out.push_str(&format!("{indent}end\n"));
    }
}

fn flow_label(e: &Element) -> String {
    let stereotype = match (e.shown_stereotype(), e.kind) {
        ("", Kind::Actor | Kind::Component | Kind::Node) => e.kind.label().to_lowercase(),
        (s, _) => s.to_string(),
    };
    if stereotype.is_empty() {
        e.display_name()
    } else {
        format!("«{stereotype}»\n{}", e.display_name())
    }
}

fn flow_shape(e: &Element) -> String {
    let label = quoted(&flow_label(e));
    match e.kind {
        Kind::Initial => "@{ shape: sm-circ }".into(),
        Kind::ActivityFinal | Kind::FinalState => "@{ shape: fr-circ }".into(),
        Kind::FlowFinal => "@{ shape: cross-circ }".into(),
        Kind::Fork | Kind::Join => "@{ shape: fork }".into(),
        Kind::Junction => "@{ shape: f-circ }".into(),
        Kind::Decision | Kind::Merge | Kind::Choice => "{\" \"}".into(),
        Kind::History => "((\"H\"))".into(),
        Kind::FlowDecision => format!("{{{label}}}"),
        Kind::Terminator | Kind::UseCase => format!("([{label}])"),
        Kind::InputOutput => format!("[/{label}/]"),
        Kind::Predefined => format!("[[{label}]]"),
        Kind::Connector | Kind::Interface => format!("(({label}))"),
        Kind::Action | Kind::State => format!("({label})"),
        Kind::Document => format!("@{{ shape: doc, label: {label} }}"),
        Kind::Note => format!("@{{ shape: brace, label: {label} }}"),
        Kind::Text => format!("@{{ shape: text, label: {label} }}"),
        _ => format!("[{label}]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::text::{parse_attribute, parse_column, parse_operation};
    use crate::model::{new_id, Attribute, Operation};

    struct Sketch {
        project: Project,
        diagram: Diagram,
    }

    impl Sketch {
        fn new(kind: DiagramKind) -> Self {
            Sketch { project: Project::new("Shop"), diagram: Diagram::new(kind, "Main") }
        }

        fn node(&mut self, element: Element, rect: Rect) -> String {
            let id = self.project.add(element);
            let view = View::node(&id, rect);
            let view_id = view.id.clone();
            self.diagram.views.push(view);
            view_id
        }

        fn named(&mut self, kind: Kind, name: &str, x: f64, y: f64) -> String {
            let mut e = Element::new(kind);
            e.name = name.into();
            self.node(e, Rect::new(x, y, 100.0, 40.0))
        }

        fn edge(&mut self, mut element: Element, source: &str, target: &str) -> String {
            let element_of = |view: &str| self.diagram.view(view).unwrap().element.clone();
            element.source = Some(element_of(source));
            element.target = Some(element_of(target));
            let id = self.project.add(element);
            let view = View::edge(&id, source, target, Default::default());
            let view_id = view.id.clone();
            self.diagram.views.push(view);
            view_id
        }

        fn link(&mut self, kind: Kind, name: &str, source: &str, target: &str) -> String {
            let mut e = Element::new(kind);
            e.name = name.into();
            self.edge(e, source, target)
        }

        fn export(&self) -> String {
            export(&self.project, &self.diagram)
        }
    }

    #[test]
    fn ids_are_sanitized_unique_and_avoid_keywords() {
        let mut taken = HashSet::new();
        assert_eq!(mermaid_id("Order Service", &mut taken), "Order_Service");
        assert_eq!(mermaid_id("Order-Service", &mut taken), "Order_Service_2");
        assert_eq!(mermaid_id("end", &mut taken), "end_2");
        assert_eq!(mermaid_id("3rd party", &mut taken), "n3rd_party");
        assert_eq!(mermaid_id("Übersicht", &mut taken), "bersicht");
        assert_eq!(mermaid_id("", &mut taken), "n");
    }

    #[test]
    fn unquoted_text_escapes_statement_separator_and_comment_marker() {
        assert_eq!(plain("ok;  done %% x"), "ok#59; done #37;#37; x");
    }

    #[test]
    fn state_note_text_cannot_close_the_note_early() {
        let mut s = Sketch::new(DiagramKind::StateMachine);
        let idle = s.named(Kind::State, "Idle", 0.0, 0.0);
        let note = s.named(Kind::Note, "first\nend note\nIdle --> Evil", 300.0, 0.0);
        s.link(Kind::NoteLink, "", &note, &idle);

        assert_eq!(
            s.export(),
            "stateDiagram-v2\n    state \"Idle\" as Idle\n    note right of Idle : first<br>end note<br>Idle --> Evil\n"
        );
    }

    #[test]
    fn labels_escape_quotes_and_newlines() {
        assert_eq!(quoted("say \"hi\"\nnow "), "\"say #quot;hi#quot;<br>now\"");
    }

    #[test]
    fn class_diagram_with_members_relations_and_notes() {
        let mut s = Sketch::new(DiagramKind::Class);
        let mut shape = Element::new(Kind::Interface);
        shape.name = "Shape".into();
        shape.operations.push(Operation { id: new_id(), ..parse_operation("+area(scale: double): double", &Operation::default()) });
        let shape = s.node(shape, Rect::new(0.0, 0.0, 100.0, 60.0));
        let mut circle = Element::new(Kind::Class);
        circle.name = "Round Circle".into();
        circle.attributes.push(Attribute { id: new_id(), is_static: true, ..parse_attribute("-radius: double {readOnly}", &Attribute::default()) });
        let circle = s.node(circle, Rect::new(0.0, 200.0, 100.0, 60.0));
        let canvas = s.named(Kind::Class, "Canvas", 300.0, 0.0);
        let note = s.named(Kind::Note, "Keep \"pure\"", 300.0, 200.0);
        s.link(Kind::InterfaceRealization, "", &circle, &shape);
        let mut owns = Element::new(Kind::Association);
        owns.name = "draws".into();
        owns.ends[0].aggregation = Aggregation::Composite;
        owns.ends[0].multiplicity = "1".into();
        owns.ends[1].navigable = Navigability::Navigable;
        owns.ends[1].multiplicity = "0..*".into();
        s.edge(owns, &canvas, &shape);
        s.link(Kind::NoteLink, "", &note, &canvas);

        assert_eq!(
            s.export(),
            "classDiagram
    class Shape {
        <<interface>>
        +area(scale: double) double
    }
    class Round_Circle[\"Round Circle\"] {
        -radius: double «readOnly»$
    }
    class Canvas
    Round_Circle ..|> Shape
    Canvas \"1\" *--> \"0..*\" Shape : draws
    note for Canvas \"Keep #quot;pure#quot;\"
"
        );
    }

    #[test]
    fn classes_inside_a_package_become_a_namespace() {
        let mut s = Sketch::new(DiagramKind::Class);
        let mut package = Element::new(Kind::Package);
        package.name = "billing".into();
        s.node(package, Rect::new(0.0, 0.0, 400.0, 300.0));
        s.named(Kind::Class, "Invoice", 20.0, 40.0);
        s.named(Kind::Package, "empty", 500.0, 0.0);

        assert_eq!(
            s.export(),
            "classDiagram
    class empty {
        <<package>>
    }
    namespace billing {
        class Invoice
    }
"
        );
    }

    #[test]
    fn er_diagram_rewrites_types_mermaid_cannot_parse() {
        let mut s = Sketch::new(DiagramKind::Er);
        let mut user = Element::new(Kind::Entity);
        user.name = "user".into();
        user.attributes = ["id INTEGER PK", "email VARCHAR(255) UNIQUE"]
            .iter()
            .map(|c| Attribute { id: new_id(), ..parse_column(c, &Attribute::default()) })
            .collect();
        let user = s.node(user, Rect::new(0.0, 0.0, 100.0, 60.0));
        let mut order = Element::new(Kind::Entity);
        order.name = "Order Line".into();
        order.attributes = ["total DECIMAL(10, 2)", "user_id INTEGER FK"]
            .iter()
            .map(|c| Attribute { id: new_id(), ..parse_column(c, &Attribute::default()) })
            .collect();
        let order = s.node(order, Rect::new(300.0, 0.0, 100.0, 60.0));
        let mut places = Element::new(Kind::Relationship);
        places.name = "places".into();
        places.identifying = true;
        places.ends[0].multiplicity = "1".into();
        places.ends[1].multiplicity = "0..*".into();
        s.edge(places, &user, &order);

        assert_eq!(
            s.export(),
            "erDiagram
    user {
        INTEGER id PK
        VARCHAR(255) email UK
    }
    Order_Line[\"Order Line\"] {
        DECIMAL(10_2) total \"DECIMAL(10, 2)\"
        INTEGER user_id FK
    }
    user ||--o{ Order_Line : \"places\"
"
        );
    }

    #[test]
    fn state_diagram_nests_composite_states_and_scopes_pseudo_states() {
        let mut s = Sketch::new(DiagramKind::StateMachine);
        let start = s.node(Element::new(Kind::Initial), Rect::new(0.0, 0.0, 20.0, 20.0));
        let idle = s.named(Kind::State, "Idle", 0.0, 100.0);
        let mut busy = Element::new(Kind::State);
        busy.name = "Busy".into();
        let busy = s.node(busy, Rect::new(200.0, 0.0, 300.0, 300.0));
        let inner_start = s.node(Element::new(Kind::Initial), Rect::new(220.0, 40.0, 20.0, 20.0));
        let work = s.named(Kind::State, "Work", 250.0, 100.0);
        let check = s.node(Element::new(Kind::Choice), Rect::new(600.0, 0.0, 36.0, 36.0));
        s.link(Kind::Transition, "", &start, &idle);
        s.link(Kind::Transition, "go", &idle, &busy);
        s.link(Kind::Transition, "", &inner_start, &work);
        s.link(Kind::Transition, "", &busy, &check);

        assert_eq!(
            s.export(),
            "stateDiagram-v2
    state \"Idle\" as Idle
    state \"Busy\" as Busy {
        state \"Work\" as Work
        [*] --> Work
    }
    state Choice <<choice>>
    [*] --> Idle
    Idle --> Busy : go
    Busy --> Choice
"
        );
    }

    #[test]
    fn sequence_orders_participants_by_x_and_messages_by_y() {
        let mut s = Sketch::new(DiagramKind::Sequence);
        let api = s.named(Kind::Lifeline, "Api", 300.0, 0.0);
        let user = s.named(Kind::Actor, "User", 0.0, 0.0);
        let db = s.named(Kind::Lifeline, "Db", 600.0, 100.0);
        let reply = s.link(Kind::MessageReply, "ok", &api, &user);
        let call = s.link(Kind::MessageSync, "save", &user, &api);
        let create = s.link(Kind::MessageCreate, "open", &api, &db);
        for (view, y) in [(reply, 300.0), (call, 100.0), (create, 200.0)] {
            if let Some(Geom::Edge { points, .. }) = s.diagram.view_mut(&view).map(|v| &mut v.geom) {
                points.push(crate::geom::Pt::new(0.0, y));
            }
        }

        assert_eq!(
            s.export(),
            "sequenceDiagram
    actor User as User
    participant Api as Api
    User->>Api: save
    create participant Db as Db
    Api->>Db: open
    Api-->>User: ok
"
        );
    }

    #[test]
    fn flowchart_uses_shapes_subgraphs_and_labels() {
        let mut s = Sketch::new(DiagramKind::Activity);
        let mut lane = Element::new(Kind::Swimlane);
        lane.name = "Customer".into();
        s.node(lane, Rect::new(0.0, 0.0, 300.0, 400.0));
        let start = s.node(Element::new(Kind::Initial), Rect::new(10.0, 10.0, 20.0, 20.0));
        let pay = s.named(Kind::Action, "Pay", 10.0, 100.0);
        let check = s.node(Element::new(Kind::Decision), Rect::new(500.0, 0.0, 36.0, 36.0));
        let end = s.node(Element::new(Kind::ActivityFinal), Rect::new(500.0, 100.0, 20.0, 20.0));
        s.link(Kind::ControlFlow, "", &start, &pay);
        s.link(Kind::ControlFlow, "", &pay, &check);
        s.link(Kind::ControlFlow, "[paid]", &check, &end);

        assert_eq!(
            s.export(),
            "flowchart TD
    subgraph Customer[\"Customer\"]
        Initial@{ shape: sm-circ }
        Pay(\"Pay\")
    end
    Decision{\" \"}
    Final@{ shape: fr-circ }
    Initial --> Pay
    Pay --> Decision
    Decision -->|\"[paid]\"| Final
"
        );
    }

    #[test]
    fn use_case_marks_include_and_actor() {
        let mut s = Sketch::new(DiagramKind::UseCase);
        let customer = s.named(Kind::Actor, "Customer", 0.0, 0.0);
        let buy = s.named(Kind::UseCase, "Buy", 200.0, 0.0);
        let login = s.named(Kind::UseCase, "Log in", 400.0, 0.0);
        s.link(Kind::Association, "", &customer, &buy);
        s.link(Kind::Include, "", &buy, &login);

        assert_eq!(
            s.export(),
            "flowchart LR
    Customer[\"«actor»<br>Customer\"]
    Buy([\"Buy\"])
    Log_in([\"Log in\"])
    Customer --- Buy
    Buy -.->|\"«include»\"| Log_in
"
        );
    }

    #[test]
    fn markdown_wraps_each_diagram_in_a_fence() {
        let project = Project::new("Shop");
        let diagrams: Vec<&Diagram> = project.diagrams.iter().collect();
        assert_eq!(export_markdown(&project, &diagrams), "# Shop\n\n## Main\n\n```mermaid\nclassDiagram\n```\n");
    }
}
