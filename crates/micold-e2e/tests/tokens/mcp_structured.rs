//! #2225 T018 (US2 s1-s3, FR-002 (6)(7), FR-007): MCP `create_session` and `create_worktree` on a
//! real stack. A Claude Code session is created through the client API first, for its MCP binding
//! file: the test reads the micold tool server's address and the session's token from it (as
//! `relay.rs` does for the upstreams), calls both tools as the agent's MCP client would, with
//! `structured` omitted and `false`, and reads each new session's kind back through the client API.
//! Omitted is structured; `false` is a terminal session. Then (D23) the agent drives the structured
//! session it created with the session tools: `send_session_input` delivers a message,
//! `read_session_output` reads it back from the transcript, and `interrupt_session` reaches the
//! user's confirmation (no window answers here) instead of failing for want of a terminal.

use std::time::Duration;

use micold_e2e::fleet::cluster::{Cluster, PortForward};
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::json;

use crate::relay::binding_files;
use crate::support::{claude_sessions_lock, cloned_project, ok, tools_of, Api, DAEMONS};
pub(crate) use micold_e2e::platform::mcp_tools::Tools;

/// The client API's id and `kind` of session `id` (an MCP session id), once it is listed.
/// Asks on a new connection each time: a connection left unread while a tool call waits (the
/// interrupt's 60 s confirmation) can be dropped by the orchestrator as a slow reader.
pub(crate) fn listed(api: &Api, id: &str) -> (String, String) {
    api.until(
        &format!("session {id} listed"),
        Duration::from_secs(60),
        || {
            let listed = api.connect().ask(json!({"type":"list_sessions"})).ok()?;
            listed["rows"]
                .as_array()?
                .iter()
                .find(|r| r["id"].as_str().is_some_and(|s| s.ends_with(id)))
                .and_then(|r| Some((r["id"].as_str()?.to_owned(), r["kind"].as_str()?.to_owned())))
        },
    )
}

/// The sessions a test created, ended when it ends, passed or not: the suite's later tests share
/// this daemon and project and find their session's binding file among every running CLI's.
pub(crate) struct Ending<'a> {
    api: &'a Api,
    daemon: String,
    ids: Vec<String>,
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        let mut ws = self.api.connect();
        for id in &self.ids {
            let reply = ws.ask(json!({"type":"end_session","daemon":self.daemon,"session":id}));
            if !std::thread::panicking() {
                ok(reply.expect("end_session"), "end_session");
            }
        }
    }
}

/// A Claude Code session in a fresh clone's default location, created through the client API, and
/// the micold tool server as that session's MCP client reaches it.
pub(crate) struct Caller<'a> {
    pub(crate) tools: Tools,
    /// The sessions to end when the test ends, the caller first.
    pub(crate) ids: Ending<'a>,
    _forward: PortForward,
}

/// [`Caller`] on the first daemon: the caller of a test of the agent tools on a real stack.
pub(crate) fn claude_caller<'a>(cluster: &Cluster, api: &'a Api) -> Caller<'a> {
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    let mut ws = api.connect();
    let daemon = DAEMONS[0].to_owned();
    api.wait_online(&daemon, Duration::from_secs(120));
    let project = cloned_project(api, &mut ws, &daemon, "https://github.com/octo/repo");
    let location = api.until(
        "the project's default location",
        Duration::from_secs(60),
        || {
            let reply = api.connect().ask(json!({"type":"subscribe"})).ok()?;
            reply["snapshot"]["locations"]
                .as_array()?
                .iter()
                .find(|l| l["project_id"] == json!(project) && l["is_default"] == json!(true))
                .and_then(|l| l["id"].as_str().map(str::to_owned))
        },
    );

    // Any Claude Code session gives an MCP binding file.
    let created = ok(
        ws.ask(
            json!({"type":"create_session","daemon":daemon,"project":project,
            "location":location,"kind":{"provider":"claude_code"}}),
        )
        .expect("create_session"),
        "create_session",
    );
    assert_eq!(created["type"], "session_created", "{created}");
    let files = api.until(
        "the caller's MCP binding file",
        Duration::from_secs(60),
        || {
            let files = binding_files(cluster);
            (!files.is_empty()).then_some(files)
        },
    );
    let (tools, forward) = tools_of(cluster, api, &files[0]);
    let ids = Ending {
        api,
        daemon,
        ids: vec![created["session"]
            .as_str()
            .expect("a session id")
            .to_owned()],
    };
    Caller {
        tools,
        ids,
        _forward: forward,
    }
}

