use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Class,
    Interface,
    Enumeration,
    DataType,
    Object,
    Package,
    Note,
    Text,
    Actor,
    UseCase,
    Subject,
    Component,
    Artifact,
    Node,
    Initial,
    ActivityFinal,
    FlowFinal,
    Action,
    ObjectNode,
    Decision,
    Merge,
    Fork,
    Join,
    Swimlane,
    State,
    FinalState,
    Choice,
    Junction,
    History,
    Lifeline,
    Entity,
    DbView,
    Terminator,
    Process,
    FlowDecision,
    InputOutput,
    Document,
    Predefined,
    Connector,
    Association,
    Generalization,
    Dependency,
    InterfaceRealization,
    Realization,
    Include,
    Extend,
    NoteLink,
    ControlFlow,
    ObjectFlow,
    Transition,
    MessageSync,
    MessageAsync,
    MessageReply,
    MessageCreate,
    CommunicationPath,
    Link,
    Relationship,
    Flow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Classifier,
    Package,
    Note,
    Text,
    Actor,
    Ellipse,
    Frame,
    Component,
    Artifact,
    Node,
    Dot,
    Bullseye,
    Cross,
    Rounded,
    Box,
    Diamond,
    Bar,
    Lane,
    History,
    Lifeline,
    Stadium,
    Parallelogram,
    Document,
    Predefined,
    Circle,
}

impl Kind {
    pub fn is_relation(self) -> bool {
        self >= Kind::Association
    }

    pub fn shape(self) -> Shape {
        use Kind::*;
        match self {
            Class | Interface | Enumeration | DataType | Object | Entity | DbView => Shape::Classifier,
            Package => Shape::Package,
            Note => Shape::Note,
            Text => Shape::Text,
            Actor => Shape::Actor,
            UseCase => Shape::Ellipse,
            Subject => Shape::Frame,
            Component => Shape::Component,
            Artifact => Shape::Artifact,
            Node => Shape::Node,
            Initial | Junction => Shape::Dot,
            ActivityFinal | FinalState => Shape::Bullseye,
            FlowFinal => Shape::Cross,
            Action | State => Shape::Rounded,
            ObjectNode | Process => Shape::Box,
            Decision | Merge | Choice | FlowDecision => Shape::Diamond,
            Fork | Join => Shape::Bar,
            Swimlane => Shape::Lane,
            History => Shape::History,
            Lifeline => Shape::Lifeline,
            Terminator => Shape::Stadium,
            InputOutput => Shape::Parallelogram,
            Document => Shape::Document,
            Predefined => Shape::Predefined,
            Connector => Shape::Circle,
            _ => Shape::Box,
        }
    }

