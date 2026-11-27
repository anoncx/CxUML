mod history;
mod interact;
mod layout;
mod ops;
pub mod tools;

pub use interact::{handles, Cursor, Drag, Mods};
pub use ops::Align;
pub use tools::Tool;

use crate::geom::{polyline_dist, Pt, Rect};
use crate::model::{Diagram, DiagramKind, Id, MemberKind, Project};
use crate::render::{self, EdgeHit, NodeHit, Scene};
use history::{History, Snapshot};
use std::path::PathBuf;

pub const GRID: f64 = 10.0;
pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 6.0;

pub mod flags {
    pub const SCENE: u8 = 1;
    pub const SELECTION: u8 = 2;
    pub const MODEL: u8 = 4;
    pub const VIEW: u8 = 8;
    pub const EDIT: u8 = 16;
    pub const TOOL: u8 = 32;
    pub const OVERLAY: u8 = 64;
    pub const ALL: u8 = 127;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Name(Id),
    Member(Id, MemberKind, usize),
}

#[derive(Clone, Debug)]
pub struct InlineEdit {
    pub target: Target,
    pub rect: Rect,
    pub text: String,
    pub multiline: bool,
    pub font: f64,
    pub fresh: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub zoom: f64,
    pub pan: Pt,
    pub size: Pt,
    pub smooth: bool,
}

impl Viewport {
    pub fn world(&self, screen: Pt) -> Pt {
        (screen - self.pan) * (1.0 / self.zoom)
    }

    pub fn visible(&self) -> Rect {
        let a = self.world(Pt::default());
        let b = self.world(self.size);
        Rect::spanning(a, b)
    }
}

pub struct Editor {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub diagram: Id,
    pub tabs: Vec<Id>,
    pub selection: Vec<Id>,
    pub tool: Option<Tool>,
    pub scene: Scene,
    pub view: Viewport,
    pub drag: Drag,
    pub hover: Option<Id>,
    pub cursor: Cursor,
    pub edit: Option<InlineEdit>,
    pub edit_serial: i32,
    pub snap: bool,
    pub grid: bool,
    pub look: render::Look,
    pub status: Option<String>,
    pub inspected_column: Option<usize>,
    pub changed: u8,
    auto_fit: bool,
    history: History,
    pending: Option<Snapshot>,
    clipboard: Option<ops::Clip>,
    pastes: u32,
}

impl Editor {
    pub fn new(project: Project, path: Option<PathBuf>) -> Self {
        let diagram = project.diagrams.first().map(|d| d.id.clone()).unwrap_or_default();
        let mut e = Self {
            project,
            path,
            dirty: false,
            tabs: vec![diagram.clone()],
            diagram,
            selection: Vec::new(),
            tool: None,
            scene: Scene::default(),
            view: Viewport { zoom: 1.0, pan: Pt::new(40.0, 40.0), size: Pt::default(), smooth: false },
            drag: Drag::None,
            hover: None,
            cursor: Cursor::Default,
            edit: None,
            edit_serial: 0,
            snap: true,
            grid: true,
            look: render::Look::default(),
            status: None,
            inspected_column: None,
            changed: flags::ALL,
            auto_fit: true,
            history: History::default(),
            pending: None,
            clipboard: None,
            pastes: 0,
        };
        e.ensure_diagram();
        e.rebuild();
        e
    }

    pub fn mark(&mut self, f: u8) {
        self.changed |= f;
    }

    pub fn take_changes(&mut self) -> u8 {
        std::mem::take(&mut self.changed)
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.status = Some(msg.into());
        self.mark(flags::MODEL);
    }

    fn ensure_diagram(&mut self) {
        if self.project.diagrams.is_empty() {
            self.project.diagrams.push(Diagram::new(DiagramKind::Class, "Main"));
        }
        if self.project.diagram(&self.diagram).is_none() {
            self.diagram = self.project.diagrams[0].id.clone();
        }
        let project = &self.project;
        self.tabs.retain(|t| project.diagram(t).is_some());
        if !self.tabs.contains(&self.diagram) {
            self.tabs.push(self.diagram.clone());
        }
    }

