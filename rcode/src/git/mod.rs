//! Git, through the `git` command, off the main thread.
mod diff;
mod panel;
mod repo;
mod worker;

pub use diff::{Change, Hunk, diff_lines, lines, markers, unified};
pub use panel::{ChangeRow, changes, parse_changes};
pub use repo::{FileState, Status, base_content, parse_status, project_diff, status};
pub use worker::{Job, Reply, Worker};
