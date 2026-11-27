mod export;
mod import;

pub use export::export;
pub use import::import;

use crate::model::{DiagramKind, Kind, LineStyle};

const ELEMENTS: &[(Kind, &str, &str)] = &[
    (Kind::Class, "UMLClass", "UMLClassView"),
    (Kind::Interface, "UMLInterface", "UMLInterfaceView"),
    (Kind::Enumeration, "UMLEnumeration", "UMLEnumerationView"),
    (Kind::DataType, "UMLDataType", "UMLDataTypeView"),
    (Kind::Object, "UMLObject", "UMLObjectView"),
    (Kind::Package, "UMLPackage", "UMLPackageView"),
    (Kind::Actor, "UMLActor", "UMLActorView"),
    (Kind::UseCase, "UMLUseCase", "UMLUseCaseView"),
    (Kind::Subject, "UMLUseCaseSubject", "UMLUseCaseSubjectView"),
    (Kind::Component, "UMLComponent", "UMLComponentView"),
    (Kind::Artifact, "UMLArtifact", "UMLArtifactView"),
    (Kind::Node, "UMLNode", "UMLNodeView"),
    (Kind::Initial, "UMLInitialNode", "UMLControlNodeView"),
    (Kind::ActivityFinal, "UMLActivityFinalNode", "UMLControlNodeView"),
    (Kind::FlowFinal, "UMLFlowFinalNode", "UMLControlNodeView"),
    (Kind::Decision, "UMLDecisionNode", "UMLControlNodeView"),
    (Kind::Merge, "UMLMergeNode", "UMLControlNodeView"),
    (Kind::Fork, "UMLForkNode", "UMLControlNodeView"),
    (Kind::Join, "UMLJoinNode", "UMLControlNodeView"),
    (Kind::Action, "UMLAction", "UMLActionView"),
    (Kind::ObjectNode, "UMLObjectNode", "UMLObjectNodeView"),
    (Kind::Swimlane, "UMLActivityPartition", "UMLSwimlaneView"),
    (Kind::State, "UMLState", "UMLStateView"),
    (Kind::FinalState, "UMLFinalState", "UMLFinalStateView"),
    (Kind::Choice, "UMLPseudostate", "UMLPseudostateView"),
    (Kind::Junction, "UMLPseudostate", "UMLPseudostateView"),
    (Kind::History, "UMLPseudostate", "UMLPseudostateView"),
    (Kind::Lifeline, "UMLLifeline", "UMLSeqLifelineView"),
    (Kind::Entity, "ERDEntity", "ERDEntityView"),
    (Kind::DbView, "ERDEntity", "ERDEntityView"),
    (Kind::Terminator, "FCTerminator", "FCTerminatorView"),
    (Kind::Process, "FCProcess", "FCProcessView"),
    (Kind::FlowDecision, "FCDecision", "FCDecisionView"),
    (Kind::InputOutput, "FCInputOutput", "FCInputOutputView"),
    (Kind::Document, "FCDocument", "FCDocumentView"),
    (Kind::Predefined, "FCPredefinedProcess", "FCPredefinedProcessView"),
    (Kind::Connector, "FCConnector", "FCConnectorView"),
    (Kind::Association, "UMLAssociation", "UMLAssociationView"),
    (Kind::Generalization, "UMLGeneralization", "UMLGeneralizationView"),
    (Kind::Dependency, "UMLDependency", "UMLDependencyView"),
    (Kind::InterfaceRealization, "UMLInterfaceRealization", "UMLInterfaceRealizationView"),
    (Kind::Realization, "UMLRealization", "UMLRealizationView"),
    (Kind::Include, "UMLInclude", "UMLIncludeView"),
    (Kind::Extend, "UMLExtend", "UMLExtendView"),
    (Kind::ControlFlow, "UMLControlFlow", "UMLControlFlowView"),
    (Kind::ObjectFlow, "UMLObjectFlow", "UMLObjectFlowView"),
    (Kind::Transition, "UMLTransition", "UMLTransitionView"),
    (Kind::MessageSync, "UMLMessage", "UMLSeqMessageView"),
    (Kind::MessageAsync, "UMLMessage", "UMLSeqMessageView"),
    (Kind::MessageReply, "UMLMessage", "UMLSeqMessageView"),
    (Kind::MessageCreate, "UMLMessage", "UMLSeqMessageView"),
    (Kind::CommunicationPath, "UMLCommunicationPath", "UMLCommunicationPathView"),
    (Kind::Link, "UMLLink", "UMLLinkView"),
    (Kind::Relationship, "ERDRelationship", "ERDRelationshipView"),
    (Kind::Flow, "FCFlow", "FCFlowView"),
];

