mod ids;
mod kind;
pub mod er;
pub mod text;

pub use ids::new_id;
pub use kind::{DiagramKind, Kind, Shape};

use crate::color::Color;
use crate::geom::{Pt, Rect};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub type Id = String;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn is_true(v: &bool) -> bool {
    *v
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Visibility {
    #[default]
    Public,
    Protected,
    Private,
    Package,
}

impl Visibility {
    pub const ALL: [Visibility; 4] = [Visibility::Public, Visibility::Protected, Visibility::Private, Visibility::Package];

    pub fn symbol(self) -> char {
        match self {
            Visibility::Public => '+',
            Visibility::Protected => '#',
            Visibility::Private => '-',
            Visibility::Package => '~',
        }
    }

    pub fn from_symbol(c: char) -> Option<Visibility> {
        Visibility::ALL.into_iter().find(|v| v.symbol() == c)
    }

    pub fn word(self) -> &'static str {
        match self {
            Visibility::Public => "public",
            Visibility::Protected => "protected",
            Visibility::Private => "private",
            Visibility::Package => "package",
        }
    }

    pub fn from_word(s: &str) -> Visibility {
        Visibility::ALL.into_iter().find(|v| v.word() == s).unwrap_or_default()
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attribute {
    pub id: Id,
    pub name: String,
    #[serde(rename = "type", skip_serializing_if = "String::is_empty")]
    pub ty: String,
    #[serde(skip_serializing_if = "is_default")]
    pub visibility: Visibility,
    #[serde(skip_serializing_if = "is_default")]
    pub is_static: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub read_only: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub multiplicity: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default: String,
    #[serde(skip_serializing_if = "is_default")]
    pub primary: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub foreign: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub nullable: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub unique: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub auto_increment: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comment: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<Id>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RefAction {
    #[default]
    NoAction,
    Restrict,
    Cascade,
    SetNull,
    SetDefault,
}

impl RefAction {
    pub const ALL: [RefAction; 5] =
        [RefAction::NoAction, RefAction::Restrict, RefAction::Cascade, RefAction::SetNull, RefAction::SetDefault];

    pub fn sql(self) -> &'static str {
        match self {
            RefAction::NoAction => "NO ACTION",
            RefAction::Restrict => "RESTRICT",
            RefAction::Cascade => "CASCADE",
            RefAction::SetNull => "SET NULL",
            RefAction::SetDefault => "SET DEFAULT",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Index {
    pub id: Id,
    pub name: String,
    pub columns: Vec<Id>,
    #[serde(skip_serializing_if = "is_default")]
    pub unique: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Param {
    pub name: String,
    #[serde(rename = "type", skip_serializing_if = "String::is_empty")]
    pub ty: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Operation {
    pub id: Id,
    pub name: String,
    #[serde(skip_serializing_if = "is_default")]
    pub visibility: Visibility,
    #[serde(skip_serializing_if = "is_default")]
    pub is_static: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub is_abstract: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(rename = "return", skip_serializing_if = "String::is_empty")]
    pub ret: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Navigability {
    #[default]
    Unspecified,
    Navigable,
    NonNavigable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Aggregation {
    #[default]
    None,
    Shared,
    Composite,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct End {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub multiplicity: String,
    #[serde(skip_serializing_if = "is_default")]
    pub navigable: Navigability,
    #[serde(skip_serializing_if = "is_default")]
    pub aggregation: Aggregation,
    #[serde(skip_serializing_if = "is_default")]
    pub visibility: Visibility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MemberKind {
    Attribute,
    Operation,
    Literal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Element {
    pub id: Id,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<Id>,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stereotype: String,
    #[serde(skip_serializing_if = "is_default")]
    pub visibility: Visibility,
    #[serde(skip_serializing_if = "is_default")]
    pub is_abstract: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub documentation: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<Attribute>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<Operation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub literals: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Id>,
    #[serde(skip_serializing_if = "is_default")]
    pub ends: [End; 2],
    #[serde(skip_serializing_if = "is_default")]
    pub identifying: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub on_delete: RefAction,
    #[serde(skip_serializing_if = "is_default")]
    pub on_update: RefAction,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub indexes: Vec<Index>,
}

impl Default for Element {
    fn default() -> Self {
        Element::new(Kind::Class)
    }
}

impl Element {
    pub fn new(kind: Kind) -> Self {
        Self {
            id: new_id(),
            kind,
            owner: None,
            name: kind.default_name().to_string(),
            stereotype: String::new(),
            visibility: Visibility::Public,
            is_abstract: false,
            documentation: String::new(),
            attributes: Vec::new(),
            operations: Vec::new(),
            literals: Vec::new(),
            source: None,
            target: None,
            ends: Default::default(),
            identifying: false,
            on_delete: RefAction::NoAction,
            on_update: RefAction::NoAction,
            indexes: Vec::new(),
        }
    }

    pub fn relation(kind: Kind, source: &str, target: &str) -> Self {
        Self { source: Some(source.into()), target: Some(target.into()), ..Element::new(kind) }
    }

    pub fn member_count(&self, kind: MemberKind) -> usize {
        match kind {
            MemberKind::Attribute => self.attributes.len(),
            MemberKind::Operation => self.operations.len(),
            MemberKind::Literal => self.literals.len(),
        }
    }

    pub fn shown_stereotype(&self) -> &str {
        if !self.stereotype.is_empty() {
            return &self.stereotype;
        }
        match self.kind {
            Kind::Interface => "interface",
            Kind::Enumeration => "enumeration",
            Kind::DataType => "dataType",
            Kind::Artifact => "artifact",
            Kind::DbView => "view",
            _ => "",
        }
    }

    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            format!("({})", self.kind.label())
        } else {
            self.name.clone()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineStyle {
    #[default]
    Rectilinear,
    Oblique,
    Rounded,
    Curve,
}

impl LineStyle {
    pub const ALL: [LineStyle; 4] = [LineStyle::Rectilinear, LineStyle::Oblique, LineStyle::Rounded, LineStyle::Curve];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Color>,
    pub font_size: f64,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_attributes: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_operations: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_visibility: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_signature: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub icon: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub keys_only: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<Id>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fill: None,
            line: None,
            text: None,
            font_size: 13.0,
            show_attributes: true,
            show_operations: true,
            show_visibility: true,
            show_signature: true,
            icon: false,
            keys_only: false,
            hidden: Vec::new(),
        }
    }
}

impl Style {
    pub fn fill(&self) -> Color {
        self.fill.unwrap_or(Color::WHITE)
    }

    pub fn line(&self) -> Color {
        self.line.unwrap_or(Color::BLACK)
    }

    pub fn text(&self) -> Color {
        self.text.unwrap_or(Color::BLACK)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "geom", rename_all = "kebab-case")]
pub enum Geom {
    Node {
        rect: Rect,
    },
    Edge {
        source: Id,
        target: Id,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        points: Vec<Pt>,
        #[serde(default, skip_serializing_if = "is_default")]
        line: LineStyle,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub id: Id,
    pub element: Id,
    #[serde(flatten)]
    pub geom: Geom,
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: Style,
}

impl View {
    pub fn node(element: &str, rect: Rect) -> Self {
        Self { id: new_id(), element: element.into(), geom: Geom::Node { rect }, style: Style::default() }
    }

    pub fn edge(element: &str, source: &str, target: &str, line: LineStyle) -> Self {
        Self {
            id: new_id(),
            element: element.into(),
            geom: Geom::Edge { source: source.into(), target: target.into(), points: Vec::new(), line },
            style: Style::default(),
        }
    }

    pub fn rect(&self) -> Option<Rect> {
        match &self.geom {
            Geom::Node { rect } => Some(*rect),
            Geom::Edge { .. } => None,
        }
    }

    pub fn rect_mut(&mut self) -> Option<&mut Rect> {
        match &mut self.geom {
            Geom::Node { rect } => Some(rect),
            Geom::Edge { .. } => None,
        }
    }

    pub fn ends(&self) -> Option<(&str, &str)> {
        match &self.geom {
            Geom::Edge { source, target, .. } => Some((source, target)),
            Geom::Node { .. } => None,
        }
    }

    pub fn is_edge(&self) -> bool {
        matches!(self.geom, Geom::Edge { .. })
    }

    pub fn touches(&self, ids: &HashSet<Id>) -> bool {
        self.ends().is_some_and(|(s, t)| ids.contains(s) || ids.contains(t))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagram {
    pub id: Id,
    pub name: String,
    pub kind: DiagramKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<Id>,
    #[serde(default)]
    pub views: Vec<View>,
}

impl Diagram {
    pub fn new(kind: DiagramKind, name: &str) -> Self {
        Self { id: new_id(), name: name.into(), kind, owner: None, views: Vec::new() }
    }

    pub fn view(&self, id: &str) -> Option<&View> {
        self.views.iter().find(|v| v.id == id)
    }

    pub fn view_mut(&mut self, id: &str) -> Option<&mut View> {
        self.views.iter_mut().find(|v| v.id == id)
    }

    pub fn view_of(&self, element: &str) -> Option<&View> {
        self.views.iter().find(|v| v.element == element)
    }

    pub fn remove_views(&mut self, ids: &HashSet<Id>) -> Vec<View> {
        let mut doomed = ids.clone();
        loop {
            let before = doomed.len();
            for v in &self.views {
                if v.touches(&doomed) {
                    doomed.insert(v.id.clone());
                }
            }
            if doomed.len() == before {
                break;
            }
        }
        let (gone, kept) = std::mem::take(&mut self.views).into_iter().partition(|v| doomed.contains(&v.id));
        self.views = kept;
        gone
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    #[serde(default)]
    pub elements: BTreeMap<Id, Element>,
    #[serde(default)]
    pub diagrams: Vec<Diagram>,
}

impl Project {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), elements: BTreeMap::new(), diagrams: vec![Diagram::new(DiagramKind::Class, "Main")] }
    }

    pub fn element(&self, id: &str) -> Option<&Element> {
        self.elements.get(id)
    }

    pub fn element_mut(&mut self, id: &str) -> Option<&mut Element> {
        self.elements.get_mut(id)
    }

    pub fn add(&mut self, e: Element) -> Id {
        let id = e.id.clone();
        self.elements.insert(id.clone(), e);
        id
    }

    pub fn diagram(&self, id: &str) -> Option<&Diagram> {
        self.diagrams.iter().find(|d| d.id == id)
    }

    pub fn is_shown(&self, element: &str) -> bool {
        self.diagrams.iter().any(|d| d.views.iter().any(|v| v.element == element))
    }

    pub fn remove_elements(&mut self, ids: impl IntoIterator<Item = Id>) {
        let mut doomed: HashSet<Id> = ids.into_iter().collect();
        loop {
            let before = doomed.len();
            for e in self.elements.values() {
                let linked = [&e.owner, &e.source, &e.target].into_iter().flatten().any(|r| doomed.contains(r));
                if linked {
                    doomed.insert(e.id.clone());
                }
            }
            if doomed.len() == before {
                break;
            }
        }
        self.elements.retain(|id, _| !doomed.contains(id));
        self.diagrams.retain(|d| d.owner.as_ref().is_none_or(|o| !doomed.contains(o)));
        for d in &mut self.diagrams {
            let views: HashSet<Id> = d.views.iter().filter(|v| doomed.contains(&v.element)).map(|v| v.id.clone()).collect();
            if !views.is_empty() {
                d.remove_views(&views);
            }
        }
    }

    pub fn prune_orphans(&mut self, candidates: impl IntoIterator<Item = Id>) {
        let orphans: Vec<Id> = candidates
            .into_iter()
            .filter(|id| self.elements.contains_key(id) && !self.is_shown(id))
            .filter(|id| !self.elements.values().any(|e| e.owner.as_deref() == Some(id.as_str())))
            .collect();
        if !orphans.is_empty() {
            self.remove_elements(orphans);
        }
    }

    pub fn unique_diagram_name(&self, base: &str) -> String {
        (1..)
            .map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") })
            .find(|n| !self.diagrams.iter().any(|d| &d.name == n))
            .unwrap_or_default()
    }
}