#[test]
fn mcp_created_claude_sessions_are_structured_unless_structured_false() {
    let Some(cluster) = cluster_or_skip("tokens::mcp_structured") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let Caller {
        tools,
        ids: mut created_ids,
        _forward,
    } = claude_caller(&cluster, &api);

    // US2 s1, s3: create_session in a worktree of its own. The caller holds the project root and
    // a worktree has one session (spec 2415: no agent lifts that), so each gets a fresh worktree.
    let mut structured_session = None;
    let mut structured_worktree = String::new();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for (structured, expected) in [(None, "structured"), (Some(false), "terminal")] {
        let label = if structured.is_some() { "t" } else { "s" };
        let made = tools.call(
            "create_worktree",
            json!({"branch": format!("mcp-cs-{label}-{stamp}")}),
        );
        let worktree = made["ref"].as_str().expect("a worktree ref").to_owned();
        let mut args = json!({"worktree": worktree, "ai_cli":"claude_code"});
        if let Some(flag) = structured {
            args["structured"] = json!(flag);
        }
        let out = tools.call("create_session", args);
        let id = out["session"].as_str().expect("a session id").to_owned();
        let (row, kind) = listed(&api, &id);
        created_ids.ids.push(row);
        assert_eq!(kind, expected, "create_session {structured:?}");
        if structured.is_none() {
            structured_session = Some(id);
            structured_worktree = worktree;
        }
    }

    // Spec 2415, FR-001: the worktree now has its session; an agent cannot add another with the
    // flag, and the daemon holds one session there afterwards.
    let taken = tools.result(
        "create_session",
        json!({"worktree": structured_worktree, "ai_cli":"claude_code",
               "allow_additional_session": true}),
    );
    assert_eq!(
        taken["structuredContent"]["error"]["category"],
        json!("refused_by_policy"),
        "an agent's allow_additional_session is refused: {taken}"
    );

    // D23: the session tools drive the structured session.
    let target = structured_session.expect("a structured session");
    let text = "Say hello from the e2e test.";
    api.until(
        "send_session_input to the structured session",
        Duration::from_secs(120),
        || {
            let result = tools.result(
                "send_session_input",
                json!({"session": target, "text": text}),
            );
            (result["isError"] == json!(false)).then_some(())
        },
    );
    api.until(
        "the message in read_session_output",
        Duration::from_secs(120),
        || {
            let out = tools.call(
                "read_session_output",
                json!({"session": target, "lines": 200}),
            );
            out["lines"]
                .as_array()?
                .iter()
                .any(|l| l.as_str() == Some(&format!("> {text}")))
                .then_some(())
        },
    );
    let interrupted = tools.result("interrupt_session", json!({"session": target}));
    assert_eq!(
        interrupted["structuredContent"]["error"]["category"],
        json!("needs_confirmation"),
        "interrupt_session reaches the confirmation: {interrupted}"
    );

    // US2 s2: create_worktree that starts a session.
    for (structured, expected) in [(None, "structured"), (Some(false), "terminal")] {
        let label = if structured.is_some() { "t" } else { "s" };
        let mut args = json!({"branch": format!("mcp-{label}-{stamp}"), "ai_cli":"claude_code"});
        if let Some(flag) = structured {
            args["structured"] = json!(flag);
        }
        let out = tools.call("create_worktree", args);
        let id = out["session"].as_str().expect("a session id").to_owned();
        let (row, kind) = listed(&api, &id);
        created_ids.ids.push(row);
        assert_eq!(kind, expected, "create_worktree {structured:?}");
    }

    drop(created_ids);
}
