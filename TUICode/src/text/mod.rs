//! Text model. No ratatui/crossterm dependency here.
mod document;
mod edit;
mod history;
mod io;
pub mod layout;
mod log;
mod movement;
pub mod search;

pub use document::{Document, LineEnding};
pub use io::Stamp;
pub use log::TextEdit;
pub use movement::{Motion, is_identifier};
