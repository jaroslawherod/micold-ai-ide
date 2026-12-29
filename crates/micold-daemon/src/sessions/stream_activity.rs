//! What a structured process did last that moves none of its states (#3157): the events of its
//! stream, and the tool calls still waiting for their result. The stuck rule reads it, so that a
//! long build or a subagent is not taken for silence.

use std::collections::HashSet;
use std::sync::Mutex;

use micold_core::platform::clock::{self, Uptime};
use micold_core::sessions::structured::{ContentBlock, StructuredEvent};

#[derive(Default)]
struct Seen {
    at: Option<Uptime>,
    /// The ids of the tool calls with no result yet.
    calls: HashSet<String>,
}

/// The stream activity of one process. Its own lock: the stdout reader writes it.
#[derive(Default)]
pub struct StreamActivity(Mutex<Seen>);

impl StreamActivity {
    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The process wrote `event`. The calls of a subagent are in the stream as its own events, and
    /// count like the session's.
    pub fn note(&self, event: &StructuredEvent) {
        let mut seen = self.seen();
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
    }

    /// When the process was last seen to do something, and whether a tool call of it is still open.
    pub fn of(&self) -> (Option<Uptime>, bool) {
        let seen = self.seen();
        (seen.at, !seen.calls.is_empty())
    }
}
