/// One replacement; `at` is a char index in the text at the time it is applied.
pub(super) struct Change {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Typing,
    Deleting,
    Other,
}

/// `(anchor, head)`
pub(super) type Sel = (usize, usize);

pub(super) struct Transaction {
    id: u64,
    kind: Kind,
    pub changes: Vec<Change>,
    pub before: Sel,
    pub after: Sel,
}

#[derive(Default)]
pub(super) struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    last_id: u64,
    saved: u64,
    /// The newest transaction may still absorb edits of the same kind.
    open: bool,
}

impl History {
    pub fn record(&mut self, kind: Kind, changes: Vec<Change>, before: Sel, after: Sel) {
        self.redo.clear();
        let mergeable = self.open && kind != Kind::Other;
        match self.undo.last_mut() {
            Some(top) if mergeable && top.kind == kind && top.id != self.saved => {
                top.changes.extend(changes);
                top.after = after;
            }
            _ => {
                self.last_id += 1;
                let id = self.last_id;
                self.undo.push(Transaction { id, kind, changes, before, after });
            }
        }
        self.open = true;
    }

    pub fn depth(&self) -> usize {
        self.undo.len()
    }

    /// Makes one step of everything recorded since `depth` was `mark`. Redoing
    /// it leaves the cursor where it started.
    pub fn squash(&mut self, mark: usize) {
        self.open = false;
        if self.undo.len() <= mark {
            return;
        }
        let rest = self.undo.split_off(mark + 1);
        let Some(first) = self.undo.get_mut(mark) else { return };
        for step in rest {
            first.changes.extend(step.changes);
            first.id = step.id;
        }
        first.after = first.before;
    }

    pub fn break_group(&mut self) {
        self.open = false;
    }

    /// Moves the newest transaction to the redo stack and returns it.
    pub fn undo(&mut self) -> Option<&Transaction> {
        self.open = false;
        let t = self.undo.pop()?;
        self.redo.push(t);
        self.redo.last()
    }

    pub fn redo(&mut self) -> Option<&Transaction> {
        self.open = false;
        let t = self.redo.pop()?;
        self.undo.push(t);
        self.undo.last()
    }

    fn current(&self) -> u64 {
        self.undo.last().map_or(0, |t| t.id)
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.current();
        self.open = false;
    }

    pub fn is_modified(&self) -> bool {
        self.current() != self.saved
    }
}