    pub fn diagram(&self) -> &Diagram {
        self.project.diagram(&self.diagram).unwrap_or(&self.project.diagrams[0])
    }

    pub fn diagram_mut(&mut self) -> &mut Diagram {
        let id = self.diagram.clone();
        let idx = self.project.diagrams.iter().position(|d| d.id == id).unwrap_or(0);
        &mut self.project.diagrams[idx]
    }

    pub fn rebuild(&mut self) {
        self.scene = render::build_with(&self.project, self.diagram(), self.look);
        let scene = &self.scene;
        let before = self.selection.len();
        self.selection.retain(|id| scene.nodes.iter().any(|n| &n.view == id) || scene.edges.iter().any(|e| &e.view == id));
        if self.selection.len() != before {
            self.mark(flags::SELECTION);
        }
        self.mark(flags::SCENE | flags::OVERLAY);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { project: self.project.clone(), diagram: self.diagram.clone(), selection: self.selection.clone() }
    }

    fn restore(&mut self, s: Snapshot) {
        self.project = s.project;
        self.diagram = s.diagram;
        self.selection = s.selection;
        self.edit = None;
        self.ensure_diagram();
        self.dirty = true;
        self.rebuild();
        self.mark(flags::ALL);
    }

    pub fn record(&mut self) {
        let snap = self.snapshot();
        self.history.record(snap);
    }

    pub fn record_keyed(&mut self, key: &str) {
        let snap = self.snapshot();
        self.history.record_keyed(key, || snap);
    }

    pub fn begin(&mut self) {
        self.pending = Some(self.snapshot());
    }

    pub fn commit(&mut self) {
        if let Some(snap) = self.pending.take() {
            if snap.project != self.project {
                self.history.record(snap);
                self.dirty = true;
                self.mark(flags::MODEL);
            }
        }
    }

    pub fn changed_model(&mut self) {
        self.dirty = true;
        self.rebuild();
        self.mark(flags::MODEL | flags::SELECTION);
    }

    pub fn undo(&mut self) {
        let cur = self.snapshot();
        if let Some(prev) = self.history.undo(cur) {
            self.restore(prev);
        }
    }

    pub fn redo(&mut self) {
        let cur = self.snapshot();
        if let Some(next) = self.history.redo(cur) {
            self.restore(next);
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn reset(&mut self, project: Project, path: Option<PathBuf>) {
        let size = self.view.size;
        let (snap, grid, look) = (self.snap, self.grid, self.look);
        *self = Editor::new(project, path);
        self.view.size = size;
        self.snap = snap;
        self.grid = grid;
        self.look = look;
        self.rebuild();
        self.history.clear();
        self.fit(false);
    }

    pub fn set_look(&mut self, look: render::Look) {
        if self.look != look {
            self.look = look;
            self.rebuild();
            self.mark(flags::VIEW | flags::OVERLAY);
        }
    }

    pub fn open_diagram(&mut self, id: &str) {
        if self.project.diagram(id).is_none() || self.diagram == id {
            return;
        }
        self.commit_edit();
        self.diagram = id.to_string();
        if !self.tabs.iter().any(|t| t == id) {
            self.tabs.push(id.to_string());
        }
        self.selection.clear();
        self.tool = None;
        self.drag = Drag::None;
        self.rebuild();
        self.fit(false);
        self.mark(flags::ALL);
    }

    pub fn close_tab(&mut self, id: &str) {
        if self.tabs.len() <= 1 {
            return;
        }
        let idx = self.tabs.iter().position(|t| t == id);
        self.tabs.retain(|t| t != id);
        if self.diagram == id {
            let next = self.tabs[idx.unwrap_or(0).min(self.tabs.len() - 1)].clone();
            self.diagram.clear();
            self.open_diagram(&next);
        }
        self.mark(flags::MODEL);
    }

    pub fn set_tool(&mut self, id: &str) {
        self.commit_edit();
        self.tool = tools::find(self.diagram().kind, id).filter(|t| self.tool.as_ref() != Some(t));
        self.mark(flags::TOOL);
    }

    pub fn select(&mut self, ids: Vec<Id>) {
        if ids != self.selection {
            self.selection = ids;
            self.inspected_column = None;
            self.mark(flags::SELECTION | flags::OVERLAY);
        }
    }

    pub fn node_hit(&self, view: &str) -> Option<&NodeHit> {
        self.scene.nodes.iter().find(|n| n.view == view)
    }

    pub fn edge_hit(&self, view: &str) -> Option<&EdgeHit> {
        self.scene.edges.iter().find(|n| n.view == view)
    }

    pub fn hit_node(&self, p: Pt) -> Option<&NodeHit> {
        self.scene.nodes.iter().rev().find(|n| n.rect.contains(p))
    }

    pub fn hit_edge(&self, p: Pt) -> Option<&EdgeHit> {
        let tol = 5.0 / self.view.zoom;
        self.scene
            .edges
            .iter()
            .rev()
            .map(|e| (polyline_dist(p, &e.points).min(if e.label.contains(p) { 0.0 } else { f64::MAX }), e))
            .filter(|(d, _)| *d <= tol)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e)| e)
    }

