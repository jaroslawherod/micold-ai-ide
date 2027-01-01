//! #2175 M16 T112, T112a (US12, FR-037 to FR-043, SC-018): over `/api/ws`, the orchestrator keeps
//! named upstream credentials for the MCP relay: no reply, row or file outside the owner-only value
//! file carries a value, every change leaves one `upstream.*` audit row naming the credential,
//! only an Owner changes them, and a real linked daemon is handed only the credentials mapped to
//! the project of its order (a daemon without `mcp-relay/1` is refused, not started without them).
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use micold_core::workspaces::depth::{Depth, Standing};
use std::path::Path;

use micold_core::access::audit::AuditStore;
use micold_core::access::auth::Role;
use micold_core::fleet::record::TenantId;
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_support::{fast, Api, Ws};

const V1: &str = "upstream-secret-ONE111";
const V2: &str = "upstream-secret-TWO222";
const APP: &str = "remote:github.com/acme-org/app";
const LIB: &str = "remote:github.com/other-org/lib";

async fn ask(ws: &mut Ws, request: Value) -> Value {
    let reply = ws.ask(request).await;
    let text = reply.to_string();
    for value in [V1, V2] {
        assert!(!text.contains(value), "a value in a reply: {text}");
    }
    reply
}

fn names(reply: &Value) -> Vec<String> {
    assert_eq!(reply["type"], "upstream_credential_list", "{reply}");
    reply["upstreams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

fn code(reply: &Value) -> &str {
    assert_eq!(reply["type"], "error", "{reply}");
    reply["code"].as_str().unwrap()
}

fn add(id: u64, name: &str, value: &str) -> Value {
    json!({"id":id,"type":"add_upstream_credential","name":name,
        "url":"https://mcp.example.com/mcp",
        "auth":{"header":"Authorization","scheme":"Bearer"},"value":value})
}

#[tokio::test]
async fn no_value_in_any_reply_and_every_change_is_audited() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let empty = ask(&mut ws, json!({"id":1,"type":"list_upstream_credentials"})).await;
    assert!(names(&empty).is_empty());

    let added = ask(&mut ws, add(2, "metrics", V1)).await;
    assert_eq!(names(&added), ["metrics"]);
    let row = &added["upstreams"][0];
    assert_eq!(row["saved"], true);
    assert_eq!(
        row["auth"],
        json!({"header":"Authorization","scheme":"Bearer"})
    );
    assert_eq!(row["url"], "https://mcp.example.com/mcp");

    let dup = ask(&mut ws, add(3, "metrics", V2)).await;
    assert_eq!(code(&dup), "upstream_name_taken");
    let bad = [
        (4, "bad name", V1, "invalid_upstream_name"),
        (5, "x", "a b", "invalid_upstream_value"),
        (6, "x", "  ", "invalid_upstream_value"),
    ];
    for (id, name, value, want) in bad {
        let reply = ask(&mut ws, add(id, name, value)).await;
        assert_eq!(code(&reply), want, "{reply}");
    }
    let url = ask(
        &mut ws,
        json!({"id":7,"type":"add_upstream_credential","name":"x",
            "url":"http://example.com/mcp","auth":{"header":"X-Api-Key"},"value":V1}),
    )
    .await;
    assert_eq!(code(&url), "invalid_upstream_url");
    let auth = ask(
        &mut ws,
        json!({"id":8,"type":"add_upstream_credential","name":"x",
            "url":"https://example.com/mcp","auth":{"header":"bad header"},"value":V1}),
    )
    .await;
    assert_eq!(code(&auth), "invalid_upstream_auth");

    let replaced = ask(
        &mut ws,
        json!({"id":9,"type":"replace_upstream_credential","name":"metrics","value":V2,
            "url":"https://mcp.example.com/v2","auth":{"header":"X-Api-Key"}}),
    )
    .await;
    assert_eq!(
        replaced["upstreams"][0]["url"],
        "https://mcp.example.com/v2"
    );
    assert_eq!(
        replaced["upstreams"][0]["auth"],
        json!({"header":"X-Api-Key"})
    );
    let unknown = ask(
        &mut ws,
        json!({"id":10,"type":"replace_upstream_credential","name":"nope","value":V1}),
    )
    .await;
    assert_eq!(code(&unknown), "not_found");

    let mapped = ask(
        &mut ws,
        json!({"id":11,"type":"map_project_upstreams","project":APP,"names":["metrics"]}),
    )
    .await;
    assert_eq!(mapped["upstreams"][0]["mapped_projects"], json!([APP]));
    let nope = ask(
        &mut ws,
        json!({"id":12,"type":"map_project_upstreams","project":APP,"names":["nope"]}),
    )
    .await;
    assert_eq!(code(&nope), "not_found");

    let removed = ask(
        &mut ws,
        json!({"id":13,"type":"remove_upstream_credential","name":"metrics"}),
    )
    .await;
    assert!(names(&removed).is_empty());

    let data = api.orchestrator.dir.path();
    let values = data.join("upstream-credentials");
    assert_eq!(
        std::fs::read_dir(&values).unwrap().count(),
        0,
        "the removed credential's value file is gone"
    );
    // No value in any file of the data directory, whatever its name.
    for entry in walk(data) {
        let bytes = std::fs::read(&entry).unwrap_or_default();
        for value in [V1, V2] {
            assert!(
                !bytes.windows(value.len()).any(|w| w == value.as_bytes()),
                "{} holds a value",
                entry.display()
            );
        }
    }

    let mut rows = audit_rows(data);
    rows.reverse();
    let actions: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r.action.as_str(), r.target.as_str()))
        .collect();
    assert_eq!(
        actions,
        [
            ("upstream.added", "metrics"),
            ("upstream.replaced", "metrics"),
            ("upstream.mapped", "metrics"),
            ("upstream.removed", "metrics"),
        ]
    );
    assert_eq!(rows[2].detail, APP);
    assert_eq!(
        rows[3].detail, APP,
        "the removal names the projects it unmapped"
    );
    for row in &rows {
        let text = format!("{} {} {} {}", row.actor, row.action, row.target, row.detail);
        assert!(![V1, V2].iter().any(|v| text.contains(v)), "{text}");
    }
}

