//! Searching the project folder, off the main thread.
mod definitions;
mod files;
mod grep;
mod linked;
mod lookup;
mod worker;

pub use definitions::{Place, Scope, choose, definitions, scope};
pub use files::{list_files, rank_files};
pub use grep::{Hit, MAX_HITS, grep, preview};
pub use linked::linked_file;
pub use lookup::{Finder, Found, Lookup, Purpose};
pub use worker::{Reply, Request, Results, Searcher};
