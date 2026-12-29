//! What a session did last that moves none of its states (#3157): the events of its structured
//! stream and its tool hooks, and the tool calls still waiting for their result. The stuck rule
//! reads it, so that a long build or a subagent is not taken for silence.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use micold_core::platform::clock::{self, Uptime};
use micold_core::sessions::session::SessionId;
use micold_core::sessions::structured::{ContentBlock, StructuredEvent};

#[derive(Default)]
struct Seen {
    at: Option<Uptime>,
    /// The ids of the tool calls with no result yet.
    calls: HashSet<String>,
}

/// The stream activity of every session. Its own lock: the stdout readers write it.
#[derive(Clone, Default)]
pub struct StreamActivity(Arc<Mutex<HashMap<SessionId, Seen>>>);

impl StreamActivity {
    fn with<R>(&self, id: SessionId, f: impl FnOnce(&mut Seen) -> R) -> R {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(map.entry(id).or_default())
    }

    /// Something happened in `id`.
    pub fn touch(&self, id: SessionId) {
        self.with(id, |seen| seen.at = Some(clock::now()));
    }

    /// The process of `id` wrote `event`. The calls of a subagent are in the stream as its own
    /// events, and count like the session's.
    pub fn note(&self, id: SessionId, event: &StructuredEvent) {
        self.with(id, |seen| {
            seen.at = Some(clock::now());
            match event {
                StructuredEvent::Assistant { blocks, .. } => {
                    for block in blocks {
                        if let ContentBlock::ToolUse { id, .. } = block {
                            seen.calls.insert(id.clone());
                        }
                    }
                }
                StructuredEvent::User { blocks, .. } => {
                    for block in blocks {
                        if let ContentBlock::ToolResult { tool_use_id, .. } = block {
                            seen.calls.remove(tool_use_id);
                        }
                    }
                }
                // A turn that ended waits for nothing, also one that was interrupted.
                StructuredEvent::Result { .. } | StructuredEvent::TurnEndedWithoutResult => {
                    seen.calls.clear();
                }
                _ => {}
            }
        });
    }

    /// A new process of `id` has none of the calls of the one before.
    pub fn forget_calls(&self, id: SessionId) {
        self.with(id, |seen| seen.calls.clear());
    }

    /// When `id` was last seen to do something, and whether a tool call of it is still open.
    pub fn of(&self, id: SessionId) -> (Option<Uptime>, bool) {
        self.with(id, |seen| (seen.at, !seen.calls.is_empty()))
    }
}
