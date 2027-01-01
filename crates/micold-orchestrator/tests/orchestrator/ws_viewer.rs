//! #1736 M1: the signed-in role reaches the socket typed (`auth_ok`) and pushed (`role_changed`)
//! within 5 s of a change on every path (FR-001, SC-004); a viewer reads and follows but is
//! refused every changing request before it runs (US2, FR-006 to FR-009, SC-002).

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::auth::{AuthStore, Role};
use micold_core::platform::client_api::classify::{classify, sample, Access, KINDS};
use micold_orchestrator::access::authn::{StaticAuthenticator, STATIC_TOKEN};
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_auth::{real, redeem};
use crate::ws_support::{fast, Api, Ws, ALLOWED};

/// The refusal a viewer's changing request gets (contracts/viewer-access.md *Requests*).
const VIEWER_REFUSAL: &str = "a viewer may not change sessions";

/// How soon a role change must reach an open socket (SC-004).
const PUSHED_WITHIN: Duration = Duration::from_secs(5);

/// An orchestrator whose sockets sign in as `role`, the authenticator that changes it, and one
/// signed-in socket.
async fn signed_in(role: Role) -> (Arc<StaticAuthenticator>, Api, Ws) {
    let auth = StaticAuthenticator::new(role);
    let api = Api::start_with(ApiOptions {
        authenticator: Some(Arc::clone(&auth) as _),
        // The tests below send every request kind in a row: more than the default burst of 100.
        limits: micold_orchestrator::platform::config::LimitSettings {
            session_request_burst: std::num::NonZeroU32::new(1000).unwrap(),
            ..Default::default()
        },
        ..fast()
    })
    .await;
    let ws = api.client().await;
    (auth, api, ws)
}

/// The next `role_changed` pushed to `ws`, which must come within [`PUSHED_WITHIN`].
async fn pushed_role(ws: &mut Ws) -> Value {
    let started = Instant::now();
    let message = tokio::time::timeout(PUSHED_WITHIN, async {
        loop {
            let message = ws.next().await;
            if message["type"] == "role_changed" {
                return message;
            }
        }
    })
    .await
    .expect("role_changed arrives within 5 s");
    assert!(started.elapsed() < PUSHED_WITHIN, "{:?}", started.elapsed());
    message
}

/// Every request kind with a minimal valid request of it (its `id` unique) and its `classify`
/// result, so a new kind is covered without editing these tests.
fn every_kind() -> impl Iterator<Item = (&'static str, Value, Access)> {
    KINDS.iter().zip(1u64..).map(|(kind, id)| {
        let request = sample(kind);
        let access = classify(&request);
        let mut value = serde_json::to_value(&request).expect("a request serialises");
        value["id"] = json!(id);
        (*kind, value, access)
    })
}

