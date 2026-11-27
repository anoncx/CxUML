use crate::model::{Id, Project};
use std::time::{Duration, Instant};

const LIMIT: usize = 200;
const COALESCE: Duration = Duration::from_millis(1500);

#[derive(Clone)]
pub struct Snapshot {
    pub project: Project,
    pub diagram: Id,
    pub selection: Vec<Id>,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last: Option<(String, Instant)>,
}

impl History {
    pub fn record(&mut self, snap: Snapshot) {
        self.undo.push(snap);
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.last = None;
    }

    pub fn record_keyed(&mut self, key: &str, snap: impl FnOnce() -> Snapshot) {
        let now = Instant::now();
        let fresh = !matches!(&self.last, Some((k, t)) if k == key && now.duration_since(*t) < COALESCE);
        if fresh {
            self.record(snap());
        }
        self.last = Some((key.to_string(), now));
    }

    pub fn undo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        self.last = None;
        Some(prev)
    }

    pub fn redo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        self.last = None;
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        *self = History::default();
    }
}
