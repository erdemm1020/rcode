//! The search thread. Only the latest request matters.
use super::{Hit, grep, list_files, rank_files};
use ropey::Rope;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread;

pub enum Request {
    /// File names. `refresh` reads the folder again.
    Files {
        root: PathBuf,
        query: String,
        refresh: bool,
    },
    Text {
        root: PathBuf,
        query: String,
        case_sensitive: bool,
        open: HashMap<PathBuf, Rope>,
    },
}

pub enum Results {
    /// Relative to the root.
    Files(Vec<PathBuf>),
    /// Sent in several parts; `end` says whether the results were cut short.
    Text { hits: Vec<Hit>, end: Option<bool> },
}

pub struct Reply {
    pub ticket: u64,
    pub results: Results,
}

#[derive(Default)]
pub struct Searcher {
    jobs: Option<Sender<(u64, Request)>>,
    latest: Arc<AtomicU64>,
}

impl Searcher {
    pub fn start(&mut self, reply: impl Fn(Reply) + Send + 'static) {
        let (sender, jobs) = channel::<(u64, Request)>();
        let latest = self.latest.clone();
        thread::spawn(move || {
            // The file list of the last folder asked about.
            let mut cache: Option<(PathBuf, Vec<PathBuf>)> = None;
            for (ticket, request) in jobs {
                let stale = || latest.load(Ordering::Relaxed) != ticket;
                let send = |results| reply(Reply { ticket, results });
                match request {
                    Request::Files { root, query, refresh } => {
                        // Even an outdated request may ask for a fresh list.
                        if refresh || cache.as_ref().is_some_and(|c| c.0 != root) {
                            cache = None;
                        }
                        if stale() {
                            continue;
                        }
                        let (_, files) = cache.get_or_insert_with(|| {
                            let files = list_files(&root, &|| false);
                            (root, files)
                        });
                        let found = rank_files(&query, files);
                        send(Results::Files(found.iter().map(|&i| files[i].clone()).collect()));
                    }
                    Request::Text { root, query, case_sensitive, open } => {
                        let mut part = |hits| send(Results::Text { hits, end: None });
                        let cut = grep(&root, &query, case_sensitive, &open, &stale, &mut part);
                        if !stale() {
                            send(Results::Text { hits: Vec::new(), end: Some(cut) });
                        }
                    }
                }
            }
        });
        self.jobs = Some(sender);
    }

    pub fn available(&self) -> bool {
        self.jobs.is_some()
    }

    /// Replaces any earlier request. Returns the ticket of the replies.
    pub fn send(&mut self, request: Request) -> Option<u64> {
        let ticket = self.latest.fetch_add(1, Ordering::Relaxed) + 1;
        self.jobs.as_ref()?.send((ticket, request)).ok()?;
        Some(ticket)
    }

    /// Stops the search under way.
    pub fn cancel(&mut self) {
        self.latest.fetch_add(1, Ordering::Relaxed);
    }
}