    pub fn hit(&self, p: Pt) -> Option<Id> {
        self.hit_edge(p).map(|e| e.view.clone()).or_else(|| self.hit_node(p).map(|n| n.view.clone()))
    }

    pub fn element_of(&self, view: &str) -> Option<&crate::model::Element> {
        self.diagram().view(view).and_then(|v| self.project.element(&v.element))
    }

    pub fn set_viewport_size(&mut self, w: f64, h: f64) {
        self.view.size = Pt::new(w, h);
        if self.auto_fit {
            self.fit(false);
        }
        self.mark(flags::VIEW);
    }

    pub fn zoom_at(&mut self, factor: f64, anchor: Pt, smooth: bool) {
        self.auto_fit = false;
        let z = (self.view.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let world = self.view.world(anchor);
        self.view.zoom = z;
        self.view.pan = anchor - world * z;
        self.view.smooth = smooth;
        self.mark(flags::VIEW);
    }

    pub fn zoom_to(&mut self, zoom: f64) {
        let c = self.view.size * 0.5;
        self.zoom_at(zoom / self.view.zoom, c, true);
    }

    pub fn pan_by(&mut self, d: Pt) {
        self.auto_fit = false;
        self.view.pan = self.view.pan + d;
        self.view.smooth = false;
        self.mark(flags::VIEW);
    }

    pub fn fit(&mut self, smooth: bool) {
        const LEFT: f64 = 200.0;
        const MARGIN: f64 = 48.0;
        let b = self.scene.bounds;
        let size = self.view.size;
        self.auto_fit = true;
        if size.x < 50.0 || size.y < 50.0 {
            return;
        }
        let avail = Pt::new((size.x - LEFT - 2.0 * MARGIN).max(100.0), (size.y - 2.0 * MARGIN).max(100.0));
        if b.w <= 0.0 || b.h <= 0.0 {
            self.view.zoom = 1.0;
            self.view.pan = Pt::new(LEFT + MARGIN, MARGIN);
        } else {
            let z = (avail.x / b.w).min(avail.y / b.h).clamp(MIN_ZOOM, 1.0);
            self.view.zoom = z;
            self.view.pan = Pt::new(LEFT + MARGIN + avail.x / 2.0, MARGIN + avail.y / 2.0) - b.center() * z;
        }
        self.view.smooth = smooth;
        self.mark(flags::VIEW);
    }

    pub fn center_on(&mut self, world: Pt) {
        self.auto_fit = false;
        self.view.pan = self.view.size * 0.5 - world * self.view.zoom;
        self.view.smooth = true;
        self.mark(flags::VIEW);
    }

    pub fn title(&self) -> String {
        let file = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.project.name.clone());
        format!("{file} — CxUML")
    }
}
