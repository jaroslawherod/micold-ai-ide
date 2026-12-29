//! The running sessions, and the gate each one's starts and stops are serialized by.
//!
//! The part has its own lock, above the core: input for a running session takes this lock and
//! not the core's, so a section of the core lock that takes long does not delay it. Sessions are
//! added and removed only while the core lock is held too, so a section of the core lock sees a
//! set that does not change under it. A gate is waited for with no lock held.

use std::collections::HashMap;
use std::sync::Arc;

use micold_core::sessions::session::SessionId;

use crate::platform::ranked_lock::{ranks, RankedGuard, RankedMutex};

/// One session's gate.
pub type Gate = Arc<tokio::sync::Mutex<()>>;

/// The running sessions, keyed by id; `S` is what the daemon keeps of each.
pub struct LiveSessions<S> {
    sessions: RankedMutex<HashMap<SessionId, S>>,
    gates: RankedMutex<HashMap<SessionId, Gate>>,
}

impl<S> Default for LiveSessions<S> {
    fn default() -> Self {
        Self {
            sessions: RankedMutex::new(ranks::SESSIONS, HashMap::new()),
            gates: RankedMutex::new(ranks::SESSION_GATES, HashMap::new()),
        }
    }
}

impl<S> LiveSessions<S> {
    pub fn lock(&self) -> RankedGuard<'_, HashMap<SessionId, S>> {
        self.sessions.lock()
    }

    /// The gate of `session`, the same one to every caller.
    pub fn gate(&self, session: SessionId) -> Gate {
        Arc::clone(self.gates.lock().entry(session).or_default())
    }

    /// Every session's gate.
    pub fn gates(&self) -> Vec<Gate> {
        self.gates.lock().values().map(Arc::clone).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> SessionId {
        SessionId(uuid::Uuid::from_u128(n))
    }

    #[test]
    fn a_session_has_one_gate_and_sessions_do_not_share_it() {
        let live = LiveSessions::<()>::default();
        assert!(Arc::ptr_eq(&live.gate(id(1)), &live.gate(id(1))));
        assert!(!Arc::ptr_eq(&live.gate(id(1)), &live.gate(id(2))));
    }

    #[test]
    fn a_held_gate_does_not_hold_the_part() {
        let live = LiveSessions::<u8>::default();
        let gate = live.gate(id(1));
        let _held = gate.try_lock().expect("free");
        live.lock().insert(id(1), 7);
        assert_eq!(live.lock().get(&id(1)), Some(&7));
    }
}
