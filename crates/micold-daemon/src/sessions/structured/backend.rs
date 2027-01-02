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

use micold_core::sessions::session::{AiCli, PermissionMode};
use micold_core::sessions::structured::acp::{PermissionOption, PermissionVerdict};
use micold_core::sessions::structured::attachment::ImageAttachment;
use micold_core::sessions::structured::control::{
    encode_apply_effort, encode_initialize, encode_interrupt, encode_set_mode, encode_set_model,
};
use micold_core::sessions::structured::effort::EffortLevel;
use micold_core::sessions::structured::model::ModelChoice;
use micold_core::sessions::structured::permission::PromptCall;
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
    /// Permission requests of the CLI that wait for the user (ACP `session/request_permission`);
    /// each is answered through [`StructuredBackend::encode_permission_reply`].
    pub asks: Vec<PermissionAsk>,
}

/// One permission request of an ACP agent: what the prompt shows, and what the reply needs.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionAsk {
    /// The agent's JSON-RPC id of the request, echoed in the reply.
    pub rpc_id: serde_json::Value,
    /// The tool call it asks about.
    pub call: PromptCall,
    /// The options the agent offered.
    pub options: Vec<PermissionOption>,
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

    /// Whether [`Self::encode_user_message`] carries pictures; `false` refuses a message with any.
    fn carries_pictures(&self) -> bool {
        true
    }

    /// The line (newline included) that delivers `text` and `images` as one user message.
    /// `uuid` names it in the CLI's receipts, where the protocol has them (#3218).
    fn encode_user_message(&self, text: &str, images: &[ImageAttachment], uuid: Uuid) -> String;

    /// The line that asks the CLI to interrupt the turn in progress.
    fn encode_interrupt(&self, request_id: &str) -> String;

    /// The line written right after spawn to ask for the CLI's commands and models, or `None` for
    /// a protocol with no such request.
    fn encode_initialize(&self, request_id: &str) -> Option<String>;

    /// The request that makes the CLI answer later turns with `choice`, or `None` when the CLI has
    /// no such setter (or did not advertise one): the choice then applies to the next session. The
    /// answer must come back as a [`StructuredEvent::ControlResponse`] for `request_id`.
    fn encode_set_model(&self, request_id: &str, choice: &ModelChoice) -> Option<String> {
        Some(encode_set_model(request_id, choice))
    }

    /// The request that sets the effort `level`, or `None` when the CLI has no effort setter.
    fn encode_apply_effort(&self, request_id: &str, level: Option<&EffortLevel>) -> Option<String> {
        Some(encode_apply_effort(request_id, level))
    }

    /// The request that switches the CLI to `mode`, or `None` when the CLI has nothing to switch:
    /// the mode is then Micold's alone (what it prompts for and what it allows itself).
    fn encode_set_mode(&self, request_id: &str, mode: PermissionMode) -> Option<String> {
        Some(encode_set_mode(request_id, mode))
    }

    /// Why switching to `mode` cannot be done, when it cannot: the CLI would keep another mode
    /// while Micold shows this one. `None` for a CLI that can (or whose mode is Micold's alone).
    fn mode_refusal(&self, _mode: PermissionMode) -> Option<String> {
        None
    }

    /// Whether the client must answer the CLI's pending permission requests `cancelled` when it
    /// interrupts (ACP): the CLI waits for each answer and does not end its turn without it.
    fn answers_prompts_on_cancel(&self) -> bool {
        false
    }

    /// The reply to `ask` for `verdict`. Claude asks through its tool server, never on stdout.
    fn encode_permission_reply(&self, _ask: &PermissionAsk, _verdict: PermissionVerdict) -> String {
        String::new()
    }

    /// Whether the CLI's startup handshake is still open, so an interrupt has no session to
    /// cancel and an agent that never answers would hold the turn for good.
    fn handshake_open(&self) -> bool {
        false
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A message with pictures is refused for a CLI whose protocol would drop them (#3520).
    #[test]
    fn only_claude_carries_pictures() {
        let start = BackendStart {
            cwd: std::path::Path::new("/tmp"),
            resume: None,
        };
        let carries = |cli| backend_for(cli, &start).map(|backend| backend.carries_pictures());
        assert_eq!(carries(AiCli::ClaudeCode), Some(true));
        assert_eq!(carries(AiCli::Antigravity), Some(false));
    }
}
