use crate::model::{Aggregation, DiagramKind, Element, Kind, Navigability};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub icon: &'static str,
}

const fn t(id: &'static str, label: &'static str, kind: Kind, icon: &'static str) -> Tool {
    Tool { id, label, kind, icon }
}

pub const SELECT_ICON: &str = "M6 3l12 8.5-5.5 1.2L15.5 19l-2.6 1.2-3-6.4L6 17.5z";

const CIRCLE: &str = "M6 12a6 6 0 1 0 12 0a6 6 0 1 0 -12 0";
const ROUNDED: &str = "M7 6h10a4 4 0 0 1 4 4v4a4 4 0 0 1 -4 4H7a4 4 0 0 1 -4 -4v-4a4 4 0 0 1 4 -4z";
const DIAMOND: &str = "M12 3l9 9-9 9-9-9z";
const BAR: &str = "M3 10.5h18v3H3z";

const CLASS: Tool = t("class", "Class", Kind::Class, "M4 5h16v14H4zM4 9.5h16M4 14h16");
const INTERFACE: Tool = t("interface", "Interface", Kind::Interface, "M9 7.5a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M12 10.5V20");
const ENUMERATION: Tool = t("enumeration", "Enumeration", Kind::Enumeration, "M4 5h16v14H4zM4 9.5h16M7.5 13h6M7.5 16h6");
const DATATYPE: Tool = t("datatype", "Data Type", Kind::DataType, "M4 6h16v12H4zM8 10h8M8 14h5");
const PACKAGE: Tool = t("package", "Package", Kind::Package, "M3 8h18v12H3zM3 8V5h7l1 3");
const NOTE: Tool = t("note", "Note", Kind::Note, "M5 4h10l4 4v12H5zM15 4v4h4");
const TEXT: Tool = t("text", "Text", Kind::Text, "M5 6h14M12 6v13");
const OBJECT: Tool = t("object", "Object", Kind::Object, "M4 6h16v12H4zM7.5 11h9M7.5 13h9");
const ACTOR: Tool = t("actor", "Actor", Kind::Actor, "M9.5 5.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0M12 8v7M7 10.5h10M8 21l4-6 4 6");
const USECASE: Tool = t("usecase", "Use Case", Kind::UseCase, "M3 12a9 5.5 0 1 0 18 0a9 5.5 0 1 0 -18 0");
const SUBJECT: Tool = t("subject", "Subject", Kind::Subject, "M4 3h16v18H4zM8.5 7h7");
const COMPONENT: Tool = t("component", "Component", Kind::Component, "M7 4h13v16H7zM4 8h6v3H4zM4 13h6v3H4z");
const ARTIFACT: Tool = t("artifact", "Artifact", Kind::Artifact, "M6 3h9l4 4v14H6zM15 3v4h4");
const NODE: Tool = t("node", "Node", Kind::Node, "M3 8l4-4h14v12l-4 4H3zM3 8h14v12M17 8l4-4");
const INITIAL: Tool = t("initial", "Initial", Kind::Initial, "M8.5 12a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0");
const FINAL: Tool = t("final", "Final", Kind::ActivityFinal, "M6 12a6 6 0 1 0 12 0a6 6 0 1 0 -12 0M9.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0");
const FLOW_FINAL: Tool = t("flow-final", "Flow Final", Kind::FlowFinal, "M6 12a6 6 0 1 0 12 0a6 6 0 1 0 -12 0M8 8l8 8M16 8l-8 8");
const ACTION: Tool = t("action", "Action", Kind::Action, ROUNDED);
const OBJECT_NODE: Tool = t("object-node", "Object Node", Kind::ObjectNode, "M4 7h16v10H4z");
const DECISION: Tool = t("decision", "Decision", Kind::Decision, DIAMOND);
const MERGE: Tool = t("merge", "Merge", Kind::Merge, "M12 3l9 9-9 9-9-9zM12 8v8");
const FORK: Tool = t("fork", "Fork", Kind::Fork, BAR);
const JOIN: Tool = t("join", "Join", Kind::Join, "M3 10.5h18v3H3zM8 6v4M16 6v4");
const SWIMLANE: Tool = t("swimlane", "Swimlane", Kind::Swimlane, "M6 3h12v18H6zM6 7.5h12");
const STATE: Tool = t("state", "State", Kind::State, ROUNDED);
const FINAL_STATE: Tool = t("final-state", "Final State", Kind::FinalState, "M6 12a6 6 0 1 0 12 0a6 6 0 1 0 -12 0M9.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0");
const CHOICE: Tool = t("choice", "Choice", Kind::Choice, DIAMOND);
const JUNCTION: Tool = t("junction", "Junction", Kind::Junction, "M9.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0");
const HISTORY: Tool = t("history", "History", Kind::History, "M5 12a7 7 0 1 0 14 0a7 7 0 1 0 -14 0M10 9v6M14 9v6M10 12h4");
const LIFELINE: Tool = t("lifeline", "Lifeline", Kind::Lifeline, "M7 3h10v5H7zM12 10v2M12 14v2M12 18v2");
const ENTITY: Tool = t("entity", "Table", Kind::Entity, "M4 5h16v14H4zM4 9.5h16M8.5 9.5V19");
const DB_VIEW: Tool = t("db-view", "View", Kind::DbView, "M4 5h16v14H4zM4 9.5h16M8 13h8M8 16h5");
const TERMINATOR: Tool = t("terminator", "Terminator", Kind::Terminator, "M8 7h8a5 5 0 0 1 0 10H8a5 5 0 0 1 0 -10z");
const PROCESS: Tool = t("process", "Process", Kind::Process, "M4 7h16v10H4z");
const FC_DECISION: Tool = t("fc-decision", "Decision", Kind::FlowDecision, DIAMOND);
const IO: Tool = t("io", "Input / Output", Kind::InputOutput, "M7 6h14l-4 12H3z");
const DOCUMENT: Tool = t("document", "Document", Kind::Document, "M4 5h16v11c-4-3-8 3-16 0z");
const PREDEFINED: Tool = t("predefined", "Predefined", Kind::Predefined, "M4 6h16v12H4zM7.5 6v12M16.5 6v12");
const CONNECTOR: Tool = t("connector", "Connector", Kind::Connector, CIRCLE);