#[tokio::test]
async fn only_an_owner_changes_upstream_credentials() {
    for role in [Role::Viewer, Role::Operator] {
        let api = Api::start_with_tokens(
            ApiOptions {
                authenticator: Some(
                    micold_orchestrator::access::authn::StaticAuthenticator::new(role),
                ),
                ..fast()
            },
            |_, _| {},
        )
        .await;
        let mut ws = api.client().await;
        for request in [
            add(1, "metrics", V1),
            json!({"id":2,"type":"replace_upstream_credential","name":"metrics","value":V2}),
            json!({"id":3,"type":"remove_upstream_credential","name":"metrics"}),
            json!({"id":4,"type":"map_project_upstreams","project":APP,"names":[]}),
        ] {
            let reply = ws.ask(request).await;
            assert_eq!(code(&reply), "forbidden", "{role:?} {reply}");
        }
        let list = ws
            .ask(json!({"id":5,"type":"list_upstream_credentials"}))
            .await;
        assert!(names(&list).is_empty(), "{role:?}: nothing was stored");
    }
}

fn repo(dir: &Path, repo: &str) {
    init_repo(dir);
    git(
        dir,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{repo}.git"),
        ],
    );
}

async fn project_of(ws: &mut Ws, id: u64, daemon: &str) -> String {
    let reply = ws.ask(json!({"id":id,"type":"subscribe"})).await;
    reply["snapshot"]["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .find(|p| p["daemon_id"] == daemon)
        .and_then(|p| p["id"].as_str())
        .unwrap_or_else(|| panic!("no project on {daemon}: {reply}"))
        .to_owned()
}

fn create(id: u64, daemon: &str, project: &str, branch: &str) -> Value {
    json!({"id":id,"type":"create_worktree","daemon":daemon,"project":project,
        "branch":branch,"from":"new"})
}

/// A real daemon on each project: the one whose project is mapped to `metrics` is handed it, the
/// other is handed nothing; nothing is handed before a mapping; the handed name is all the daemon
/// records (the value is in the order and the holding only).
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_is_handed_only_the_credentials_mapped_to_its_project() {
    let (app, lib) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    repo(app.path(), "acme-org/app");
    repo(lib.path(), "other-org/lib");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d1 = api.daemon("d1", catalog(app.path(), vec![])).await;
    let d2 = api.daemon("d2", catalog(lib.path(), vec![])).await;
    let mut ws = api.client().await;
    let on_app = project_of(&mut ws, 1, "d1").await;
    let on_lib = project_of(&mut ws, 2, "d2").await;
    ask(&mut ws, add(3, "metrics", V1)).await;

    let first = ws.ask(create(4, "d1", &on_app, "fix-0")).await;
    assert_eq!(first["type"], "worktree_created", "{first}");
    assert!(d1.state.task_tokens().upstreams().handed().is_empty());

    ask(
        &mut ws,
        json!({"id":5,"type":"map_project_upstreams","project":APP,"names":["metrics"]}),
    )
    .await;
    let made = ws.ask(create(6, "d1", &on_app, "fix-1")).await;
    assert_eq!(made["type"], "worktree_created", "{made}");
    let other = ws.ask(create(7, "d2", &on_lib, "fix-1")).await;
    assert_eq!(other["type"], "worktree_created", "{other}");

    let handed = d1.state.task_tokens().upstreams().handed();
    let seen: Vec<(&str, &str)> = handed
        .iter()
        .map(|(_, p, n)| (p.as_str(), n.as_str()))
        .collect();
    assert_eq!(seen, [(APP, "metrics")]);
    assert!(d2.state.task_tokens().upstreams().handed().is_empty());
    let audit = audit_rows(api.orchestrator.dir.path());
    let handed_rows: Vec<_> = audit
        .iter()
        .filter(|r| r.action == "upstream.handed")
        .collect();
    // Once ahead of any start (#2679), once with the location's order.
    assert_eq!(handed_rows.len(), 2, "{handed_rows:?}");
    assert_eq!(handed_rows[0].target, "metrics");
    assert_eq!(handed_rows[0].detail, APP);
    for row in &audit {
        let text = format!("{} {} {} {}", row.actor, row.action, row.target, row.detail);
        assert!(![V1, V2].iter().any(|v| text.contains(v)), "{text}");
    }
    // The order is over: the daemon holds nothing.
    assert!(d1.state.task_tokens().upstreams().rows().is_empty());
    let _ = LIB;
}

/// A task still holding a credential (its worktree create is in flight, held by a blocking
/// `post-checkout` hook, so no `EndTask` yet) sees a replacement arrive as an `UpstreamUpdate` and a
/// removal as an `UpstreamRevoke` (FR-042).
#[tokio::test(flavor = "multi_thread")]
async fn a_task_holding_a_credential_sees_its_replacement_and_removal() {
    use std::os::unix::fs::PermissionsExt;
    let app = tempfile::tempdir().unwrap();
    repo(app.path(), "acme-org/app");
    let gate = tempfile::tempdir().unwrap().keep().join("release");
    let hook = app.path().join(".git/hooks/post-checkout");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nwhile [ ! -f '{}' ]; do sleep 0.05; done\n",
            gate.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d1 = api.daemon("d1", catalog(app.path(), vec![])).await;
    let mut ws = api.client().await;
    let mut other = api.client().await;
    let on_app = project_of(&mut ws, 1, "d1").await;
    ask(&mut ws, add(2, "metrics", V1)).await;
    ask(
        &mut ws,
        json!({"id":3,"type":"map_project_upstreams","project":APP,"names":["metrics"]}),
    )
    .await;
    ws.send(create(4, "d1", &on_app, "fix-1")).await;

    let up = std::sync::Arc::clone(d1.state.task_tokens().upstreams());
    let task = loop {
        if let Some((_, _, task)) = up.rows().into_iter().next() {
            break task;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    assert_eq!(up.value_of("metrics", &task).unwrap().expose(), V1);

    ask(
        &mut other,
        json!({"id":5,"type":"replace_upstream_credential","name":"metrics","value":V2}),
    )
    .await;
    assert_eq!(up.value_of("metrics", &task).unwrap().expose(), V2);
    ask(
        &mut other,
        json!({"id":6,"type":"remove_upstream_credential","name":"metrics"}),
    )
    .await;
    assert!(up.value_of("metrics", &task).is_none(), "revoked");
    assert_eq!(up.rows().len(), 1, "the holding stays until the task ends");

    std::fs::write(&gate, "").unwrap();
    let made = ws.reply(4).await;
    assert_eq!(made["type"], "worktree_created", "{made}");
    assert!(up.rows().is_empty(), "the order is over");
}

/// A daemon without `mcp-relay/1` is refused for a project with credentials mapped, naming the
/// capability gap; a project with none still works there.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_the_relay_is_refused_for_a_project_with_credentials() {
    let (app, lib) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    repo(app.path(), "acme-org/app");
    repo(lib.path(), "other-org/lib");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let cap = micold_core::coordination::work_order::CAP_MCP_RELAY;
    let d1 = api
        .daemon_lacking("d1", catalog(app.path(), vec![]), cap)
        .await;
    let _d2 = api
        .daemon_lacking("d2", catalog(lib.path(), vec![]), cap)
        .await;
    let mut ws = api.client().await;
    let on_app = project_of(&mut ws, 1, "d1").await;
    let on_lib = project_of(&mut ws, 2, "d2").await;
    ask(&mut ws, add(3, "metrics", V1)).await;
    ask(
        &mut ws,
        json!({"id":4,"type":"map_project_upstreams","project":APP,"names":["metrics"]}),
    )
    .await;

    let refused = ws.ask(create(5, "d1", &on_app, "fix-1")).await;
    assert_eq!(refused["reason"], "upstream_unsupported", "{refused}");
    assert!(!app.path().join(".claude/worktrees/fix-1").exists());
    assert!(d1.state.task_tokens().upstreams().handed().is_empty());

    let fine = ws.ask(create(6, "d2", &on_lib, "fix-1")).await;
    assert_eq!(fine["type"], "worktree_created", "{fine}");
}

pub(crate) fn audit_rows(data: &Path) -> Vec<micold_core::access::audit::AuditEntry> {
    let data_dir = data.to_path_buf();
    std::thread::spawn(move || {
        let db = StoreHandle::open_sqlite(&data_dir).unwrap();
        SqlAuditStore::new(db, TenantId::default())
            .recent(50, None)
            .unwrap()
    })
    .join()
    .unwrap()
}

pub(crate) fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

/// #2175 close: a worktree order for a project with credentials mapped, to a daemon without
/// `mcp-relay/1`, is refused before the project's GitHub token is handed over (the ordering
/// review A F5 fixed for a session's location): no hand-over is audited and none is noted.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_worktree_order_hands_over_no_token_first() {
    let app = tempfile::tempdir().unwrap();
    repo(app.path(), "max-speed/max-speed");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let cap = micold_core::coordination::work_order::CAP_MCP_RELAY;
    let d1 = api
        .daemon_lacking("d1", catalog(app.path(), vec![]), cap)
        .await;
    let mut ws = api.client().await;
    let on_app = project_of(&mut ws, 1, "d1").await;
    crate::ws_clone_token::add_org_token(&mut ws, "org", crate::ws_clone_token::ORG_TOKEN).await;
    ask(&mut ws, add(3, "metrics", V1)).await;
    ask(
        &mut ws,
        json!({"id":4,"type":"map_project_upstreams",
            "project":"remote:github.com/max-speed/max-speed","names":["metrics"]}),
    )
    .await;

    let refused = ws.ask(create(5, "d1", &on_app, "fix-1")).await;
    assert_eq!(refused["reason"], "upstream_unsupported", "{refused}");
    assert!(d1.state.task_tokens().held().is_empty());
    let handed: Vec<_> = audit_rows(api.orchestrator.dir.path())
        .into_iter()
        .filter(|r| r.action == "token.handed")
        .collect();
    assert!(handed.is_empty(), "the token was handed first: {handed:?}");
}

/// The stand's project identity, as the registry names it.
const MAX_SPEED: &str = "remote:github.com/max-speed/max-speed";

/// The upstream names the task of `project`'s default location holds on the daemon.
fn location_names(d: &crate::linked_daemon::Daemon, project: &str) -> Vec<String> {
    let task = micold_core::coordination::work_order::TaskId::for_location(&format!("{project}#"));
    d.state
        .task_tokens()
        .upstreams()
        .entries_of(&task)
        .iter()
        .map(|e| e.name.as_str().to_owned())
        .collect()
}

/// A linked daemon with a tool server and a relay, and a client on the stand's project.
async fn rig(
    s: &crate::ws_clone_token::Stand,
) -> (
    Api,
    crate::linked_daemon::Daemon,
    tempfile::TempDir,
    Ws,
    String,
) {
    crate::structured::fake_stream_cli();
    crate::ws_session_token::with_origin(
        s.home.path(),
        "https://github.com/max-speed/max-speed.git",
    );
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = crate::ws_clone_token::daemon(&api, s, false).await;
    let bindings = crate::ws_session_token::serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    let one = crate::ws_session_token::project_of(&mut ws, "max-speed/max-speed").await;
    (api, d, bindings, ws, one)
}

/// #2630 T002 (FR-006, research R2): an upstream mapped after a session was created reaches the
/// session's location task, which then holds it.
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_after_create_reaches_the_sessions_location_task() {
    let s = crate::ws_clone_token::stand();
    let (_api, d, _bindings, mut ws, one) = rig(&s).await;
    crate::ws_clone_token::add_org_token(&mut ws, "org", crate::ws_clone_token::ORG_TOKEN).await;
    let _session = crate::ws_session_token::session(&mut ws, 5, &one).await;
    assert!(location_names(&d, &one).is_empty(), "nothing mapped yet");

    let (port, _seen) =
        crate::ws_session_token::fake_upstream(crate::ws_session_token::UPSTREAM_KEY);
    crate::ws_session_token::map_fake_upstream(&mut ws, "metrics", port).await;
    crate::ws_session_token::eventually("the location's task holds the new upstream", || {
        location_names(&d, &one) == ["metrics"]
    })
    .await;
}

/// #2630 T002 (FR-009, research R2): unmapping an upstream from a project withdraws it from the
/// running location's task: its relay token is refused afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn an_unmapped_upstreams_relay_token_is_refused() {
    let s = crate::ws_clone_token::stand();
    let (_api, d, _bindings, mut ws, one) = rig(&s).await;
    let (port, _seen) =
        crate::ws_session_token::fake_upstream(crate::ws_session_token::UPSTREAM_KEY);
    crate::ws_session_token::map_fake_upstream(&mut ws, "metrics", port).await;
    let created = crate::ws_session_token::session(&mut ws, 5, &one).await;
    let (_, binding) = crate::ws_session_token::binding_of(&d, &created).await;
    let entry = &binding["mcpServers"]["micold-metrics"];
    let url = entry["url"].as_str().unwrap().to_owned();
    let token = entry["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .trim_start_matches("Bearer ")
        .to_owned();
    let (status, body) = crate::ws_session_token::relay_get(&url, &token).await;
    assert_eq!(status, 200, "mapped: the token works: {body}");

    ask(
        &mut ws,
        json!({"id":6,"type":"map_project_upstreams","project":MAX_SPEED,"names":[]}),
    )
    .await;
    let (status, body) = crate::ws_session_token::relay_get(&url, &token).await;
    assert_eq!(status, 403, "unmapped: the old token is refused: {body}");
}

/// The `mcpServers` names of `session`'s binding file, in order.
async fn bound_servers(d: &crate::linked_daemon::Daemon, session: &str) -> Vec<String> {
    let (_, binding) = crate::ws_session_token::binding_of(d, session).await;
    binding["mcpServers"]
        .as_object()
        .expect("mcpServers")
        .keys()
        .cloned()
        .collect()
}

/// #2630 T002 (US1 AS3): a session in a project with nothing mapped lists only `micold`, even
/// with a credential stored and the project's location holding a task for its GitHub token.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_with_nothing_mapped_binds_no_upstream() {
    let s = crate::ws_clone_token::stand();
    let (_api, d, _bindings, mut ws, one) = rig(&s).await;
    crate::ws_clone_token::add_org_token(&mut ws, "org", crate::ws_clone_token::ORG_TOKEN).await;
    ask(&mut ws, add(4, "metrics", V1)).await;
    let created = crate::ws_session_token::session(&mut ws, 5, &one).await;
    assert_eq!(bound_servers(&d, &created).await, ["micold"]);
}

