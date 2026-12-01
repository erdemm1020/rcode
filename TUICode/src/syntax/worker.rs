//! The parsing thread.
use super::{Grammar, SyntaxError, Tree, errors, parse};
use ropey::Rope;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

pub(super) struct Job {
    pub doc: usize,
    pub ticket: u64,
    pub grammar: String,
    /// A cheap snapshot of the text.
    pub rope: Rope,
    /// The previous tree, already edited to match the text.
    pub old: Option<Tree>,
}

pub(super) struct Outcome {
    pub grammar: Arc<Grammar>,
    pub tree: Tree,
    pub errors: Vec<SyntaxError>,
}

/// The answer to a job.
pub struct Parsed {
    pub(super) doc: usize,
    pub(super) ticket: u64,
    pub(super) result: Result<Outcome, String>,
}

/// Starts the thread; it stops when the returned sender is dropped.
pub(super) fn spawn(reply: impl Fn(Parsed) + Send + 'static) -> Sender<Job> {
    let (sender, jobs) = channel::<Job>();
    thread::spawn(move || {
        let mut loaded: HashMap<String, Result<Arc<Grammar>, String>> = HashMap::new();
        for job in jobs {
            let grammar = loaded
                .entry(job.grammar.clone())
                .or_insert_with(|| Grammar::load(&job.grammar).map(Arc::new))
                .clone();
            let result = grammar.and_then(|grammar| {
                let tree = parse(&grammar, &job.rope, job.old.as_ref())
                    .ok_or("analyse syntaxique impossible")?;
                let errors = errors(&tree);
                Ok(Outcome { grammar, tree, errors })
            });
            reply(Parsed { doc: job.doc, ticket: job.ticket, result });
        }
    });
    sender
}
