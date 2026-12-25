//! Peer calls: the MCP tools across the daemons of one project (feature 1727).
//!
//! Contract: `specs/1727-mcp-across-daemons/contracts/peer.md`. Pure types and rules only: the
//! operations a caller daemon asks the orchestrator for, the replies, the text form of a
//! daemon-qualified ref, the project scope rule and the row shaping.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::platform::mcp::errors::ErrorCategory;
use crate::platform::mcp::tools::{LineCount, NonEmptyText, StartSession};
use crate::platform::protocol::messages::LossSummary;
use crate::platform::protocol::routing::{ListKind, MissingDaemon, MissingReason, WireDaemonId};
use crate::workspaces::project_identity::ProjectIdentity;

/// How long a daemon has to create and start a session.
pub const CREATE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(30);

/// How long a daemon has to create a worktree: its setup scripts and submodules run first.
pub const WORKTREE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(300);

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

/// The separator of a coordinator's project-qualified ref, `project / worktree` (#2778, FR-013).
pub const PROJECT_REF_SEPARATOR: &str = " / ";

/// A coordinator's ref of `worktree` in `project`: no daemon in it (FR-013).
pub fn project_ref(project: &str, worktree: &str) -> String {
    format!("{project}{PROJECT_REF_SEPARATOR}{worktree}")
}

/// The project and worktree of a project-qualified ref; `None` when either part is empty or the
/// separator is missing.
pub fn split_project_ref(text: &str) -> Option<(&str, &str)> {
    let (project, worktree) = text.split_once(PROJECT_REF_SEPARATOR)?;
    let (project, worktree) = (project.trim(), worktree.trim());
    (!project.is_empty() && !worktree.is_empty()).then_some((project, worktree))
}

/// Whether a coordinator may work in `project` (FR-010): it is in the selection read when the
/// call is handled. A refusal is `project_not_assigned`.
pub fn project_assigned(selection: &[ProjectIdentity], project: &ProjectIdentity) -> bool {
    selection.contains(project)
}

/// The `parent` a worker's `neighbourhood` reports when its parent is a coordinator (FR-011):
/// role, name and session; never a project or a daemon.
pub fn coordinator_parent(name: &str, session: &str) -> Value {
    serde_json::json!({"role": "coordinator", "name": name, "session": session})
}

/// The keys an answer to a coordinator never carries (FR-013).
const DAEMON_KEYS: [&str; 3] = ["daemon", "daemon_id", "daemon_name"];

/// `text` with each whole-token occurrence of `name` replaced: one touching no letter, digit, `-`
/// or `_`, so a daemon `api` leaves `feat-api` and `apiary` alone.
fn replace_token(text: &str, name: &str, with: &str) -> String {
    if name.is_empty() {
        return text.to_owned();
    }
    let word = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(name) {
        let (before, after) = (&rest[..at], &rest[at + name.len()..]);
        let whole = !out
            .chars()
            .chain(before.chars())
            .next_back()
            .is_some_and(word)
            && !after.chars().next().is_some_and(word);
        out.push_str(before);
        out.push_str(if whole { with } else { name });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Strip every daemon from an answer before it reaches a coordinator (FR-013, research R3): the
/// daemon keys go, a `<daemon>:` ref prefix of a known daemon goes, and any other mention of a
/// known daemon's id becomes `a host`.
pub fn redact_daemons(value: &mut Value, daemons: &[WireDaemonId]) {
    match value {
        Value::Object(map) => {
            for key in DAEMON_KEYS {
                map.remove(key);
            }
            for inner in map.values_mut() {
                redact_daemons(inner, daemons);
            }
        }
        Value::Array(items) => {
            for inner in items {
                redact_daemons(inner, daemons);
            }
        }
        Value::String(text) => {
            if let (Some(d), rest) = split_ref(text) {
                if daemons.contains(&d) {
                    *text = rest.to_owned();
                }
            }
            for daemon in daemons {
                *text = replace_token(text, &daemon.to_string(), "a host");
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_whole_token_daemon_ids_are_redacted() {
        let known = [daemon("api")];
        let mut v = json!({"a":"feat-api on api, apiary, api: ok", "b":"api"});
        redact_daemons(&mut v, &known);
        assert_eq!(v["a"], "feat-api on a host, apiary, a host: ok");
        assert_eq!(v["b"], "a host");
    }

    #[test]
    fn project_refs_name_no_daemon_and_split_back() {
        assert_eq!(project_ref("a", "feat-x"), "a / feat-x");
        assert_eq!(split_project_ref("a / feat-x"), Some(("a", "feat-x")));
        for bad in ["a", "a / ", " / x", "d1:x", ""] {
            assert_eq!(split_project_ref(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_project_outside_the_selection_is_not_assigned() {
        let id = |s: &str| ProjectIdentity::new(s.to_owned()).unwrap();
        let selection = [id("remote:github.com/o/a"), id("remote:github.com/o/b")];
        assert!(project_assigned(&selection, &id("remote:github.com/o/a")));
        assert!(!project_assigned(&selection, &id("remote:github.com/o/c")));
        assert!(!project_assigned(&[], &id("remote:github.com/o/a")));
    }

    #[test]
    fn a_coordinator_parent_names_no_project_and_no_daemon() {
        let parent = coordinator_parent("release", "s-1");
        assert_eq!(
            parent,
            json!({"role":"coordinator","name":"release","session":"s-1"})
        );
        let object = parent.as_object().unwrap();
        assert!(!object.contains_key("project") && !object.contains_key("daemon"));
    }

    #[test]
    fn redaction_table() {
        let known = [daemon("d-east"), daemon("d-west")];
        let cases = [
            (
                json!({"ref":"d-east:feat","daemon":"d-east"}),
                json!({"ref":"feat"}),
            ),
            (
                json!([{"daemon_id":"d-west","state":"running"}]),
                json!([{"state":"running"}]),
            ),
            (
                json!({"error":{"message":"daemon d-west unreachable: gone"}}),
                json!({"error":{"message":"daemon a host unreachable: gone"}}),
            ),
            (json!({"ref":"other:feat"}), json!({"ref":"other:feat"})),
            (json!({"n":3,"ok":true}), json!({"n":3,"ok":true})),
        ];
        for (mut input, want) in cases {
            redact_daemons(&mut input, &known);
            assert_eq!(input, want);
            let text = input.to_string();
            assert!(
                !text.contains("d-east") && !text.contains("d-west"),
                "{text}"
            );
        }
    }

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
