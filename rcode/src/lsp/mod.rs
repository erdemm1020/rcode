//! A small Language Server Protocol client. No interface code here.
mod client;
mod connection;
mod features;
mod manager;
pub mod position;
mod protocol;
mod receive;
mod requests;
pub mod transport;
pub mod uri;

pub use client::Incoming;
pub use connection::{Connection, Connector, root_for, spawn};
pub use features::{CodeAction, Said};
pub use manager::{Manager, Snapshot};
pub use protocol::{CompletionItem, Diagnostic, Location, TextChange, WorkspaceEdit};
pub use receive::Event;
pub use requests::Ask;