const ASSOCIATION: Tool = t("association", "Association", Kind::Association, "M4 20L20 4");
const DIRECTED: Tool = t("directed-association", "Directed Association", Kind::Association, "M4 20L20 4M13 4h7v7");
const AGGREGATION: Tool = t("aggregation", "Aggregation", Kind::Association, "M20 4l-8 8M12 12l-1.5 6-6 1.5 1.5-6z");
const COMPOSITION: Tool = t("composition", "Composition", Kind::Association, "M20 4l-8 8M12 12l-1.5 6-6 1.5 1.5-6zM7 15l2 2M8.5 13.5l2 2");
const GENERALIZATION: Tool = t("generalization", "Generalization", Kind::Generalization, "M4 20l9-9M10 8l10-4-4 10z");
const DEPENDENCY: Tool = t("dependency", "Dependency", Kind::Dependency, "M4 20l2-2M8 16l2-2M12 12l2-2M13 4h7v7");
const REALIZATION: Tool = t("interface-realization", "Interface Realization", Kind::InterfaceRealization, "M4 20l2-2M8 16l2-2M10 8l10-4-4 10z");
const NOTE_LINK: Tool = t("note-link", "Note Link", Kind::NoteLink, "M4 20l2-2M8 16l2-2M12 12l2-2M16 8l2-2");
const IMPORT: Tool = t("import", "Import", Kind::Dependency, "M4 20l2-2M8 16l2-2M12 12l2-2M13 4h7v7");
const INCLUDE: Tool = t("include", "Include", Kind::Include, "M4 20l2-2M8 16l2-2M12 12l2-2M13 4h7v7");
const EXTEND: Tool = t("extend", "Extend", Kind::Extend, "M20 4l-2 2M16 8l-2 2M12 12l-2 2M11 20H4v-7");
const LINK: Tool = t("link", "Link", Kind::Link, "M4 20L20 4");
const COMM_PATH: Tool = t("communication-path", "Communication Path", Kind::CommunicationPath, "M4 20L20 4");
const DEPLOY: Tool = t("deploy", "Deploy", Kind::Dependency, "M4 20l2-2M8 16l2-2M12 12l2-2M13 4h7v7");
const CONTROL_FLOW: Tool = t("control-flow", "Control Flow", Kind::ControlFlow, "M4 12h15M14 7l5 5-5 5");
const OBJECT_FLOW: Tool = t("object-flow", "Object Flow", Kind::ObjectFlow, "M4 12h15M14 7l5 5-5 5M4 8h6");
const TRANSITION: Tool = t("transition", "Transition", Kind::Transition, "M4 12h15M14 7l5 5-5 5");
const MESSAGE: Tool = t("message", "Message", Kind::MessageSync, "M3 12h17M15 8l5 4-5 4z");
const ASYNC: Tool = t("async-message", "Async Message", Kind::MessageAsync, "M3 12h17M15 8l5 4-5 4");
const REPLY: Tool = t("reply", "Reply", Kind::MessageReply, "M21 12h-2M16 12h-2M11 12H9M8 8l-4 4 4 4");
const CREATE: Tool = t("create-message", "Create Message", Kind::MessageCreate, "M3 12h2M8 12h2M13 12h2M16 8l4 4-4 4");
const ER_ONE: Tool = t("er-one", "One to One", Kind::Relationship, "M3 12h18M7 8v8M17 8v8");
const ER_MANY: Tool = t("er-many", "One to Many", Kind::Relationship, "M3 12h18M7 8v8M16 12l5-4M16 12l5 4");
const ER_ZERO_MANY: Tool =
    t("er-zero-many", "Zero or One to Many", Kind::Relationship, "M3 12h18M16 12l5-4M16 12l5 4M5 12a2 2 0 1 0 4 0a2 2 0 1 0 -4 0");
