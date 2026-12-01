//! Searching the project folder, off the main thread.
mod files;
mod grep;
mod worker;

pub use files::{list_files, rank_files};
pub use grep::{Hit, MAX_HITS, grep};
pub use worker::{Reply, Request, Results, Searcher};
