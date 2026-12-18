//! Tabs and panes as the window uses them: the backend's types (`crate::session`) with a ConPTY as
//! the thing that runs each program.

use super::pty::Pty;
use crate::session;

pub type Pane = session::Pane<Pty>;
pub type Tab = session::Tab<Pty>;
pub type Session = session::Session<Pty>;
pub use session::{Place, find_pane};
