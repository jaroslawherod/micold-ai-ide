//! #2740 T008 — the `StructuredBackend` seam: what a structured session's wire protocol does, behind
//! one trait, with Claude's stream-json as the one implementation today. The Claude backend is the
//! old code unchanged, so each method must equal the `micold-core` function it delegates to.

use micold_core::sessions::session::AiCli;
use micold_core::sessions::structured::attachment::admit;
use micold_core::sessions::structured::control::{encode_initialize, encode_interrupt};
use micold_core::sessions::structured::{encode_user_message, parse_line};
use micold_daemon::sessions::structured::backend::{backend_for, BackendStart, StructuredBackend};

fn start() -> BackendStart<'static> {
    BackendStart {
        cwd: std::path::Path::new("/work"),
        resume: None,
    }
}

const LINES: [&str; 4] = [
    r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
    r#"{"type":"result","subtype":"success","is_error":false}"#,
    "not json at all",
    r#"{"type":"something_new"}"#,
];

#[test]
fn claude_code_has_a_backend_that_decodes_like_parse_line() {
    let backend = backend_for(AiCli::ClaudeCode, &start()).expect("Claude Code has a backend");
    for line in LINES {
        assert_eq!(backend.decode_line(line), parse_line(line), "{line}");
    }
}

#[test]
fn the_claude_backend_encodes_like_the_core_functions() {
    let backend = backend_for(AiCli::ClaudeCode, &start()).expect("Claude Code has a backend");
    let picture = admit(&[], "p.png", b"\x89PNG\r\n\x1a\n-".to_vec()).expect("a picture");
    for (text, images) in [("hello", vec![]), ("look", vec![picture])] {
        assert_eq!(
            backend.encode_user_message(text, &images, uuid::Uuid::nil()),
            encode_user_message(text, &images, uuid::Uuid::nil())
        );
    }
    assert_eq!(backend.encode_interrupt("r-1"), encode_interrupt("r-1"));
    assert_eq!(
        backend.encode_initialize("r-2"),
        Some(encode_initialize("r-2"))
    );
}

#[test]
fn a_cli_without_a_structured_wire_has_no_backend() {
    for cli in [AiCli::Copilot, AiCli::Pi, AiCli::Codex, AiCli::OpenCode] {
        assert!(backend_for(cli, &start()).is_none(), "{cli:?}");
    }
}

/// The trait is object safe and shareable across the reader thread and the writers.
#[test]
fn a_backend_is_a_shareable_trait_object() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    assert_send_sync::<dyn StructuredBackend>();
}