/// #2630 T002 (US1 AS4, FR-005): a session in a folder a work order's task holds binds that
/// task's upstream once, with that task's token, even with the same upstream mapped to the
/// project (its location order does not add a second entry).
#[tokio::test(flavor = "multi_thread")]
async fn a_work_order_session_binds_one_entry_per_upstream() {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::access::upstream_credentials::{
        UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
    };
    let s = crate::ws_clone_token::stand();
    let (_api, d, _bindings, mut ws, _one) = rig(&s).await;
    let (port, _seen) =
        crate::ws_session_token::fake_upstream(crate::ws_session_token::UPSTREAM_KEY);
    crate::ws_session_token::map_fake_upstream(&mut ws, "metrics", port).await;
    let order = micold_core::coordination::work_order::TaskId::new("work-order-1");
    let grant = UpstreamGrant {
        credential: UpstreamCredential {
            name: UpstreamName::parse("metrics").unwrap(),
            url: UpstreamUrl::parse(&format!("http://127.0.0.1:{port}/mcp")).unwrap(),
            auth: UpstreamAuth::header("X-Api-Key", None).unwrap(),
        },
        value: SecretToken::new(crate::ws_session_token::UPSTREAM_KEY),
    };
    d.state
        .begin_session_task(&order, MAX_SPEED, None, &[], &[grant], None, s.home.path())
        .unwrap();
    let token = d.state.task_tokens().upstreams().entries_of(&order)[0]
        .token
        .clone();

    // A work order's session is started by the daemon itself in the folder its task holds.
    let path = crate::ws_session_token::catalog_path(&d, s.home.path());
    let id = d
        .state
        .create_session(
            &path,
            "",
            micold_core::sessions::session::AiCli::ClaudeCode,
            Some(false),
            micold_core::sessions::occupancy::Additional::Yes,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    d.state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh)
        .unwrap();
    let created = id.0.to_string();
    let (text, binding) = crate::ws_session_token::binding_of(&d, &created).await;
    let servers: Vec<&String> = binding["mcpServers"].as_object().unwrap().keys().collect();
    assert_eq!(servers, ["micold", "micold-metrics"], "{text}");
    assert_eq!(
        binding["mcpServers"]["micold-metrics"]["headers"]["Authorization"],
        format!("Bearer {token}"),
        "the work order's own token: {text}"
    );
    assert_eq!(text.matches("/u/metrics").count(), 1, "{text}");
}

