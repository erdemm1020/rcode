//! The integrated terminal: a pseudo-terminal and an emulated screen.
mod input;
mod panel;
mod pty;
mod screen;

pub use input::{encode_key, encode_mouse, encode_paste};
pub use panel::{Panel, Session};
pub use pty::{Pty, Shell, Signal};
pub use screen::Screen;