fn is_viewer_refusal(reply: &Value) -> bool {
    reply["type"] == "error" && reply["code"] == "forbidden" && reply["message"] == VIEWER_REFUSAL
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_ok_names_the_signed_in_users_role() {
    for (role, wire) in [
        (Role::Owner, "owner"),
        (Role::Operator, "operator"),
        (Role::Viewer, "viewer"),
    ] {
        let api = Api::start_with(ApiOptions {
            authenticator: Some(StaticAuthenticator::new(role) as _),
            ..fast()
        })
        .await;
        let mut ws = Ws::connect_unauthenticated(api.addr, "/api/ws", Some(ALLOWED))
            .await
            .unwrap();
        ws.send(json!({"type": "auth", "token": STATIC_TOKEN}))
            .await;
        assert_eq!(
            ws.next().await,
            json!({"type": "auth_ok", "user": {"id": "test-user", "name": "test", "role": wire}})
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_published_role_change_is_pushed_to_an_idle_socket() {
    let (auth, _api, mut ws) = signed_in(Role::Viewer).await;
    auth.set_role(Role::Operator);
    assert_eq!(
        pushed_role(&mut ws).await,
        json!({"type": "role_changed", "role": "operator"})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_stored_with_no_event_is_pushed_by_the_revalidation_tick() {
    let real = real(true).await;
    let (issued, _) = redeem(&real).await;
    let token = issued["access_token"].as_str().unwrap();
    let mut ws = Ws::connect_with_token(real.api.addr, Some(ALLOWED), token)
        .await
        .unwrap();
    let user = real.store.users().unwrap().remove(0).id;
    // Another replica changed it: the store holds the new role and nothing is published here.
    real.store.set_role(&user, Role::Viewer).unwrap();
    assert_eq!(
        pushed_role(&mut ws).await,
        json!({"type": "role_changed", "role": "viewer"})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_change_seen_at_a_request_is_pushed_before_its_reply() {
    let auth = StaticAuthenticator::new(Role::Operator);
    let options = ApiOptions {
        authenticator: Some(Arc::clone(&auth) as _),
        ..fast()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let mut ws = api.client().await;
    auth.set_role_unpublished(Role::Viewer);
    ws.send(json!({"id": 1, "type": "ping"})).await;
    assert_eq!(
        ws.next().await,
        json!({"type": "role_changed", "role": "viewer"})
    );
    assert_eq!(ws.next().await, json!({"id": 1, "type": "pong"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_change_is_pushed_once_not_on_every_tick() {
    let (auth, _api, mut ws) = signed_in(Role::Viewer).await;
    auth.set_role(Role::Operator);
    pushed_role(&mut ws).await;
    // Past several 1 s revalidation ticks, the next message is the reply, not a second push.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    ws.send(json!({"id": 1, "type": "ping"})).await;
    assert_eq!(ws.next().await, json!({"id": 1, "type": "pong"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_is_refused_every_write_and_served_every_read_and_follow() {
    // Reads and follows a viewer is served with a positive reply (not an error) on an empty fleet.
    const SERVED: [(&str, &str); 4] = [
        ("ping", "pong"),
        ("list_daemons", "daemons"),
        ("list_sessions", "sessions"),
        ("subscribe", "subscribed"),
    ];
    let (_auth, _api, mut ws) = signed_in(Role::Viewer).await;
    let (mut writes, mut served) = (0, 0);
    for (kind, request, access) in every_kind() {
        let id = request["id"].clone();
        let reply = ws.ask(request).await;
        match access {
            Access::Write => {
                writes += 1;
                assert_eq!(
                    reply,
                    json!({"id": id, "type": "error", "code": "forbidden", "message": VIEWER_REFUSAL}),
                    "{kind}"
                );
            }
            Access::Read | Access::Follow => {
                assert!(reply["code"] != "forbidden", "{kind} is served: {reply}");
                if let Some((_, reply_type)) = SERVED.iter().find(|(k, _)| *k == kind) {
                    assert_eq!(reply["type"], *reply_type, "{kind}: {reply}");
                    served += 1;
                }
            }
            // The owner-only kinds keep their own refusal (FR-006 leaves them unchanged).
            Access::SettingsWrite => {
                assert_eq!(reply["code"], "forbidden", "{kind}: {reply}");
                assert!(!is_viewer_refusal(&reply), "{kind}: {reply}");
            }
        }
    }
    assert!(writes > 0, "the Write set is not empty");
    assert_eq!(
        served,
        SERVED.len(),
        "every positive read and follow was asked"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_and_an_owner_reach_the_daemon_check_on_every_write() {
    for role in [Role::Operator, Role::Owner] {
        let (_auth, _api, mut ws) = signed_in(role).await;
        for (kind, request, access) in every_kind() {
            if access != Access::Write {
                continue;
            }
            let reply = ws.ask(request).await;
            // Provisioning is a write an operator reaches only to be refused: it is the owner's
            // alone (#1957, `authz::may_provision`), with its own refusal and audit row.
            let provisioning = kind.ends_with("provisioned_daemon") || kind == "get_start_attempt";
            // So is taking an approval back (#3158, `authz::may_approve`).
            if role == Role::Operator && (provisioning || kind == "withdraw_approval") {
                assert_eq!(reply["code"], "forbidden", "{role:?} {kind}: {reply}");
                continue;
            }
            assert!(reply["code"] != "forbidden", "{role:?} {kind}: {reply}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_demoted_operator_is_refused_on_the_next_write_with_no_reconnect() {
    let auth = StaticAuthenticator::new(Role::Operator);
    let options = ApiOptions {
        authenticator: Some(Arc::clone(&auth) as _),
        ..fast()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let mut ws = api.client().await;
    let write = |id: u64| json!({"id": id, "type": "rename_session", "daemon": "d", "session": "s", "name": "n"});
    let before = ws.ask(write(1)).await;
    // No daemon `d` is linked: an operator passes the role check and stops at the daemon check.
    assert_eq!(before["reason"], "not_permitted", "{before}");
    auth.set_role(Role::Viewer);
    let after = ws.ask(write(2)).await;
    assert!(is_viewer_refusal(&after), "{after}");
}

/// #2814 FR-040, FR-041, FR-049: an operator may send an item back and retry its merge; approving
/// it and switching the approval of a project is for the owner, and a refused patch changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_operator_may_decide_but_not_approve_or_switch_the_approval() {
    let auth = StaticAuthenticator::new(Role::Operator);
    let options = ApiOptions {
        authenticator: Some(Arc::clone(&auth) as _),
        ..fast()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let mut ws = api.client().await;
    let project = "remote:github.com/acme/a";
    let decide = |decision: &str| json!({"type":"decide_task","task":"t","decision":decision,"heads":[],"note":"n"});
    let switch = json!({"type":"update_project","project":project,
        "patch":{"default_branch":"trunk","require_approval":false}});
    let retry = json!({"type":"retry_merge","task":"t"});
    let mut id = 10;
    let mut ask = async |mut request: Value| {
        id += 1;
        request["id"] = json!(id);
        ws.ask(request).await
    };
    assert_eq!(ask(decide("approve")).await["code"], "forbidden");
    assert_eq!(ask(switch.clone()).await["code"], "forbidden");
    // #3158: who may not approve may not take an approval back.
    let withdraw = json!({"type":"withdraw_approval","task":"t"});
    assert_eq!(ask(withdraw.clone()).await["code"], "forbidden");
    let registry = ask(json!({"type":"list_project_registry"})).await;
    assert!(!registry.to_string().contains("trunk"), "nothing is saved");
    for decision in ["request_changes", "reject_close", "reject_todo"] {
        assert_eq!(ask(decide(decision)).await["reason"], "not_found");
    }
    assert_eq!(ask(retry).await["reason"], "not_found");
    auth.set_role(Role::Owner);
    // #3499: a project that is registered, and whose approval nobody set, reads as the global default.
    ask(json!({"type":"update_project","project":project,"patch":{"default_branch":"main"}})).await;
    board_reads(&mut ask, project, true, false).await;
    assert_eq!(ask(decide("approve")).await["reason"], "not_found");
    assert_eq!(ask(withdraw).await["reason"], "not_found");
    let saved = ask(switch).await;
    assert!(saved.to_string().contains("trunk"), "{saved}");
    // FR-048: the change is recorded with the user, not with the role.
    let audit = crate::ws_upstreams::audit_rows(api.orchestrator.dir.path());
    let row = audit
        .iter()
        .find(|r| r.detail.contains("require_approval=off"));
    assert_eq!(row.expect("the switch is audited").actor, "test-user");
    board_reads(&mut ask, project, false, true).await;
    // A chosen "required" is set for the project, unlike the same value that nobody chose.
    ask(json!({"type":"update_project","project":project,"patch":{"require_approval":true}})).await;
    board_reads(&mut ask, project, true, true).await;
}

/// Waits for the project's board to read so: the snapshot follows a change, it does not answer it.
async fn board_reads(
    ask: &mut impl AsyncFnMut(Value) -> Value,
    project: &str,
    required: bool,
    set: bool,
) {
    let expected = (json!(required), json!(set));
    let mut seen = None;
    for _ in 0..200 {
        let snapshot = ask(json!({"type":"subscribe"})).await;
        let boards = snapshot["snapshot"]["project_boards"].as_array().cloned();
        seen = boards
            .into_iter()
            .flatten()
            .find(|b| b["project"] == project)
            .map(|b| {
                (
                    b["require_approval"].clone(),
                    // Left off the wire when false.
                    json!(b["require_approval_set"] == true),
                )
            });
        if seen.as_ref() == Some(&expected) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the board of {project} reads {seen:?}, not {expected:?}");
}
