//! The credential relay and the environment allowlist, through a real session (#2175 M17, US12,
//! US13, SC-018 to SC-020). The daemon image ships the real Claude Code, which cannot sign in to
//! Anthropic in CI, so no model call is made; what a real session does without one is enough: it
//! starts with the MCP binding file the daemon wrote for it, and its environment is the one the
//! daemon built. The test reads that binding file from the daemon's container (the address of the
//! relay and the session's token for each upstream, as the CLI is given them), makes the calls an
//! agent's MCP client would make with them, and reads the fake upstream's log (`/mcp/<name>` on the
//! fake GitHub's listener, `micold_e2e::fake_upstream`) for the header the daemon added.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use micold_e2e::cluster::{http_post, Cluster, HttpReply};
use micold_e2e::env::cluster_or_skip;
use micold_e2e::ws::Ws;
use serde_json::{json, Value};

use crate::support::{claude_sessions_lock, cloned_project, ok, Api, DAEMONS, IDENTITY};

const PROBE_NAME: &str = "SECRET_PROBE";
/// What `ci/tokens.yaml` puts in the daemon's environment.
const PROBE_VALUE: &str = "probe-value";
const METRICS: &str = "fake-upstream-good-metrics-0123456789";
const REPLACED: &str = "fake-upstream-good-replaced-9876543210";
const OTHER: &str = "fake-upstream-good-other-5555555555";
const DAEMON: &str = "daemon-0";
/// What `ci/tokens.yaml` puts in the daemon's environment as `LANG`.
const LANG_VALUE: &str = "C.UTF-8";
/// The first JSON-RPC id this test sends. The real Claude Code also talks to every upstream in its
/// binding file at start-up, with small ids of its own; the test reads only the rows of its calls.
const FIRST_TEST_ID: u64 = 1000;

/// Runs `script` in the daemon's container and returns its standard output.
pub(crate) fn in_daemon(cluster: &Cluster, script: &str) -> String {
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let out = cluster
        .exec(&pod, DAEMON, &["sh", "-c", script])
        .expect("kubectl exec into the daemon");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The processes started with an MCP binding file (the AI CLIs), as `sh` for a `for` loop over
/// `/proc`: `$p` is one of them.
const EACH_SESSION_CLI: &str = "for p in /proc/[0-9]*; do \
    if tr '\\0' '\\n' <$p/cmdline 2>/dev/null | grep -qx -e '--mcp-config'; then ";

/// The binding file paths the AI CLIs in the daemon's container were given.
pub(crate) fn binding_files(cluster: &Cluster) -> Vec<String> {
    let script = format!(
        "{EACH_SESSION_CLI}tr '\\0' '\\n' <$p/cmdline | grep -x -A1 -e '--mcp-config' | tail -n1; fi; done"
    );
    let mut files: Vec<String> = in_daemon(cluster, &script)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/'))
        .map(str::to_owned)
        .collect();
    files.sort();
    files.dedup();
    files
}

/// The environments of the AI CLIs in the daemon's container, one `NAME=value` per line.
pub(crate) fn session_environments(cluster: &Cluster) -> String {
    let script = format!("{EACH_SESSION_CLI}tr '\\0' '\\n' <$p/environ; fi; done");
    in_daemon(cluster, &script)
}

/// What a scan for an AI CLI sees, for a timeout's message: each process of the daemon's container
/// with its parent, state and command line, and the names (never values) of its environment.
fn process_survey(cluster: &Cluster) -> String {
    let survey = in_daemon(
        cluster,
        "for p in /proc/[0-9]*; do \
         echo \"pid ${p#/proc/} $(sed -n 's/^PPid:\\t//p;s/^State:\\t//p' $p/status 2>/dev/null | tr '\\n' ' ') \
         cmd: $(tr '\\0' ' ' <$p/cmdline 2>/dev/null | cut -c1-300) \
         env: $(tr '\\0' '\\n' <$p/environ 2>/dev/null | cut -d= -f1 | tr '\\n' ' ')\"; done",
    );
    format!("--- the daemon container's processes ---\n{survey}")
}

/// Everything the daemon's processes were started with and hold in their environment.
pub(crate) fn every_process(cluster: &Cluster) -> String {
    in_daemon(
        cluster,
        "for p in /proc/[0-9]*; do cat $p/cmdline $p/environ 2>/dev/null | tr '\\0' '\\n'; done",
    )
}

pub(crate) fn default_location(api: &Api, project: &str) -> String {
    api.until(
        "the project's default location",
        Duration::from_secs(60),
        || {
            let mut sub = api.connect();
            let reply = sub.ask(json!({"type":"subscribe"})).ok()?;
            reply["snapshot"]["locations"]
                .as_array()?
                .iter()
                .find(|l| l["project_id"] == json!(project) && l["is_default"] == json!(true))
                .and_then(|l| l["id"].as_str().map(str::to_owned))
        },
    )
}

pub(crate) fn start_session(ws: &mut Ws, daemon: &str, project: &str, location: &str) -> String {
    let created = ok(
        ws.ask(
            json!({"type":"create_session","daemon":daemon,"project":project,
            "location":location,"kind":{"provider":"claude_code"}}),
        )
        .expect("create_session"),
        "create_session",
    );
    assert_eq!(created["type"], "session_created", "{created}");
    created["session"]
        .as_str()
        .expect("a session id")
        .to_owned()
}

/// Ends the sessions a test started, passed or not: `tokens` tests share `daemon-0` and count its
/// AI CLIs, so a session left running makes the next test see two (shape of `git_author.rs`'s
/// `Cleanup`). A session a daemon restart resumed has the id it started with.
pub(crate) struct Ending<'a> {
    pub(crate) api: &'a Api,
    pub(crate) daemon: &'static str,
    pub(crate) sessions: Vec<String>,
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        let mut ws = self.api.connect();
        for id in &self.sessions {
            let reply = ws.ask(json!({"type":"end_session","daemon":self.daemon,"session":id}));
            if !std::thread::panicking() {
                ok(reply.expect("end_session"), "end_session");
            }
        }
    }
}

