//! The open terminals.
use super::{Pty, Screen};

pub struct Session {
    /// Also its number in the tab bar.
    pub id: usize,
    /// Short name of the program.
    pub name: String,
    /// Claude Code, shown on the right.
    pub claude: bool,
    pub screen: Screen,
    pub pty: Pty,
}

#[derive(Default)]
pub struct Panel {
    pub sessions: Vec<Session>,
    pub active: usize,
    pub visible: bool,
    last_id: usize,
    /// `(rows, columns)` of the area on screen.
    size: Option<(u16, u16)>,
}

impl Panel {
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    /// Terminals whose closing would interrupt something.
    pub fn busy(&self) -> usize {
        self.sessions.iter().filter(|s| s.claude || s.pty.busy()).count()
    }

    /// True when what is shown belongs on the right.
    pub fn on_side(&self) -> bool {
        self.visible && self.current().is_some_and(|s| s.claude)
    }

    /// The first terminal that is, or is not, Claude Code.
    pub fn find(&self, claude: bool) -> Option<usize> {
        self.sessions.iter().position(|s| s.claude == claude)
    }

    pub fn current(&self) -> Option<&Session> {
        self.sessions.get(self.active)
    }

    pub fn current_mut(&mut self) -> Option<&mut Session> {
        self.sessions.get_mut(self.active)
    }

    /// The number of the next session, and the size to give it.
    pub fn prepare(&mut self) -> (usize, (u16, u16)) {
        self.last_id += 1;
        (self.last_id, self.size.unwrap_or((24, 80)))
    }

    pub fn add(&mut self, session: Session) {
        self.sessions.push(session);
        self.active = self.sessions.len() - 1;
    }

    pub fn position(&self, id: usize) -> Option<usize> {
        self.sessions.iter().position(|s| s.id == id)
    }

    /// Closes a terminal, ending its program.
    pub fn remove(&mut self, index: usize) {
        if index < self.sessions.len() {
            self.sessions.remove(index);
            if index < self.active {
                self.active -= 1;
            }
            self.active = self.active.min(self.sessions.len().saturating_sub(1));
        }
    }

    pub fn activate(&mut self, index: usize) {
        self.active = index.min(self.sessions.len().saturating_sub(1));
    }

    pub fn cycle(&mut self, delta: isize) {
        if !self.sessions.is_empty() {
            let next = (self.active as isize + delta).rem_euclid(self.sessions.len() as isize);
            self.active = next as usize;
        }
    }

    /// Gives the size of the panel to the terminals shown in that place.
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let side = self.current().is_some_and(|s| s.claude);
        if !side {
            self.size = Some((rows, cols));
        }
        for session in self.sessions.iter_mut().filter(|s| s.claude == side) {
            let (r, c) = session.screen.vt().size();
            if (r.get(), c.get()) != (rows.max(2), cols.max(2)) {
                session.screen.resize(rows, cols);
                session.pty.resize(rows, cols);
            }
        }
    }
}