/// #2630 review A F1: mapping an upstream to a project on a daemon without `mcp-relay/1` leaves a
/// running session's location serving its git token: only an MCP upstream changed, so the token
/// the daemon holds is still the one the project maps, and `git push` keeps working.
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_on_a_daemon_without_the_relay_keeps_the_git_token() {
    let s = crate::ws_clone_token::stand();
    crate::structured::fake_stream_cli();
    crate::ws_session_token::with_origin(
        s.home.path(),
        "https://github.com/max-speed/max-speed.git",
    );
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let cap = micold_core::coordination::work_order::CAP_MCP_RELAY;
    let d = api
        .daemon_lacking("d1", catalog(s.home.path(), vec![]), cap)
        .await;
    let mut ws = api.client().await;
    let one = crate::ws_session_token::project_of(&mut ws, "max-speed/max-speed").await;
    crate::ws_clone_token::add_org_token(&mut ws, "org", crate::ws_clone_token::ORG_TOKEN).await;
    let _session = crate::ws_session_token::session(&mut ws, 5, &one).await;
    let org = Some(crate::ws_clone_token::ORG_TOKEN.to_owned());
    assert_eq!(crate::ws_session_token::served(&d, &one), org);

    ask(&mut ws, add(6, "metrics", V1)).await;
    ask(
        &mut ws,
        json!({"id":7,"type":"map_project_upstreams","project":MAX_SPEED,"names":["metrics"]}),
    )
    .await;
    // The re-order and any revoke are told before the reply.
    assert_eq!(
        crate::ws_session_token::served(&d, &one),
        org,
        "the git token was revoked"
    );
}