const ER_IDENT: Tool = t("er-identifying", "Identifying One to Many", Kind::Relationship, "M3 12h18M6 8v8M15 12l6-4M15 12l6 4M15 8v8");
const ER_MM: Tool = t("er-many-many", "Many to Many", Kind::Relationship, "M3 12h18M8 12L3 8M8 12l-5 4M16 12l5-4M16 12l5 4");
const FLOW: Tool = t("flow", "Flow", Kind::Flow, "M4 12h15M14 7l5 5-5 5");

pub fn palette(kind: DiagramKind) -> (&'static [Tool], &'static [Tool]) {
    match kind {
        DiagramKind::Class => (
            &[CLASS, INTERFACE, ENUMERATION, DATATYPE, PACKAGE, NOTE, TEXT],
            &[ASSOCIATION, DIRECTED, AGGREGATION, COMPOSITION, GENERALIZATION, DEPENDENCY, REALIZATION, NOTE_LINK],
        ),
        DiagramKind::Package => (&[PACKAGE, CLASS, INTERFACE, NOTE, TEXT], &[DEPENDENCY, IMPORT, GENERALIZATION, NOTE_LINK]),
        DiagramKind::Object => (&[OBJECT, CLASS, NOTE, TEXT], &[LINK, DEPENDENCY, NOTE_LINK]),
        DiagramKind::UseCase => (
            &[ACTOR, USECASE, SUBJECT, NOTE, TEXT],
            &[ASSOCIATION, DIRECTED, INCLUDE, EXTEND, GENERALIZATION, DEPENDENCY, NOTE_LINK],
        ),
        DiagramKind::Component => (
            &[COMPONENT, INTERFACE, ARTIFACT, CLASS, PACKAGE, NOTE, TEXT],
            &[DEPENDENCY, REALIZATION, ASSOCIATION, GENERALIZATION, NOTE_LINK],
        ),
        DiagramKind::Deployment => (&[NODE, COMPONENT, ARTIFACT, NOTE, TEXT], &[COMM_PATH, DEPENDENCY, DEPLOY, NOTE_LINK]),
        DiagramKind::Activity => (
            &[INITIAL, FINAL, FLOW_FINAL, ACTION, OBJECT_NODE, DECISION, MERGE, FORK, JOIN, SWIMLANE, NOTE, TEXT],
            &[CONTROL_FLOW, OBJECT_FLOW, NOTE_LINK],
        ),
        DiagramKind::StateMachine => (
            &[INITIAL, STATE, FINAL_STATE, CHOICE, JUNCTION, HISTORY, FORK, JOIN, NOTE, TEXT],
            &[TRANSITION, NOTE_LINK],
        ),
        DiagramKind::Sequence => (&[LIFELINE, NOTE, TEXT], &[MESSAGE, ASYNC, REPLY, CREATE, NOTE_LINK]),
        DiagramKind::Er => (
            &[ENTITY, DB_VIEW, ENUMERATION, NOTE, TEXT],
            &[ER_ONE, ER_MANY, ER_ZERO_MANY, ER_IDENT, ER_MM, NOTE_LINK],
        ),
        DiagramKind::Flowchart => (
            &[TERMINATOR, PROCESS, FC_DECISION, IO, DOCUMENT, PREDEFINED, CONNECTOR, NOTE, TEXT],
            &[FLOW, NOTE_LINK],
        ),
    }
}

