//! Peer calls: the MCP tools across the daemons of one project (feature 1727).
//!
//! Contract: `specs/1727-mcp-across-daemons/contracts/peer.md`. Pure types and rules only: the
//! operations a caller daemon asks the orchestrator for, the replies, the text form of a
//! daemon-qualified ref, the project scope rule and the row shaping.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mcp::errors::ErrorCategory;
use crate::mcp::tools::{LineCount, NonEmptyText, StartSession};
use crate::project_identity::ProjectIdentity;
use crate::protocol::messages::LossSummary;
use crate::protocol::routing::{ListKind, MissingDaemon, MissingReason, WireDaemonId};

/// A JSON value carried as text: the control frames are postcard, which cannot hold a
/// `serde_json::Value`, so a tool's own JSON rides as its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JsonBlob(String);

impl JsonBlob {
    /// Wrap `value`.
    pub fn new(value: &Value) -> Self {
        Self(value.to_string())
    }

    /// The value, or `Null` for text that is not JSON (never produced by [`JsonBlob::new`]).
    pub fn value(&self) -> Value {
        serde_json::from_str(&self.0).unwrap_or(Value::Null)
    }
}

/// A session or worktree on one daemon, by that daemon's own ref.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerTarget {
    /// The daemon that holds it.
    pub daemon: WireDaemonId,
    /// Its ref on that daemon (no daemon prefix).
    pub local_ref: String,
}

/// What a `Read` asks of one session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadOp {
    /// `get_session`.
    GetSession,
    /// `read_session_output`.
    ReadOutput {
        /// How many of the last lines.
        lines: LineCount,
    },
}

/// A change `Prepare` validates and `Commit` runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActOp {
    /// `rename_worktree`.
    RenameWorktree {
        /// The new name.
        name: String,
    },
    /// `send_session_input`; the text never appears in a `Debug` print.
    SendInput {
        /// What to type.
        text: NonEmptyText,
    },
    /// `stop_session`.
    StopSession,
    /// `interrupt_session`.
    InterruptSession,
    /// `delete_session`.
    DeleteSession,
    /// `delete_worktree`.
    DeleteWorktree {
        /// Stop the worktree's sessions first.
        stop_sessions: bool,
        /// Delete its branch too.
        delete_branch: bool,
    },
}

/// What a caller daemon asks the orchestrator (data-model E1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerOp {
    /// Rows of every daemon of the project.
    List {
        /// Sessions or worktrees.
        kind: ListKind,
    },
    /// Read one session on one daemon.
    Read {
        /// The session.
        target: PeerTarget,
        /// What to read.
        op: ReadOp,
    },
    /// Validate an act; change nothing.
    Prepare {
        /// The target.
        target: PeerTarget,
        /// The act.
        act: ActOp,
    },
    /// Run a prepared act.
    Commit {
        /// The target.
        target: PeerTarget,
        /// The act, as prepared.
        act: ActOp,
        /// The id `Prepared` returned.
        prepared: u64,
    },
    /// Resumable sessions of every daemon of the project.
    ListResumable,
    /// `start_session` on a worktree of another daemon.
    Start {
        /// The worktree.
        worktree: PeerTarget,
        /// The session to start.
        session: StartSession,
    },
}

/// What the orchestrator answers a successful call with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerReply {
    /// Rows (a JSON array) of the daemons asked, and the ones that could not be.
    Rows {
        /// The rows, each already naming its daemon.
        rows: JsonBlob,
        /// Daemons of the project that were not asked or did not answer.
        unreachable: Vec<MissingDaemon>,
    },
    /// One read row or output.
    Value(JsonBlob),
    /// An act validated; nothing changed.
    Prepared {
        /// Valid for one `Commit`.
        id: u64,
        /// How a prompt names the target.
        target_label: String,
        /// What a delete would lose.
        loss: Option<LossSummary>,
        /// The act would change nothing.
        noop: bool,
    },
    /// A committed act's answer.
    Done(JsonBlob),
}

/// A failed peer call: one of the existing categories, never a new one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerError {
    /// The category.
    pub category: ErrorCategory,
    /// The message the tool answers with.
    pub message: String,
    /// The daemon it concerns, if any.
    pub daemon: Option<WireDaemonId>,
}

/// `<daemon>:<local ref>`.
pub fn qualify_ref(daemon: &WireDaemonId, local_ref: &str) -> String {
    format!("{daemon}:{local_ref}")
}

/// Split a ref at its first `:` when the part before it is a valid daemon id.
pub fn split_ref(text: &str) -> (Option<WireDaemonId>, &str) {
    match text.split_once(':') {
        Some((prefix, rest)) => match WireDaemonId::new(prefix) {
            Ok(daemon) => (Some(daemon), rest),
            Err(_) => (None, text),
        },
        None => (None, text),
    }
}

/// The remote daemon a ref names and its local ref; a ref with no prefix, or the caller's own
/// daemon as prefix, is local (`None`).
pub fn remote_target<'a>(text: &'a str, own: &WireDaemonId) -> (Option<WireDaemonId>, &'a str) {
    match split_ref(text) {
        (Some(d), rest) if &d == own => (None, rest),
        other => other,
    }
}

/// The scope rule (FR-004): a target is reachable only in the caller's project.
pub fn in_scope(caller: &ProjectIdentity, target: &ProjectIdentity) -> bool {
    caller == target
}