/// #2680: an upstream mapped while the daemon's link is cut costs the location nothing: it keeps
/// its git token and is sent the upstream when the same daemon links again.
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_while_the_link_is_cut_reaches_the_daemon_when_it_returns() {
    let s = crate::ws_clone_token::stand();
    let (api, d, _bindings, mut ws, one) = rig(&s).await;
    crate::ws_clone_token::add_org_token(&mut ws, "org", crate::ws_clone_token::ORG_TOKEN).await;
    let _session = crate::ws_session_token::session(&mut ws, 5, &one).await;
    let org = Some(crate::ws_clone_token::ORG_TOKEN.to_owned());

    d.drop_link();
    let (port, _seen) =
        crate::ws_session_token::fake_upstream(crate::ws_session_token::UPSTREAM_KEY);
    crate::ws_session_token::map_fake_upstream(&mut ws, "metrics", port).await;
    assert!(location_names(&d, &one).is_empty(), "nothing reached it");

    let _again = crate::linked_daemon::Daemon::link_state(&api.orchestrator, "d1", d.state.clone());
    crate::ws_session_token::eventually("the location's task holds the new upstream", || {
        location_names(&d, &one) == ["metrics"]
    })
    .await;
    assert_eq!(crate::ws_session_token::served(&d, &one), org);
}

