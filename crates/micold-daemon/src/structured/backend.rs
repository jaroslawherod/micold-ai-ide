//! The seam between a structured session's lifecycle (process, turns, history, prompts) and the
//! wire protocol its CLI speaks (#2740 FR-002).
//!
//! [`StructuredSession`](super::StructuredSession) owns the child, the reader threads and the turn
//! state; a [`StructuredBackend`] owns what bytes go to stdin and what a line from stdout means.
//! Claude's stream-json is the only backend today and is the code that was inline before, moved
//! here unchanged. Antigravity's ACP backend (JSON-RPC over stdio) is the second implementation.

use std::sync::Arc;

use micold_core::session::AiCli;
use micold_core::structured::attachment::ImageAttachment;
use micold_core::structured::control::{encode_initialize, encode_interrupt};
use micold_core::structured::{encode_user_message, parse_line, StructuredEvent};

/// The wire protocol of one CLI's structured mode.
pub trait StructuredBackend: Send + Sync {
    /// One line the CLI wrote to stdout, typed. Never fails: a line it cannot read is an event too.
    fn decode_line(&self, line: &str) -> StructuredEvent;

    /// The line (newline included) that delivers `text` and `images` as one user message.
    fn encode_user_message(&self, text: &str, images: &[ImageAttachment]) -> String;

    /// The line that asks the CLI to interrupt the turn in progress.
    fn encode_interrupt(&self, request_id: &str) -> String;

    /// The line written right after spawn to ask for the CLI's commands and models, or `None` for
    /// a protocol with no such request.
    fn encode_initialize(&self, request_id: &str) -> Option<String>;
}

/// Claude Code's `--output-format stream-json` protocol (contracts/claude-stream-json.md).
#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeBackend;

impl StructuredBackend for ClaudeBackend {
    fn decode_line(&self, line: &str) -> StructuredEvent {
        parse_line(line)
    }

    fn encode_user_message(&self, text: &str, images: &[ImageAttachment]) -> String {
        encode_user_message(text, images)
    }

    fn encode_interrupt(&self, request_id: &str) -> String {
        encode_interrupt(request_id)
    }

    fn encode_initialize(&self, request_id: &str) -> Option<String> {
        Some(encode_initialize(request_id))
    }
}

/// The backend that speaks `cli`'s structured protocol, or `None` for a CLI with no structured
/// mode (or whose backend is not built yet).
pub fn backend_for(cli: AiCli) -> Option<Arc<dyn StructuredBackend>> {
    match cli {
        AiCli::ClaudeCode => Some(Arc::new(ClaudeBackend)),
        AiCli::Copilot | AiCli::Pi | AiCli::Codex | AiCli::OpenCode | AiCli::Antigravity => None,
    }
}
