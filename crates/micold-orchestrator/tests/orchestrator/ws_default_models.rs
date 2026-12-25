//! #2992: the default models of Settings over `/api/ws`, against a real orchestrator and, for the
//! starts, a real daemon whose stand-in CLI records its arguments.

use std::sync::Arc;
use std::time::Duration;

use micold_core::access::auth::Role;
use micold_orchestrator::access::authn::StaticAuthenticator;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_support::{Api, Ws};

/// The frames the web client and its mock are held to as well (T007).
const FRAMES: &str =
    include_str!("../../../../packages/protocol/tests/vectors/default-models-frames.json");

const PUSHED_WITHIN: Duration = Duration::from_secs(10);

async fn set(ws: &mut Ws, id: u64, role: &str, model: &str) -> Value {
    ws.ask(json!({"id":id,"type":"set_default_model","role":role,"model":model}))
        .await
}

/// The audit entries of the defaults, oldest first: actor, target and detail.
async fn audited(api: &Api) -> Vec<(String, String, String)> {
    use micold_core::access::audit::AuditStore as _;
    use micold_core::fleet::record::TenantId;
    let dir = api.orchestrator.dir.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&dir).unwrap();
        let trail =
            micold_orchestrator::access::audit_store::SqlAuditStore::new(db, TenantId::default());
        let mut entries = trail.recent(50, None).unwrap();
        entries.retain(|e| e.action == "default_model.set");
        entries.reverse();
        entries
            .into_iter()
            .map(|e| (e.actor, e.target, e.detail))
            .collect()
    })
    .await
    .unwrap()
}

async fn exec(api: &Api, sql: &'static str) {
    let dir = api.orchestrator.dir.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&dir).unwrap();
        db.block_on(async { sqlx::query(sql).execute(db.pool()).await.map(|_| ()) })
            .unwrap()
            .unwrap();
    })
    .await
    .unwrap();
}

/// The pair of the next change that carries one.
async fn pushed_pair(ws: &mut Ws) -> Value {
    let wait = async {
        loop {
            let changes = ws.changes().await;
            let pair = changes.iter().find(|c| c["kind"] == "default_models");
            if let Some(change) = pair {
                return change["default_models"].clone();
            }
        }
    };
    tokio::time::timeout(PUSHED_WITHIN, wait)
        .await
        .expect("the pair is pushed")
}

/// FR-002, FR-010, FR-011, FR-012 (US1-6, US1-7, US1-8): each frame of the shared vector is answered
/// as written; a second socket is sent every stored change and no other; a refusal and an unchanged
/// value are not audited.
#[tokio::test(flavor = "multi_thread")]
async fn default_models_answer_and_push_every_shared_frame() {
    let frames: Value = serde_json::from_str(FRAMES).unwrap();
    let auth = StaticAuthenticator::new(Role::Owner);
    let options = ApiOptions {
        authenticator: Some(Arc::clone(&auth) as _),
        poll: Duration::from_millis(50),
        ..ApiOptions::default()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let mut asking = api.client().await;
    let mut watching = api.client().await;
    let first = watching.ask(json!({"id":1,"type":"subscribe"})).await;
    assert_eq!(first["snapshot"]["default_models"], frames["first"]);
    let mut changed = 0;
    for (step, id) in frames["steps"].as_array().unwrap().iter().zip(2u64..) {
        auth.set_role(Role::parse(step["role"].as_str().unwrap()).unwrap());
        let mut send = step["send"].clone();
        send["id"] = json!(id);
        let mut answer = asking.ask(send).await;
        let answer = answer.as_object_mut().unwrap();
        answer.remove("id");
        if step["answer"]["message"] == "$message" {
            assert!(answer["message"].is_string(), "{answer:?}");
            answer["message"] = json!("$message");
        }
        assert_eq!(&json!(answer), &step["answer"], "{step}");
        for change in step["changes"].as_array().unwrap() {
            changed += 1;
            let pair = pushed_pair(&mut watching).await;
            assert_eq!(pair, change["default_models"], "{step}");
        }
    }
    auth.set_role(Role::Viewer);
    let mut late = api.client().await;
    let seen = late.ask(json!({"id":1,"type":"subscribe"})).await;
    assert_eq!(seen["snapshot"]["default_models"], frames["last"]);
    let audit = audited(&api).await;
    assert_eq!(audit.len(), changed, "{audit:?}");
    let details: Vec<_> = audit
        .iter()
        .map(|(_, target, detail)| (target.as_str(), detail.as_str()))
        .collect();
    assert_eq!(
        details,
        [
            ("coordinator", "before=default after=opus"),
            ("worker", "before=default after=haiku"),
            ("coordinator", "before=opus after=default"),
        ]
    );
    assert!(audit.iter().all(|(actor, ..)| !actor.is_empty()));
}

/// FR-012: a store that does not take the write is answered `internal` and the value in force stays;
/// a list whose read of the pair failed keeps the pair read before.
#[tokio::test(flavor = "multi_thread")]
async fn default_models_a_failing_store_answers_internal_and_the_feed_keeps_the_pair() {
    let api = Api::start_with_tokens(crate::ws_support::fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    set(&mut ws, 1, "worker", "haiku").await;
    let mut watching = api.client().await;
    let first = watching.ask(json!({"id":1,"type":"subscribe"})).await;
    let pair = json!({"coordinator":null,"worker":"haiku"});
    assert_eq!(first["snapshot"]["default_models"], pair);
    exec(
        &api,
        "ALTER TABLE default_models RENAME TO default_models_gone",
    )
    .await;
    let failed = set(&mut ws, 2, "worker", "opus").await;
    assert_eq!(failed["code"], "internal", "{failed}");
    // Another change makes a new list while the pair cannot be read.
    ws.ask(json!({"id":3,"type":"create_coordinator","name":"api","projects":[]}))
        .await;
    loop {
        let changes = watching.changes().await;
        assert!(changes.iter().all(|c| c["kind"] != "default_models"));
        if changes.iter().any(|c| c["entity"]["type"] == "coordinator") {
            break;
        }
    }
    let mut late = api.client().await;
    let seen = late.ask(json!({"id":1,"type":"subscribe"})).await;
    assert_eq!(seen["snapshot"]["default_models"], pair);
    assert_eq!(audited(&api).await.len(), 1);
}