/// #3186: the same, with an orchestrator restart during the outage: the one that starts still
/// sends the daemon, back as the same process, the upstream mapped meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_before_an_orchestrator_restart_reaches_the_daemon_when_it_returns() {
    let s = crate::ws_clone_token::stand();
    let (api, d, _bindings, mut ws, one) = rig(&s).await;
    crate::ws_clone_token::add_org_token(&mut ws, "org", crate::ws_clone_token::ORG_TOKEN).await;
    let _session = crate::ws_session_token::session(&mut ws, 5, &one).await;

    let state = d.state.clone();
    d.end().await;
    let (port, _seen) =
        crate::ws_session_token::fake_upstream(crate::ws_session_token::UPSTREAM_KEY);
    crate::ws_session_token::map_fake_upstream(&mut ws, "metrics", port).await;
    let api = Api::start_tokens_in(api.stop().await, fast(), |_, _| {}).await;

    let d = crate::linked_daemon::Daemon::link_state(&api.orchestrator, "d1", state);
    crate::ws_session_token::eventually("the location's task holds the new upstream", || {
        location_names(&d, &one) == ["metrics"]
    })
    .await;
    assert_eq!(
        crate::ws_session_token::served(&d, &one).as_deref(),
        Some(crate::ws_clone_token::ORG_TOKEN)
    );
}