const ALIASES: &[(&str, Kind)] = &[
    ("UMLModel", Kind::Package),
    ("UMLSubsystem", Kind::Package),
    ("UMLAbstraction", Kind::Dependency),
    ("UMLUsage", Kind::Dependency),
    ("UMLSignal", Kind::Class),
    ("UMLPrimitiveType", Kind::DataType),
    ("UMLOpaqueAction", Kind::Action),
    ("UMLCallBehaviorAction", Kind::Action),
    ("UMLCentralBufferNode", Kind::ObjectNode),
];

const DIAGRAMS: &[(DiagramKind, &str)] = &[
    (DiagramKind::Class, "UMLClassDiagram"),
    (DiagramKind::Package, "UMLPackageDiagram"),
    (DiagramKind::Object, "UMLObjectDiagram"),
    (DiagramKind::UseCase, "UMLUseCaseDiagram"),
    (DiagramKind::Component, "UMLComponentDiagram"),
    (DiagramKind::Deployment, "UMLDeploymentDiagram"),
    (DiagramKind::Activity, "UMLActivityDiagram"),
    (DiagramKind::StateMachine, "UMLStatechartDiagram"),
    (DiagramKind::Sequence, "UMLSequenceDiagram"),
    (DiagramKind::Er, "ERDDiagram"),
    (DiagramKind::Flowchart, "FCFlowchartDiagram"),
];

const PSEUDOSTATES: &[(&str, Kind)] = &[
    ("initial", Kind::Initial),
    ("choice", Kind::Choice),
    ("junction", Kind::Junction),
    ("shallowHistory", Kind::History),
    ("deepHistory", Kind::History),
    ("fork", Kind::Fork),
    ("join", Kind::Join),
    ("terminate", Kind::FlowFinal),
];

const MESSAGE_SORTS: &[(&str, Kind)] = &[
    ("synchCall", Kind::MessageSync),
    ("asynchCall", Kind::MessageAsync),
    ("asynchSignal", Kind::MessageAsync),
    ("reply", Kind::MessageReply),
    ("createMessage", Kind::MessageCreate),
    ("deleteMessage", Kind::MessageSync),
];

fn kind_of_element(ty: &str) -> Option<Kind> {
    ELEMENTS
        .iter()
        .find(|(_, e, _)| *e == ty)
        .map(|(k, _, _)| *k)
        .or_else(|| ALIASES.iter().find(|(t, _)| *t == ty).map(|(_, k)| *k))
}

fn diagram_kind(ty: &str) -> Option<DiagramKind> {
    DIAGRAMS.iter().find(|(_, t)| *t == ty).map(|(k, _)| *k).or_else(|| {
        ty.ends_with("Diagram").then_some(DiagramKind::Class)
    })
}

fn diagram_type(kind: DiagramKind) -> &'static str {
    DIAGRAMS.iter().find(|(k, _)| *k == kind).map(|(_, t)| *t).unwrap_or("UMLClassDiagram")
}

fn line_style(code: i64) -> LineStyle {
    match code {
        1 => LineStyle::Rectilinear,
        2 => LineStyle::Rounded,
        3 => LineStyle::Curve,
        _ => LineStyle::Oblique,
    }
}

fn line_code(style: LineStyle) -> i64 {
    match style {
        LineStyle::Oblique => 0,
        LineStyle::Rectilinear => 1,
        LineStyle::Rounded => 2,
        LineStyle::Curve => 3,
    }
}