/// The received names of the session, from the client's session list.
fn env_received(ws: &mut Ws, session: &str) -> Vec<String> {
    let listed = ok(
        ws.ask(json!({"type":"list_sessions"})).expect("list"),
        "list_sessions",
    );
    listed["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|s| s["id"] == json!(session)))
        .unwrap_or_else(|| panic!("session {session} is not listed: {listed}"))["env_received"]
        .as_array()
        .map(|names| {
            names
                .iter()
                .filter_map(|n| n.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// What a session's binding file says about one MCP server: its loopback port, path and token.
pub(crate) struct Entry {
    pub(crate) port: u16,
    pub(crate) path: String,
    pub(crate) token: String,
}

/// The upstream `name`'s entry: the relay's.
fn entry_of(binding: &str, name: &str) -> Entry {
    server_entry(binding, &format!("micold-{name}"))
}

/// The entry of the server listed as `key` (`micold` is the daemon's own tool server).
pub(crate) fn server_entry(binding: &str, key: &str) -> Entry {
    let name = key;
    let document: Value = serde_json::from_str(binding)
        .unwrap_or_else(|e| panic!("the binding file is JSON: {e}: {binding}"));
    let server = &document["mcpServers"][key];
    let url = server["url"]
        .as_str()
        .unwrap_or_else(|| panic!("the binding lists no server for {name}: {document}"));
    let rest = url
        .strip_prefix("http://127.0.0.1:")
        .unwrap_or_else(|| panic!("the relay address is loopback: {url}"));
    let (port, path) = rest.split_once('/').expect("a path after the port");
    let token = server["headers"]["Authorization"]
        .as_str()
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or_else(|| panic!("a relay token for {name}: {server}"));
    Entry {
        port: port.parse().expect("a port"),
        path: format!("/{path}"),
        token: token.to_owned(),
    }
}

/// A JSON-RPC request with an id no other call of this test has (see [`FIRST_TEST_ID`]).
fn rpc(method: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(FIRST_TEST_ID);
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":{}}).to_string()
}

/// A call to the relay as the agent's MCP client makes it: the session's token as `Authorization`.
fn call(
    addr: std::net::SocketAddr,
    path: &str,
    token: &str,
    body: &str,
    extra: &[(&str, &str)],
) -> HttpReply {
    let bearer = format!("Bearer {token}");
    let mut headers = vec![("Authorization", bearer.as_str())];
    headers.extend_from_slice(extra);
    http_post(addr, path, &headers, body).expect("the relay answers")
}

/// The calls of this test that reached the fake upstream at `path`: the real CLI's own start-up
/// calls (small ids) are not among them, so a count is the test's and nothing else's.
fn upstream_rows(api: &Api, path: &str) -> Vec<Value> {
    api.fake_rows()
        .into_iter()
        .filter(|r| r["path"] == json!(path) && r["rpc_id"].as_u64() >= Some(FIRST_TEST_ID))
        .collect()
}

/// Polls until the relay refuses a call with `entry`'s token (not `200`), then makes one more and
/// checks it is refused with `status` and that nothing was forwarded after the first refusal: a
/// call racing the change may still have been forwarded before it, so the count is taken after.
fn assert_refused_for_good(
    api: &Api,
    addr: std::net::SocketAddr,
    entry: &Entry,
    status: u16,
    what: &str,
) -> HttpReply {
    api.until(what, Duration::from_secs(30), || {
        let reply = call(addr, &entry.path, &entry.token, &rpc("tools/list"), &[]);
        (reply.status != 200).then_some(())
    });
    let upstream = format!("/mcp{}", entry.path.trim_start_matches("/u"));
    let forwarded = upstream_rows(api, &upstream).len();
    let again = call(addr, &entry.path, &entry.token, &rpc("tools/list"), &[]);
    assert_eq!(again.status, status, "{what}: {again:?}");
    assert_eq!(
        upstream_rows(api, &upstream).len(),
        forwarded,
        "{what}: a call was forwarded after the refusal"
    );
    again
}

/// SC-020: the basics the daemon gives every child are there.
fn assert_basics(environment: &str, what: &str) {
    for basic in ["PATH=", "HOME=", "TERM=", &format!("LANG={LANG_VALUE}")] {
        assert!(
            environment.contains(basic),
            "{what} lacks {basic}: {environment:?}"
        );
    }
}

#[test]
fn a_real_session_reaches_the_upstream_through_the_relay_and_sees_only_its_environment() {
    let Some(cluster) = cluster_or_skip("tokens::relay") else {
        return;
    };
    let _alone = claude_sessions_lock();
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0].to_owned();
    api.wait_online(&daemon, Duration::from_secs(120));
    ok(
        ws.ask(json!({"type":"update_settings","daemon":daemon,"pull_requests":true,"github_issues":true}))
            .expect("update_settings"),
        "update_settings",
    );
    let project = cloned_project(&api, &mut ws, &daemon, "https://github.com/octo/repo");
    let providers = ok(
        ws.ask(json!({"type":"list_providers","daemon":daemon}))
            .expect("providers"),
        "list_providers",
    );
    assert!(
        providers["rows"].to_string().contains("claude_code"),
        "the daemon image has no Claude Code (#2190): {providers}"
    );
    let location = default_location(&api, &project);

    // Two upstream credentials on the fake upstream, both mapped to the project (US12).
    for (name, value) in [("metrics", METRICS), ("other", OTHER)] {
        let url = format!(
            "http://fake-github.{}.svc:8080/mcp/{name}",
            cluster.namespace
        );
        let list = ok(
            ws.ask(
                json!({"type":"add_upstream_credential","name":name,"url":url,
                "auth":{"header":"X-Api-Key"},"value":value}),
            )
            .expect("add_upstream_credential"),
            "add_upstream_credential",
        );
        assert_eq!(list["type"], "upstream_credential_list", "{list}");
        assert!(
            !list.to_string().contains(value),
            "a value was listed: {list}"
        );
    }
    ok(
        ws.ask(
            json!({"type":"map_project_upstreams","project":IDENTITY,"names":["metrics","other"]}),
        )
        .expect("map_project_upstreams"),
        "map_project_upstreams",
    );

    // The setup script of the project prints its environment (SC-020); it runs beside the session.
    ok(
        ws.ask(json!({"type":"set_project_setup","daemon":daemon,"project":project,"command":"env | sort"}))
            .expect("set_project_setup"),
        "set_project_setup",
    );

    // ---- Session 1: no allowlist ----
    let first = start_session(&mut ws, &daemon, &project, &location);
    let files = api.until(
        "the session's MCP binding file",
        Duration::from_secs(60),
        || {
            let files = binding_files(&cluster);
            (!files.is_empty()).then_some(files)
        },
    );
    assert_eq!(files.len(), 1, "one AI CLI runs: {files:?}");
    let binding = in_daemon(&cluster, &format!("cat {}", files[0]));
    for value in [METRICS, OTHER, REPLACED] {
        assert!(
            !binding.contains(value),
            "the binding file holds an upstream value"
        );
    }
    let metrics = entry_of(&binding, "metrics");
    let other = entry_of(&binding, "other");
    assert_ne!(metrics.token, other.token, "a token for each upstream");
    assert_eq!(metrics.path, "/u/metrics", "{binding}");

    let (_forward, addr) = api.pod_port(metrics.port);

    // SC-018: the call reaches the upstream with the real header; the agent's own is dropped.
    let init = call(addr, &metrics.path, &metrics.token, &rpc("initialize"), &[]);
    assert_eq!(init.status, 200, "initialize through the relay: {init:?}");
    let upstream_session = init
        .header("mcp-session-id")
        .unwrap_or_else(|| panic!("the upstream's session id comes back: {init:?}"))
        .to_owned();
    let listed = call(
        addr,
        &metrics.path,
        &metrics.token,
        &rpc("tools/list"),
        &[("Mcp-Session-Id", upstream_session.as_str())],
    );
    assert_eq!(
        listed.status, 200,
        "a stateful call with the session id: {listed:?}"
    );
    assert!(
        listed.body.contains("ping"),
        "the upstream's reply is unchanged: {listed:?}"
    );
    let called = call(
        addr,
        &metrics.path,
        &metrics.token,
        &rpc("tools/call"),
        &[("Mcp-Session-Id", upstream_session.as_str())],
    );
    assert_eq!(called.status, 200, "a tool call: {called:?}");
    assert!(called.body.contains("pong"), "{called:?}");
    let seen = upstream_rows(&api, "/mcp/metrics");
    assert_eq!(seen.len(), 3, "the upstream saw the three calls: {seen:?}");
    for row in &seen {
        assert_eq!(
            row["credential"], METRICS,
            "the real header was added: {row}"
        );
        assert_eq!(
            row["authorization"], "",
            "the agent's Authorization was dropped: {row}"
        );
        assert_eq!(row["status"], 200, "{row}");
    }

    // SC-019: one upstream's token for another, and a made-up one, are refused; nothing is forwarded.
    let crossed = call(addr, &other.path, &metrics.token, &rpc("initialize"), &[]);
    assert_eq!(crossed.status, 403, "{crossed:?}");
    let invented = call(
        addr,
        &metrics.path,
        "not-a-relay-token",
        &rpc("initialize"),
        &[],
    );
    assert_eq!(invented.status, 403, "{invented:?}");
    assert!(
        upstream_rows(&api, "/mcp/other").is_empty(),
        "the upstream saw nothing for `other`"
    );
    assert_eq!(
        upstream_rows(&api, "/mcp/metrics").len(),
        3,
        "a refused call reached `metrics`"
    );

    // SC-020 and SC-018: the session's environment has the basics and none of the probe or values.
    let environment = session_environments(&cluster);
    assert_basics(&environment, "the session's environment");
    assert!(
        !environment.contains(PROBE_NAME),
        "the probe variable reached the session"
    );
    assert!(
        env_received(&mut ws, &first).is_empty(),
        "nothing allowlisted was received"
    );
    let setup = run_setup(&api, &mut ws, &daemon, &project, &location);
    assert_basics(&setup, "the setup script's environment");
    assert!(
        !setup.contains(PROBE_NAME),
        "the probe variable reached the setup script"
    );

    // FR-010: a replaced credential is used by the next call; a removed one is refused, by name.
    ok(
        ws.ask(json!({"type":"replace_upstream_credential","name":"metrics","value":REPLACED}))
            .expect("replace"),
        "replace_upstream_credential",
    );
    api.until(
        "the replaced value to reach the upstream",
        Duration::from_secs(30),
        || {
            let reply = call(addr, &metrics.path, &metrics.token, &rpc("initialize"), &[]);
            let rows = upstream_rows(&api, "/mcp/metrics");
            (reply.status == 200 && rows.last()?["credential"] == REPLACED).then_some(())
        },
    );
    ok(
        ws.ask(json!({"type":"remove_upstream_credential","name":"other"}))
            .expect("remove"),
        "remove_upstream_credential",
    );
    let gone = assert_refused_for_good(
        &api,
        addr,
        &other,
        502,
        "the removed credential to be refused",
    );
    assert!(
        gone.body.contains("upstream credential other"),
        "the refusal names the credential: {gone:?}"
    );

    // SC-018: no upstream value in any process's command line or environment while the session
    // lives (it is the session that could read them), nor in the logs after it.
    let everything = every_process(&cluster);
    assert!(everything.contains("PATH="), "the scan reached something");
    for value in [METRICS, REPLACED, OTHER] {
        assert!(
            !everything.contains(value),
            "a process holds an upstream value"
        );
    }

    // US12 scenario 3: the session ends, its token is refused.
    ok(
        ws.ask(json!({"type":"end_session","daemon":daemon,"session":first}))
            .expect("end"),
        "end_session",
    );
    assert_refused_for_good(
        &api,
        addr,
        &metrics,
        403,
        "the ended session's token to be refused",
    );

    let logs = [
        ("daemon log", cluster.logs(DAEMON, false).expect("log")),
        (
            "orchestrator log",
            cluster.logs("orchestrator", false).expect("log"),
        ),
    ];
    for (what, text) in &logs {
        for value in [METRICS, REPLACED, OTHER] {
            assert!(!text.contains(value), "the {what} holds an upstream value");
        }
    }
    for reply in ws.replies() {
        for value in [METRICS, REPLACED, OTHER] {
            assert!(
                !reply.contains(value),
                "a client reply held an upstream value: {reply}"
            );
        }
    }

    // ---- Session 2: SECRET_PROBE allowlisted (US13 scenarios 2 and 4) ----
    let reserved = ws
        .ask(json!({"type":"update_project","project":IDENTITY,"patch":{"env_allowlist":["GH_TOKEN"]}}))
        .expect("update_project");
    assert_eq!(reserved["code"], "env_reserved", "{reserved}");
    ok(
        ws.ask(json!({"type":"update_project","project":IDENTITY,"patch":{"env_allowlist":[PROBE_NAME]}}))
            .expect("update_project"),
        "allowlist the probe",
    );
    let second = start_session(&mut ws, &daemon, &project, &location);
    api.until_explained(
        "the second session's environment",
        Duration::from_secs(60),
        || process_survey(&cluster),
        || {
            session_environments(&cluster)
                .contains(&format!("{PROBE_NAME}={PROBE_VALUE}"))
                .then_some(())
        },
    );
    assert_eq!(env_received(&mut ws, &second), [PROBE_NAME]);
    assert_basics(
        &session_environments(&cluster),
        "the second session's environment",
    );

    // SC-019: the first session's token is no key to the second's upstream. The second session
    // is a new task (the first one ended), so its relay token for the same upstream is another;
    // a second live task would need a second worktree, which this suite does not make.
    let theirs = api.until(
        "the second session's binding file",
        Duration::from_secs(60),
        || {
            binding_files(&cluster).iter().find_map(|file| {
                let text = in_daemon(&cluster, &format!("cat {file}"));
                let document: Value = serde_json::from_str(&text).ok()?;
                document["mcpServers"]["micold-metrics"].as_object()?;
                let entry = entry_of(&text, "metrics");
                (entry.token != metrics.token).then_some(entry)
            })
        },
    );
    let (_forward2, addr2) = api.pod_port(theirs.port);
    let before = upstream_rows(&api, "/mcp/metrics").len();
    let stolen = call(addr2, &theirs.path, &metrics.token, &rpc("initialize"), &[]);
    assert_eq!(stolen.status, 403, "{stolen:?}");
    assert_eq!(
        upstream_rows(&api, "/mcp/metrics").len(),
        before,
        "the first session's token reached the second's upstream"
    );
    let own = call(addr2, &theirs.path, &theirs.token, &rpc("initialize"), &[]);
    assert_eq!(own.status, 200, "the second session's own token: {own:?}");

    let setup = run_setup(&api, &mut ws, &daemon, &project, &location);
    assert_basics(&setup, "the second setup run's environment");
    assert!(
        setup.contains(&format!("{PROBE_NAME}={PROBE_VALUE}")),
        "an allowlisted variable reaches the setup script: {setup:?}"
    );
    ok(
        ws.ask(json!({"type":"end_session","daemon":daemon,"session":second}))
            .expect("end"),
        "end_session",
    );
}

/// Runs the project's setup command at `location` and returns its output once it has ended.
fn run_setup(api: &Api, ws: &mut Ws, daemon: &str, project: &str, location: &str) -> String {
    let run = |ws: &mut Ws, kind: &str| {
        ws.ask(json!({"type":kind,"daemon":daemon,"project":project,"location":location}))
            .expect(kind)
    };
    let started = run(ws, "run_setup");
    assert_ne!(started["type"], "error", "run_setup was refused: {started}");
    api.until("the setup script to end", Duration::from_secs(60), || {
        let opened = run(ws, "open_setup");
        let state = opened["run"]["state"].as_str()?;
        (state != "running").then(|| {
            assert_eq!(state, "succeeded", "the setup script failed: {opened}");
            opened["lines"]
                .as_array()
                .map(|lines| {
                    lines
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default()
        })
    })
}