/// Name the daemon on every object row and qualify its `ref`, when a gateway exists; rows stay as
/// they are otherwise (FR-009, research R4).
pub fn qualify_rows(rows: &mut [Value], daemon: &WireDaemonId, gateway: bool) {
    if !gateway {
        return;
    }
    for row in rows {
        let Some(object) = row.as_object_mut() else {
            continue;
        };
        object.insert("daemon".into(), Value::String(daemon.to_string()));
        if let Some(Value::String(r)) = object.get("ref") {
            let qualified = qualify_ref(daemon, r);
            object.insert("ref".into(), Value::String(qualified));
        }
    }
}

/// The message of a daemon that could not be asked.
pub fn unreachable_message(daemon: &WireDaemonId, reason: &MissingReason) -> String {
    format!("daemon {daemon} unreachable: {reason}")
}

/// The message of a `Commit` or `Start` whose outcome is not known.
pub fn outcome_unknown_message(daemon: &WireDaemonId) -> String {
    format!("daemon {daemon}: outcome unknown")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn daemon(id: &str) -> WireDaemonId {
        WireDaemonId::new(id).unwrap()
    }

    #[test]
    fn qualify_and_split_round_trip() {
        let text = qualify_ref(&daemon("build-box"), "feat-x");
        assert_eq!(text, "build-box:feat-x");
        assert_eq!(split_ref(&text), (Some(daemon("build-box")), "feat-x"));
    }

    #[test]
    fn split_ref_table() {
        let cases: [(&str, Option<&str>, &str); 5] = [
            ("5f3c-uuid", None, "5f3c-uuid"),
            ("a:b:c", Some("a"), "b:c"),
            ("Bad Id:x", None, "Bad Id:x"),
            (":x", None, ":x"),
            ("box:", Some("box"), ""),
        ];
        for (text, want_daemon, want_ref) in cases {
            let (d, r) = split_ref(text);
            assert_eq!(d, want_daemon.map(daemon), "{text}");
            assert_eq!(r, want_ref, "{text}");
        }
    }

    #[test]
    fn own_daemon_prefix_is_local() {
        let own = daemon("mine");
        assert_eq!(remote_target("mine:feat", &own), (None, "feat"));
        assert_eq!(
            remote_target("other:feat", &own),
            (Some(daemon("other")), "feat")
        );
        assert_eq!(remote_target("feat", &own), (None, "feat"));
    }

    #[test]
    fn scope_is_identity_equality() {
        let a = ProjectIdentity::new("remote:github.com/o/r").unwrap();
        let b = ProjectIdentity::new("remote:github.com/o/other").unwrap();
        assert!(in_scope(&a, &a.clone()));
        assert!(!in_scope(&a, &b));
    }

    #[test]
    fn rows_are_qualified_only_with_a_gateway() {
        let rows = vec![json!({"ref": "feat", "state": "idle"}), json!({"x": 1})];
        let mut with = rows.clone();
        qualify_rows(&mut with, &daemon("d1"), true);
        assert_eq!(
            with[0],
            json!({"daemon": "d1", "ref": "d1:feat", "state": "idle"})
        );
        assert_eq!(with[1], json!({"daemon": "d1", "x": 1}));
        let mut without = rows.clone();
        qualify_rows(&mut without, &daemon("d1"), false);
        assert_eq!(without, rows);
    }

    #[test]
    fn reason_texts() {
        let d = daemon("box");
        for (reason, word) in [
            (MissingReason::Offline, "offline"),
            (MissingReason::NeedsUpdate, "needs-update"),
            (MissingReason::Timeout, "timeout"),
        ] {
            assert_eq!(
                unreachable_message(&d, &reason),
                format!("daemon box unreachable: {word}")
            );
        }
        assert_eq!(outcome_unknown_message(&d), "daemon box: outcome unknown");
    }

    #[test]
    fn ops_round_trip_on_both_wires_and_redact_text() {
        let op = PeerOp::Prepare {
            target: PeerTarget {
                daemon: daemon("box"),
                local_ref: "s1".into(),
            },
            act: ActOp::SendInput {
                text: NonEmptyText::new("secret words").unwrap(),
            },
        };
        let wire = serde_json::to_string(&op).unwrap();
        assert_eq!(serde_json::from_str::<PeerOp>(&wire).unwrap(), op);
        let bytes = postcard::to_stdvec(&op).unwrap();
        assert_eq!(postcard::from_bytes::<PeerOp>(&bytes).unwrap(), op);
        assert!(!format!("{op:?}").contains("secret"));
        assert_eq!(
            serde_json::from_value::<PeerOp>(json!({"List": {"kind": "sessions"}})).unwrap(),
            PeerOp::List {
                kind: ListKind::Sessions
            }
        );
    }

    #[test]
    fn replies_and_errors_round_trip_on_postcard() {
        let e = PeerError {
            category: ErrorCategory::NotFound,
            message: "m".into(),
            daemon: Some(daemon("box")),
        };
        let back: PeerError = postcard::from_bytes(&postcard::to_stdvec(&e).unwrap()).unwrap();
        assert_eq!(back, e);
        let r = PeerReply::Prepared {
            id: 3,
            target_label: "t".into(),
            loss: None,
            noop: false,
        };
        let back: PeerReply = postcard::from_bytes(&postcard::to_stdvec(&r).unwrap()).unwrap();
        assert_eq!(back, r);
    }
}