/// #3186: an upstream mapped while the daemon's link is silent reaches the sessions it starts with
/// no location order once the link answers again.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_while_the_link_is_silent_reaches_order_less_starts_when_it_answers() {
    use micold_core::platform::protocol::keepalive::{LIVENESS_DEADLINE, PING_INTERVAL};
    use std::sync::atomic::{AtomicBool, Ordering};

    let s = crate::ws_clone_token::stand();
    crate::structured::fake_stream_cli();
    crate::ws_session_token::with_origin(
        s.home.path(),
        "https://github.com/max-speed/max-speed.git",
    );
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    // A relay in front of the orchestrator that can swallow all the daemon says.
    let silent = std::sync::Arc::new(AtomicBool::new(false));
    let socket = api.orchestrator.dir.path().join("silent.sock");
    let muted = silent.clone();
    crate::linked_daemon::relay(&socket, &api.orchestrator.socket, move |_| {
        !muted.load(Ordering::SeqCst)
    });
    let mut listed = catalog(s.home.path(), vec![]);
    listed.set_daemon_id("d1".parse().unwrap());
    let state = std::sync::Arc::new(micold_daemon::platform::state::DaemonState::new(listed));
    let d = crate::linked_daemon::Daemon::link_at(&socket, "d1", state, |_| {});
    d.listed_online(&api.orchestrator).await;
    let _bindings = crate::ws_session_token::serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    crate::ws_session_token::project_of(&mut ws, "max-speed/max-speed").await;

    silent.store(true, Ordering::SeqCst);
    api.orchestrator.clock.advance(LIVENESS_DEADLINE);
    crate::support::record_when(&api.orchestrator, "d1", |r| r["health"] == "offline").await;
    let (port, _seen) =
        crate::ws_session_token::fake_upstream(crate::ws_session_token::UPSTREAM_KEY);
    crate::ws_session_token::map_fake_upstream(&mut ws, "metrics", port).await;

    silent.store(false, Ordering::SeqCst);
    // The next ping's answer is what brings the link back.
    api.orchestrator.clock.advance(PING_INTERVAL);
    let path = crate::ws_session_token::catalog_path(&d, s.home.path());
    crate::ws_session_token::eventually("the daemon is handed the project's upstreams", || {
        d.state.task_tokens().upstreams().names_ahead(&path) == ["metrics"]
    })
    .await;
}

