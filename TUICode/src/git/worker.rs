//! The thread running git and comparing texts.
use super::panel::{self, ChangeRow, changes};
use super::unified;
use super::{Change, Status, base_content, diff_lines, lines, markers, project_diff, status};
use ropey::Rope;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

pub enum Job {
    Status(PathBuf),
    /// The committed text of a file.
    Base {
        file: PathBuf,
        generation: u64,
    },
    /// What changed in a document since `base`.
    Marks {
        doc: usize,
        revision: u64,
        base: Arc<String>,
        text: Rope,
    },
    FileDiff {
        name: String,
        base: Arc<String>,
        text: Rope,
    },
    ProjectDiff(PathBuf),
    /// The lists of the Git window.
    Changes(PathBuf),
    /// Indexes files, or takes them out, then lists again.
    Stage {
        top: PathBuf,
        rows: Vec<ChangeRow>,
        into: bool,
    },
    Commit {
        top: PathBuf,
        message: String,
    },
    RowDiff {
        top: PathBuf,
        row: ChangeRow,
    },
}

pub enum Reply {
    Status(Option<Status>),
    Base {
        file: PathBuf,
        generation: u64,
        content: Option<Arc<String>>,
    },
    Marks {
        doc: usize,
        revision: u64,
        marks: Vec<(usize, Change)>,
    },
    /// For the Git window: the top of the repository and its changes. `failed`
    /// says why what was asked just before did not happen.
    Changes {
        found: Result<(PathBuf, Vec<ChangeRow>), String>,
        failed: Option<String>,
    },
    Committed(Result<String, String>),
    /// A text to show in a tab.
    View {
        title: String,
        text: Result<String, String>,
    },
}

fn run(job: Job) -> Reply {
    match job {
        Job::Status(dir) => Reply::Status(status(&dir)),
        Job::Base { file, generation } => {
            let content = base_content(&file).map(Arc::new);
            Reply::Base { file, generation, content }
        }
        Job::Marks { doc, revision, base, text } => {
            let text = text.to_string();
            let new = lines(&text);
            let marks = markers(&diff_lines(&lines(&base), &new), new.len());
            Reply::Marks { doc, revision, marks }
        }
        Job::FileDiff { name, base, text } => {
            let text = unified(&name, &lines(&base), &lines(&text.to_string()));
            let title = format!("diff : {name}");
            Reply::View { title, text: Ok(text) }
        }
        Job::Changes(dir) => Reply::Changes { found: changes(&dir), failed: None },
        Job::Stage { top, rows, into } => {
            let failed = panel::stage(&top, &rows, into).err();
            Reply::Changes { found: changes(&top), failed }
        }
        Job::Commit { top, message } => Reply::Committed(panel::commit(&top, &message)),
        Job::RowDiff { top, row } => {
            let title = format!("diff : {}", row.path);
            Reply::View { title, text: panel::difference(&top, &row) }
        }
        Job::ProjectDiff(dir) => {
            Reply::View { title: "diff : projet".into(), text: project_diff(&dir) }
        }
    }
}

#[derive(Default)]
pub struct Worker {
    jobs: Option<Sender<Job>>,
}

impl Worker {
    pub fn start(&mut self, reply: impl Fn(Reply) + Send + 'static) {
        let (sender, jobs) = channel::<Job>();
        thread::spawn(move || jobs.into_iter().for_each(|job| reply(run(job))));
        self.jobs = Some(sender);
    }

    /// False without a thread.
    pub fn send(&self, job: Job) -> bool {
        self.jobs.as_ref().is_some_and(|jobs| jobs.send(job).is_ok())
    }
}
