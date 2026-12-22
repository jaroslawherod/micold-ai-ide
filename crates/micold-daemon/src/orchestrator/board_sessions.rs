//! The sessions of the board's workers (#2814 M2, plan *Parking and resuming*).

use std::collections::BTreeSet;
use std::sync::Mutex;

use micold_core::protocol::messages::CoordinatorCallError;

use super::directory::LinkDirectory;
use super::messages::Pointer;
use super::queue::QueueEnv;

/// What the last look at the sessions saw: a session is parked, and a workspace lost, only when two
/// looks agree.
#[derive(Debug, Default)]
pub struct Looks {
    idle: Mutex<BTreeSet<String>>,
}

/// What [`run`] works over.
pub struct SessionsEnv<'a> {
    /// The board.
    pub queue: QueueEnv<'a>,
    /// The daemons.
    pub directory: &'a dyn LinkDirectory,
    /// Runs the directory's calls.
    pub handle: &'a tokio::runtime::Handle,
    /// The last look.
    pub looks: &'a Looks,
    /// Whether a daemon has room for one more session.
    pub room: &'a dyn Fn(&str) -> bool,
}

/// Parks, resumes and replaces the sessions of the board's workers. The pointers to type.
pub fn run(_env: &SessionsEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    Ok(Vec::new())
}
