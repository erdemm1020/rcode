//! The thread looking for definitions. Of each kind, only the latest matters.
use super::definitions::{Place, Scope, search};
use ropey::Rope;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread;

/// Why a name is looked for: a jump is not cancelled by the pointer moving on.
#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Jump,
    Hover,
}

pub struct Lookup {
    pub root: PathBuf,
    pub from: PathBuf,
    pub name: String,
    pub scope: Scope,
    /// Unsaved text, replacing what the disk says.
    pub open: HashMap<PathBuf, Rope>,
}

pub struct Found {
    pub ticket: u64,
    pub places: Vec<Place>,
}

#[derive(Default)]
pub struct Finder {
    jobs: Option<Sender<(u64, Purpose, Lookup)>>,
    latest: Arc<[AtomicU64; 2]>,
    last: u64,
}

impl Finder {
    pub fn start(&mut self, reply: impl Fn(Found) + Send + 'static) {
        let (sender, jobs) = channel::<(u64, Purpose, Lookup)>();
        let latest = self.latest.clone();
        thread::spawn(move || {
            for (ticket, purpose, job) in jobs {
                let stale = || latest[purpose as usize].load(Ordering::Relaxed) != ticket;
                if stale() {
                    continue;
                }
                let places = search(&job.root, &job.from, &job.name, &job.scope, &job.open, &stale);
                if !stale() {
                    reply(Found { ticket, places });
                }
            }
        });
        self.jobs = Some(sender);
    }

    /// Replaces any earlier lookup of the same purpose. Returns its ticket.
    pub fn send(&mut self, purpose: Purpose, job: Lookup) -> Option<u64> {
        let jobs = self.jobs.as_ref()?;
        self.last += 1;
        self.latest[purpose as usize].store(self.last, Ordering::Relaxed);
        jobs.send((self.last, purpose, job)).ok()?;
        Some(self.last)
    }
}
