//! The seam between a structured session's lifecycle (process, turns, history, prompts) and the
//! wire protocol its CLI speaks (#2740 FR-002).
//!
//! [`StructuredSession`](super::StructuredSession) owns the child, the reader threads and the turn
//! state; a [`StructuredBackend`] owns what bytes go to stdin and what a line from stdout means.
//! Claude's stream-json is the code that was inline before, moved here unchanged. The ACP backend
//! ([`acp`], JSON-RPC over stdio, agent-neutral) is the second implementation; Antigravity is its
//! first agent.

pub mod acp;

use std::path::Path;
use std::sync::Arc;

use micold_core::sessions::session::AiCli;
use micold_core::sessions::structured::attachment::ImageAttachment;
use micold_core::sessions::structured::control::{encode_initialize, encode_interrupt};
use micold_core::sessions::structured::{encode_user_message, parse_line, StructuredEvent};
use micold_core::sessions::structured::{parse_receipt, Receipt};
use uuid::Uuid;

/// What one line of the CLI's stdout leads to: the events it is, what it says of a user message the
/// CLI was given, and the lines to write back to the CLI's stdin in answer (a request that follows a
/// response, a reply to the CLI's own request).
#[derive(Debug, Default, PartialEq)]
pub struct LineOutcome {
    pub events: Vec<StructuredEvent>,
    pub receipt: Option<Receipt>,
    pub writes: Vec<String>,
}

/// What a backend needs to know about the session it serves, beyond its CLI.
#[derive(Debug, Clone, Copy)]
pub struct BackendStart<'a> {
    /// The session's working directory.
    pub cwd: &'a Path,
    /// The provider's own id of the conversation to resume (an ACP `sessionId`), if any.
    pub resume: Option<&'a str>,
}

/// The wire protocol of one CLI's structured mode.
pub trait StructuredBackend: Send + Sync {
    /// One line the CLI wrote to stdout, typed. Never fails: a line it cannot read is an event too.
    fn decode_line(&self, line: &str) -> StructuredEvent;

    /// One line the CLI wrote to stdout, with what it asks of the daemon in answer. A stateless
    /// protocol is just [`Self::decode_line`]; a request/response one overrides this.
    fn on_line(&self, line: &str) -> LineOutcome {
        LineOutcome {
            events: vec![self.decode_line(line)],
            ..LineOutcome::default()
        }
    }

    /// The provider's own id of the conversation this process runs, once known.
    fn provider_session_id(&self) -> Option<String> {
        None
    }

    /// The line (newline included) that delivers `text` and `images` as one user message.
    /// `uuid` names it in the CLI's receipts, where the protocol has them (#3218).
    fn encode_user_message(&self, text: &str, images: &[ImageAttachment], uuid: Uuid) -> String;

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

    fn on_line(&self, line: &str) -> LineOutcome {
        match parse_receipt(line) {
            // No event: the history has the message's own note instead (#3218 R1).
            Some(receipt) => LineOutcome {
                receipt: Some(receipt),
                ..LineOutcome::default()
            },
            None => LineOutcome {
                events: vec![self.decode_line(line)],
                ..LineOutcome::default()
            },
        }
    }

    fn encode_user_message(&self, text: &str, images: &[ImageAttachment], uuid: Uuid) -> String {
        encode_user_message(text, images, uuid)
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
pub fn backend_for(cli: AiCli, start: &BackendStart) -> Option<Arc<dyn StructuredBackend>> {
    match cli {
        AiCli::ClaudeCode => Some(Arc::new(ClaudeBackend)),
        // Antigravity's `agy acp`: the agent command, arguments and home are the provider's; the
        // leading-slash escape is its dialect (contracts/agy-acp.md).
        AiCli::Antigravity => Some(Arc::new(acp::AcpBackend::new(acp::AcpOptions {
            cwd: start.cwd.display().to_string(),
            resume: start.resume.map(str::to_string),
            escape_leading_slash: true,
        }))),
        AiCli::Copilot | AiCli::Pi | AiCli::Codex | AiCli::OpenCode => None,
    }
}