pub fn find(kind: DiagramKind, id: &str) -> Option<Tool> {
    let (nodes, relations) = palette(kind);
    nodes.iter().chain(relations).find(|t| t.id == id).copied()
}

pub fn icon_for(kind: Kind) -> &'static str {
    DiagramKind::ALL
        .iter()
        .flat_map(|d| {
            let (n, r) = palette(*d);
            n.iter().chain(r)
        })
        .find(|t| t.kind == kind)
        .map(|t| t.icon)
        .unwrap_or(CLASS.icon)
}

pub fn diagram_icon(kind: DiagramKind) -> &'static str {
    match kind {
        DiagramKind::Class => CLASS.icon,
        DiagramKind::Package => PACKAGE.icon,
        DiagramKind::Object => OBJECT.icon,
        DiagramKind::UseCase => USECASE.icon,
        DiagramKind::Component => COMPONENT.icon,
        DiagramKind::Deployment => NODE.icon,
        DiagramKind::Activity => ACTION.icon,
        DiagramKind::StateMachine => STATE.icon,
        DiagramKind::Sequence => LIFELINE.icon,
        DiagramKind::Er => ENTITY.icon,
        DiagramKind::Flowchart => FC_DECISION.icon,
    }
}

pub fn configure(tool: &Tool, e: &mut Element) {
    match tool.id {
        "directed-association" => e.ends[1].navigable = Navigability::Navigable,
        "aggregation" => e.ends[0].aggregation = Aggregation::Shared,
        "composition" => e.ends[0].aggregation = Aggregation::Composite,
        "import" => e.stereotype = "import".into(),
        "deploy" => e.stereotype = "deploy".into(),
        "er-one" => e.ends = [one("1"), one("1")],
        "er-many" => e.ends = [one("1"), one("0..*")],
        "er-zero-many" => e.ends = [one("0..1"), one("0..*")],
        "er-identifying" => {
            e.ends = [one("1"), one("1..*")];
            e.identifying = true;
        }
        "er-many-many" => e.ends = [one("0..*"), one("0..*")],
        _ => {}
    }
}

fn one(m: &str) -> crate::model::End {
    crate::model::End { multiplicity: m.into(), ..Default::default() }
}