/// #2680: a change of the project's token keeps revoking on refusal, upstreams mapped or not: here
/// a daemon without `mcp-relay/1` cannot take the order, so it stops serving the old token.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_change_refused_for_the_upstreams_revokes_the_git_token() {
    let s = crate::ws_clone_token::stand();
    crate::structured::fake_stream_cli();
    crate::ws_session_token::with_origin(
        s.home.path(),
        "https://github.com/max-speed/max-speed.git",
    );
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let cap = micold_core::coordination::work_order::CAP_MCP_RELAY;
    let d = api
        .daemon_lacking("d1", catalog(s.home.path(), vec![]), cap)
        .await;
    let mut ws = api.client().await;
    let one = crate::ws_session_token::project_of(&mut ws, "max-speed/max-speed").await;
    crate::ws_clone_token::add_org_token(&mut ws, "org", crate::ws_clone_token::ORG_TOKEN).await;
    let _session = crate::ws_session_token::session(&mut ws, 5, &one).await;
    ask(&mut ws, add(6, "metrics", V1)).await;
    ask(
        &mut ws,
        json!({"id":7,"type":"map_project_upstreams","project":MAX_SPEED,"names":["metrics"]}),
    )
    .await;
    assert!(crate::ws_session_token::served(&d, &one).is_some());

    let other = crate::ws_clone_token::add_org_token(&mut ws, "other", "ghp_other").await;
    ask(
        &mut ws,
        json!({"id":8,"type":"update_project","project":MAX_SPEED,"patch":{"token":other}}),
    )
    .await;
    // The re-order and the revoke are told before the reply.
    assert_eq!(crate::ws_session_token::served(&d, &one), None);
}

/// `session` as the web client's snapshot carries it, once `done` holds (or after 10 s).
async fn client_session_until(api: &Api, session: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let mut client = api.client().await;
        let reply = client.ask(json!({"id":91,"type":"subscribe"})).await;
        let row = reply["snapshot"]["sessions"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["id"] == session))
            .cloned()
            .unwrap_or(Value::Null);
        if done(&row) || std::time::Instant::now() > deadline {
            return row;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// #2630 T015/T018 (US3 AS1, FR-010, FR-011, SC-003): a session in a project with a mapped
/// upstream, on a daemon whose relay did not bind, starts without the relay entries and its row
/// says why, naming the upstream and never its value.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_without_a_relay_shows_the_relay_unavailable_notice_with_names_only() {
    let s = crate::ws_clone_token::stand();
    crate::structured::fake_stream_cli();
    crate::ws_session_token::with_origin(
        s.home.path(),
        "https://github.com/max-speed/max-speed.git",
    );
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = crate::ws_clone_token::daemon(&api, &s, false).await;
    let bindings = tempfile::tempdir().unwrap();
    crate::mcp::serve_tool_server_as_is(&d.state, bindings.path().to_path_buf()).await;
    let mut ws = api.client().await;
    let one = crate::ws_session_token::project_of(&mut ws, "max-speed/max-speed").await;
    let (port, _seen) =
        crate::ws_session_token::fake_upstream(crate::ws_session_token::UPSTREAM_KEY);
    crate::ws_session_token::map_fake_upstream(&mut ws, "metrics", port).await;

    // An AI-CLI session: a terminal one's CLI is killed for a login shell, which takes the
    // notice of its start with it.
    let created = ask(
        &mut ws,
        json!({"id":5,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":{"provider":"claude_code"}}),
    )
    .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let created = created["session"].as_str().unwrap().to_owned();
    assert_eq!(bound_servers(&d, &created).await, ["micold"]);
    let row = client_session_until(&api, &created, |r| !r["binding_notice"].is_null()).await;

    assert_eq!(
        row["binding_notice"],
        json!({"kind":"relay_unavailable","upstreams":["metrics"]}),
        "{row}"
    );
    assert!(
        !row.to_string()
            .contains(crate::ws_session_token::UPSTREAM_KEY),
        "no credential value in the row: {row}"
    );
}
