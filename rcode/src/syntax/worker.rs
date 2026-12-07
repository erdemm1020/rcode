//! The parsing thread.
use super::{Grammar, Layer, SyntaxError, Tree, errors, layers, parse_within};
use ropey::Rope;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

/// Time allowed for a first parse, and to follow an edit.
const FIRST: Duration = Duration::from_secs(5);
const AGAIN: Duration = Duration::from_millis(250);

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
    pub layers: Vec<Layer>,
    pub errors: Vec<SyntaxError>,
}

/// The answer to a job.
pub struct Parsed {
    pub(super) doc: usize,
    pub(super) ticket: u64,
    /// `Ok(None)`: it took too long.
    pub(super) result: Result<Option<Outcome>, String>,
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
            let result = grammar.map(|grammar| {
                let budget = if job.old.is_some() { AGAIN } else { FIRST };
                let tree = parse_within(&grammar, &job.rope, job.old.as_ref(), budget.into());
                tree.map(|tree| {
                    let mut errors = errors(&tree);
                    if job.grammar == "xml" {
                        errors.retain(|e| !complete_instruction(&job.rope, e));
                    }
                    let layers = layers(&grammar, &tree, &job.rope);
                    Outcome { grammar, tree, layers, errors }
                })
            });
            reply(Parsed { doc: job.doc, ticket: job.ticket, result });
        }
    });
    sender
}

/// The XML grammar rejects `<?name ...?>` when a Windows line end follows.
fn complete_instruction(rope: &Rope, error: &SyntaxError) -> bool {
    let Some(text) = rope.get_byte_slice(error.start..error.end) else { return false };
    let text = text.to_string();
    let text = text.trim_end();
    text.starts_with("<?") && text.ends_with("?>") && text.matches("<?").count() == 1
}
