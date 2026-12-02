//! The suggestion thread: waits for a pause in typing, asks the model, and
//! drops what became outdated.
use super::context::{Prompt, build, clean};
use ropey::Rope;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

/// Asks a model for the text to insert; the second argument is the model.
pub type Backend = Box<dyn Fn(&Prompt, &str) -> Result<String, String> + Send>;

pub struct Job {
    pub rope: Rope,
    pub cursor: usize,
    pub name: String,
    pub language: String,
    pub model: String,
    /// Quiet time to wait for before asking.
    pub delay: Duration,
}

pub struct Reply {
    pub ticket: u64,
    pub result: Result<String, String>,
}

#[derive(Default)]
pub struct Suggester {
    jobs: Option<Sender<(u64, Job)>>,
    latest: Arc<AtomicU64>,
}

impl Suggester {
    /// Starts the thread; it stops when the `Suggester` is dropped.
    pub fn start(&mut self, backend: Backend, reply: impl Fn(Reply) + Send + 'static) {
        let (sender, jobs) = channel::<(u64, Job)>();
        let latest = self.latest.clone();
        thread::spawn(move || {
            let mut closed = false;
            while !closed {
                let Ok((mut ticket, mut job)) = jobs.recv() else { return };
                // A newer request restarts the wait.
                loop {
                    match jobs.recv_timeout(job.delay) {
                        Ok(newer) => (ticket, job) = newer,
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => {
                            closed = true;
                            break;
                        }
                    }
                }
                if latest.load(Ordering::Relaxed) != ticket {
                    continue;
                }
                let prompt = build(&job.rope, job.cursor, &job.name, &job.language);
                let result = backend(&prompt, &job.model);
                if latest.load(Ordering::Relaxed) == ticket {
                    reply(Reply { ticket, result: result.map(|text| clean(text, &prompt.after)) });
                }
            }
        });
        self.jobs = Some(sender);
    }

    pub fn available(&self) -> bool {
        self.jobs.is_some()
    }

    /// Replaces any earlier request. Returns the ticket of the reply.
    pub fn send(&mut self, job: Job) -> Option<u64> {
        let ticket = self.latest.fetch_add(1, Ordering::Relaxed) + 1;
        self.jobs.as_ref()?.send((ticket, job)).ok()?;
        Some(ticket)
    }

    /// Nothing asked so far is wanted any more.
    pub fn cancel(&mut self) {
        self.latest.fetch_add(1, Ordering::Relaxed);
    }
}
