//! Suggestions written by a language model, shown after the cursor.
//! Nothing is sent anywhere unless `[ai] enabled` is set.
pub mod claude;
mod context;
mod worker;

pub use context::{Prompt, allowed, build, clean};
pub use worker::{Backend, Job, Reply, Suggester};