    pub fn label(self) -> &'static str {
        use Kind::*;
        match self {
            Class => "Class",
            Interface => "Interface",
            Enumeration => "Enumeration",
            DataType => "Data Type",
            Object => "Object",
            Package => "Package",
            Note => "Note",
            Text => "Text",
            Actor => "Actor",
            UseCase => "Use Case",
            Subject => "Subject",
            Component => "Component",
            Artifact => "Artifact",
            Node => "Node",
            Initial => "Initial",
            ActivityFinal => "Final",
            FlowFinal => "Flow Final",
            Action => "Action",
            ObjectNode => "Object Node",
            Decision => "Decision",
            Merge => "Merge",
            Fork => "Fork",
            Join => "Join",
            Swimlane => "Swimlane",
            State => "State",
            FinalState => "Final State",
            Choice => "Choice",
            Junction => "Junction",
            History => "History",
            Lifeline => "Lifeline",
            Entity => "Entity",
            DbView => "View",
            Terminator => "Terminator",
            Process => "Process",
            FlowDecision => "Decision",
            InputOutput => "Input / Output",
            Document => "Document",
            Predefined => "Predefined Process",
            Connector => "Connector",
            Association => "Association",
            Generalization => "Generalization",
            Dependency => "Dependency",
            InterfaceRealization => "Interface Realization",
            Realization => "Realization",
            Include => "Include",
            Extend => "Extend",
            NoteLink => "Note Link",
            ControlFlow => "Control Flow",
            ObjectFlow => "Object Flow",
            Transition => "Transition",
            MessageSync => "Message",
            MessageAsync => "Async Message",
            MessageReply => "Reply",
            MessageCreate => "Create Message",
            CommunicationPath => "Communication Path",
            Link => "Link",
            Relationship => "Relationship",
            Flow => "Flow",
        }
    }

    pub fn default_name(self) -> &'static str {
        use Kind::*;
        match self {
            Class | Interface | Enumeration | DataType | Package | Actor | UseCase | Subject | Component
            | Artifact | Node | Action | ObjectNode | State | Lifeline | Entity | DbView | Process | Object => self.label(),
            Terminator => "Start",
            FlowDecision => "Condition?",
            InputOutput => "Data",
            Document => "Document",
            Predefined => "Subroutine",
            Swimlane => "Lane",
            Note => "Note",
            Text => "Text",
            _ => "",
        }
    }

    pub fn default_size(self) -> (f64, f64) {
        if self == Kind::FlowDecision {
            return (120.0, 64.0);
        }
        match self.shape() {
            Shape::Classifier => (150.0, 70.0),
            Shape::Package => (200.0, 140.0),
            Shape::Note => (160.0, 60.0),
            Shape::Text => (100.0, 20.0),
            Shape::Actor => (40.0, 80.0),
            Shape::Ellipse => (130.0, 50.0),
            Shape::Frame => (260.0, 320.0),
            Shape::Component | Shape::Artifact => (160.0, 70.0),
            Shape::Node => (180.0, 110.0),
            Shape::Dot | Shape::Bullseye | Shape::Cross | Shape::History | Shape::Circle => (20.0, 20.0),
            Shape::Rounded | Shape::Box => (110.0, 40.0),
            Shape::Diamond => (36.0, 36.0),
            Shape::Bar => (100.0, 8.0),
            Shape::Lane => (220.0, 420.0),
            Shape::Lifeline => (120.0, 360.0),
            Shape::Stadium | Shape::Parallelogram | Shape::Document | Shape::Predefined => (120.0, 50.0),
        }
    }

    pub fn is_container(self) -> bool {
        matches!(self.shape(), Shape::Package | Shape::Frame | Shape::Lane | Shape::Node)
    }

    pub fn has_name(self) -> bool {
        !matches!(
            self.shape(),
            Shape::Dot | Shape::Bullseye | Shape::Cross | Shape::Bar | Shape::History | Shape::Circle
        ) && !matches!(self, Kind::NoteLink | Kind::Decision | Kind::Merge | Kind::Choice)
    }

    pub fn has_members(self) -> bool {
        matches!(self, Kind::Class | Kind::Interface | Kind::Enumeration | Kind::DataType | Kind::Object | Kind::Entity | Kind::DbView)
    }

    pub fn is_table(self) -> bool {
        matches!(self, Kind::Entity | Kind::DbView)
    }

    pub fn is_message(self) -> bool {
        matches!(self, Kind::MessageSync | Kind::MessageAsync | Kind::MessageReply | Kind::MessageCreate)
    }

    pub fn in_explorer(self) -> bool {
        !self.is_relation() && !matches!(self, Kind::Note | Kind::Text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramKind {
    Class,
    Package,
    Object,
    UseCase,
    Component,
    Deployment,
    Activity,
    StateMachine,
    Sequence,
    Er,
    Flowchart,
}

impl DiagramKind {
    pub const ALL: [DiagramKind; 11] = [
        DiagramKind::Class,
        DiagramKind::Package,
        DiagramKind::Object,
        DiagramKind::UseCase,
        DiagramKind::Component,
        DiagramKind::Deployment,
        DiagramKind::Activity,
        DiagramKind::StateMachine,
        DiagramKind::Sequence,
        DiagramKind::Er,
        DiagramKind::Flowchart,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DiagramKind::Class => "Class Diagram",
            DiagramKind::Package => "Package Diagram",
            DiagramKind::Object => "Object Diagram",
            DiagramKind::UseCase => "Use Case Diagram",
            DiagramKind::Component => "Component Diagram",
            DiagramKind::Deployment => "Deployment Diagram",
            DiagramKind::Activity => "Activity Diagram",
            DiagramKind::StateMachine => "State Machine Diagram",
            DiagramKind::Sequence => "Sequence Diagram",
            DiagramKind::Er => "ER Diagram",
            DiagramKind::Flowchart => "Flowchart",
        }
    }

}
