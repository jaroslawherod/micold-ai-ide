//! #1957 T020: the provisioning requests of `/api/ws`: which kinds are offered (FR-024), the
//! owner's add, edit, start and attempt requests against a `FakeProvisioner`, the audit entry of
//! each request, and the snapshot rows a second connection sees (FR-008).

#[path = "orchestrator/store_support.rs"]
mod store_support;
#[path = "link_cert/support.rs"]
mod support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::access::audit::AuditStore;
use micold_core::access::audit::MemoryAuditStore;
use micold_core::access::auth::Role;
use micold_core::fleet::provisioning::ProvisionKind;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::ProvisionedCoordinator;
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_orchestrator::access::authn::{StaticAuthenticator, STATIC_TOKEN};
use micold_orchestrator::fleet::provisioned_store::SqlProvisionedStore;
use micold_orchestrator::fleet::provisioning::{
    CoordinatorOwners, FakeMinter, FakeProvisioner, LinkOutcomeSink, ProvisioningService,
};
use micold_orchestrator::platform::runtime::{Detached, SystemClock};
use micold_orchestrator::platform::ws::{self, ApiOptions};
use serde_json::{json, Value};
use store_support::SqliteBackend;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

const ORIGIN: &str = "http://127.0.0.1:8731";

struct Rig {
    addr: SocketAddr,
    audit: Arc<MemoryAuditStore>,
    fake: Arc<FakeProvisioner>,
    service: Option<Arc<ProvisioningService>>,
    _db: Option<SqliteBackend>,
}

/// An orchestrator serving `/api/ws` to a user of `role`; with `provisioning` it has a pod
/// provisioner over a fake, else none (FR-024).
async fn rig(role: Role, provisioning: bool) -> Rig {
    let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let mut orchestrator = Detached::new(
        Arc::new(SystemClock),
        Arc::new(micold_core::fleet::store::MemoryRegistryStore::default()),
    )
    .unwrap();
    let mut db = None;
    let mut service = None;
    if provisioning {
        let backend = support::off(SqliteBackend::new).await;
        let store = Arc::new(SqlProvisionedStore::new(
            backend.handle(),
            TenantId::default(),
        ));
        let made = Arc::new(ProvisioningService::new(
            store,
            vec![fake.clone()],
            FakeMinter::new(),
            Arc::new(LinkOutcomeSink::new()),
            Arc::clone(&audit) as Arc<dyn AuditStore>,
            Arc::new(|| 1_000),
        ));
        service = Some(Arc::clone(&made));
        orchestrator = orchestrator.with_provisioning(made);
        db = Some(backend);
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(ws::serve(
        listener,
        OriginAllowList::new([ORIGIN]).unwrap(),
        orchestrator.directory(),
        ApiOptions {
            authenticator: Some(StaticAuthenticator::new(role)),
            poll: Duration::from_millis(50),
            ..ApiOptions::default()
        },
    ));
    // The orchestrator serves through its directory: keep it alive with the server.
    std::mem::forget(orchestrator);
    Rig {
        addr,
        audit,
        fake,
        service,
        _db: db,
    }
}

struct Client(WebSocketStream<TcpStream>);

impl Client {
    async fn connect(addr: SocketAddr) -> Self {
        let mut request = format!("ws://{addr}/api/ws").into_client_request().unwrap();
        request
            .headers_mut()
            .insert("origin", ORIGIN.parse().unwrap());
        let stream = TcpStream::connect(addr).await.unwrap();
        let mut client = Self(
            tokio_tungstenite::client_async(request, stream)
                .await
                .unwrap()
                .0,
        );
        client
            .0
            .send(Message::text(
                json!({"type": "auth", "token": STATIC_TOKEN}).to_string(),
            ))
            .await
            .unwrap();
        client.0.next().await.unwrap().unwrap();
        client
    }

    async fn next(&mut self) -> Value {
        loop {
            let next = tokio::time::timeout(Duration::from_secs(10), self.0.next())
                .await
                .expect("a message arrives");
            if let Some(Ok(Message::Text(text))) = next {
                return serde_json::from_str(text.as_str()).unwrap();
            }
        }
    }

    async fn ask(&mut self, request: Value) -> Value {
        let id = request["id"].clone();
        self.0
            .send(Message::text(request.to_string()))
            .await
            .unwrap();
        loop {
            let reply = self.next().await;
            if reply["id"] == id {
                return reply;
            }
        }
    }
}

fn pod(name: &str) -> Value {
    json!({"name": name, "settings": {"kind":"kubernetes","image":"registry.example/daemon:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824}})
}

fn add(id: u64, name: &str) -> Value {
    let mut request = pod(name);
    request["id"] = json!(id);
    request["type"] = json!("add_provisioned_daemon");
    request
}

fn trail(audit: &MemoryAuditStore) -> Vec<(String, String, String)> {
    let mut rows = audit.recent(100, None).unwrap();
    rows.reverse();
    rows.into_iter()
        .map(|r| (r.action, r.target, r.detail))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kind_without_a_provisioner_is_refused_with_its_reason() {
    let rig = rig(Role::Viewer, true).await;
    let mut ws = Client::connect(rig.addr).await;
    let reply = ws.ask(json!({"id":1,"type":"list_provisioners"})).await;
    assert_eq!(reply["type"], "provisioners", "{reply}");
    let kinds = reply["kinds"].as_array().unwrap();
    assert_eq!(kinds.len(), 1, "{reply}");
    for kind in kinds {
        let offered = kind["kind"] == "kubernetes";
        assert_eq!(kind["offered"], offered, "{kind}");
        assert_eq!(kind["reason"].is_string(), !offered, "{kind}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_all_three_kinds_absent_the_orchestrator_works_as_before() {
    let rig = rig(Role::Owner, false).await;
    let mut ws = Client::connect(rig.addr).await;
    let kinds = ws.ask(json!({"id":1,"type":"list_provisioners"})).await;
    for kind in kinds["kinds"].as_array().unwrap() {
        assert_eq!(kind["offered"], false, "{kind}");
        assert!(kind["reason"].is_string(), "{kind}");
    }
    let listed = ws
        .ask(json!({"id":2,"type":"list_provisioned_daemons"}))
        .await;
    assert_eq!(listed["type"], "provisioned_daemons", "{listed}");
    assert_eq!(listed["rows"], json!([]));
    let sessions = ws.ask(json!({"id":3,"type":"list_sessions"})).await;
    assert_eq!(sessions["type"], "sessions", "{sessions}");
    let subscribed = ws.ask(json!({"id":4,"type":"subscribe"})).await;
    assert_eq!(subscribed["type"], "subscribed", "{subscribed}");
    assert_eq!(
        subscribed["snapshot"]["provisioned"]
            .as_array()
            .map_or(0, Vec::len),
        0
    );
    let refused = ws.ask(add(5, "box")).await;
    assert_eq!(refused["code"], "refused", "{refused}");
    assert_eq!(refused["reason"], "kind_unavailable", "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_adds_edits_starts_and_reads_the_attempt_of_a_daemon() {
    let rig = rig(Role::Owner, true).await;
    let mut ws = Client::connect(rig.addr).await;

    let added = ws.ask(add(1, "build box")).await;
    assert_eq!(added["type"], "provisioned_daemon", "{added}");
    let id = added["row"]["id"].as_str().unwrap().to_owned();
    assert_eq!(added["row"]["name"], "build box");
    assert_eq!(added["row"]["kind"], "kubernetes");
    assert_eq!(added["row"]["state"], "stopped");
    assert_eq!(added["row"]["desired"], "stopped");

    let same = ws.ask(add(2, "build box")).await;
    assert_eq!(same["type"], "name_in_use", "{same}");
    assert_eq!(same["existing"], id.as_str());
    let bad = ws
        .ask(json!({"id":3,"type":"add_provisioned_daemon","name":"",
            "settings":{"kind":"kubernetes","image":"registry.example/daemon:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824}}))
        .await;
    assert_eq!(bad["type"], "invalid_settings", "{bad}");
    assert_eq!(bad["fields"][0]["field"], "name");

    let edited = ws
        .ask(json!({"id":4,"type":"edit_provisioned_daemon","daemon":id,
            "settings":{"kind":"kubernetes","image":"img:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824}}))
        .await;
    assert_eq!(edited["type"], "provisioned_daemon", "{edited}");
    let unknown = ws
        .ask(
            json!({"id":5,"type":"edit_provisioned_daemon","daemon":"nope",
            "settings":{"kind":"kubernetes","image":"registry.example/daemon:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824}}),
        )
        .await;
    assert_eq!(unknown["reason"], "unknown_daemon", "{unknown}");

    let started = ws
        .ask(json!({"id":6,"type":"start_provisioned_daemon","daemon":id}))
        .await;
    assert_eq!(started["type"], "ok", "{started}");
    let mut state = Value::Null;
    for _ in 0..100 {
        let listed = ws
            .ask(json!({"id":7,"type":"list_provisioned_daemons"}))
            .await;
        state = listed["rows"][0]["state"].clone();
        if state == "running" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(state, "running");
    assert_eq!(rig.fake.start_count(), 1);

    let attempt = ws
        .ask(json!({"id":8,"type":"get_start_attempt","daemon":id}))
        .await;
    assert_eq!(attempt["type"], "start_attempt", "{attempt}");
    assert!(
        !attempt["steps"].as_array().unwrap().is_empty(),
        "{attempt}"
    );

    let after = ws
        .ask(json!({"id":9,"type":"edit_provisioned_daemon","daemon":id,
            "settings":{"kind":"kubernetes","image":"registry.example/daemon:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824}}))
        .await;
    assert_eq!(after["reason"], "not_stopped", "{after}");

    let actions: Vec<String> = trail(&rig.audit).into_iter().map(|e| e.0).collect();
    for action in ["provision.add", "provision.edit", "provision.start"] {
        assert!(actions.iter().any(|a| a == action), "{actions:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_non_owner_is_refused_and_audited_and_nothing_is_stored() {
    let rig = rig(Role::Operator, true).await;
    let mut ws = Client::connect(rig.addr).await;
    let reply = ws.ask(add(1, "box")).await;
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["code"], "forbidden", "{reply}");
    let listed = ws
        .ask(json!({"id":2,"type":"list_provisioned_daemons"}))
        .await;
    assert_eq!(listed["rows"], json!([]));
    let entries = trail(&rig.audit);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].0, "provision.add");
    assert_eq!(entries[0].2, "not_permitted");
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_and_remove_of_an_unknown_daemon_are_refused_after_the_owner_check() {
    let rig = rig(Role::Owner, true).await;
    let mut ws = Client::connect(rig.addr).await;
    for (request, action) in [
        (
            json!({"id":1,"type":"stop_provisioned_daemon","daemon":"d"}),
            "provision.stop",
        ),
        (
            json!({"id":2,"type":"remove_provisioned_daemon","daemon":"d"}),
            "provision.remove",
        ),
    ] {
        let reply = ws.ask(request).await;
        assert_eq!(reply["code"], "refused", "{reply}");
        assert_eq!(reply["reason"], "unknown_daemon", "{reply}");
        assert!(trail(&rig.audit).iter().any(|e| e.0 == action));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_connection_sees_one_change_for_an_added_daemon() {
    let rig = rig(Role::Owner, true).await;
    let mut owner = Client::connect(rig.addr).await;
    let mut watcher = Client::connect(rig.addr).await;
    let subscribed = watcher.ask(json!({"id":1,"type":"subscribe"})).await;
    assert_eq!(subscribed["type"], "subscribed", "{subscribed}");

    let added = owner.ask(add(1, "build box")).await;
    let id = added["row"]["id"].as_str().unwrap().to_owned();

    let changes = watcher.next().await;
    assert_eq!(changes["type"], "changes", "{changes}");
    let list = changes["changes"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{changes}");
    assert_eq!(list[0]["kind"], "upsert", "{changes}");
    assert_eq!(list[0]["entity"]["type"], "provisioned", "{changes}");
    assert_eq!(list[0]["entity"]["value"]["id"], id.as_str(), "{changes}");
}

/// #2460 T020 (FR-015): a daemon owned by coordinator `api`, the only one.
struct OwnedBy(String);

impl CoordinatorOwners for OwnedBy {
    fn coordinator(&self, _id: &str) -> Option<ProvisionedCoordinator> {
        None
    }

    fn owner_of(&self, daemon: &str) -> Result<Option<ProvisionedCoordinator>, StoreError> {
        Ok((daemon == self.0).then(|| ProvisionedCoordinator {
            id: "c1".to_owned(),
            name: "api".to_owned(),
            state: "failed".to_owned(),
            cause: Some("coordinator.pod.not_enrolled".to_owned()),
        }))
    }
}

/// #2460 T020 (FR-015, contracts/coordinator-api.md): the owner cannot stop, remove, replace,
/// edit or start a coordinator's dedicated daemon, and its row carries the coordinator's state.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_daemon_is_refused_to_the_owner_and_shows_its_coordinator() {
    let rig = rig(Role::Owner, true).await;
    let mut ws = Client::connect(rig.addr).await;
    let added = ws.ask(add(1, "coord")).await;
    let daemon = added["row"]["id"].as_str().unwrap().to_owned();
    let other = ws.ask(add(2, "plain")).await["row"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    rig.service
        .as_ref()
        .unwrap()
        .set_owners(Arc::new(OwnedBy(daemon.clone())));
    let edit = json!({"type":"edit_provisioned_daemon","daemon":daemon,
        "settings": pod("coord")["settings"].clone()});
    let requests = [
        json!({"type":"stop_provisioned_daemon","daemon":daemon,"confirm_sessions":[]}),
        json!({"type":"remove_provisioned_daemon","daemon":daemon,"confirm":true}),
        json!({"type":"replace_provisioned_daemon","daemon":daemon}),
        json!({"type":"start_provisioned_daemon","daemon":daemon}),
        edit,
    ];
    for (n, mut request) in requests.into_iter().enumerate() {
        request["id"] = json!(10 + n);
        let reply = ws.ask(request.clone()).await;
        assert_eq!(reply["code"], "refused", "{request} -> {reply}");
        assert_eq!(reply["reason"], "coordinator_owned", "{reply}");
        assert!(
            reply["message"].as_str().unwrap().contains("api"),
            "names the coordinator: {reply}"
        );
    }
    assert_eq!(rig.fake.start_count(), 0, "nothing reached the provisioner");
    let listed = ws
        .ask(json!({"id":20,"type":"list_provisioned_daemons"}))
        .await;
    let rows = listed["rows"].as_array().unwrap();
    let mine = rows.iter().find(|r| r["id"] == daemon.as_str()).unwrap();
    assert_eq!(
        mine["coordinator"],
        json!({"id":"c1","name":"api","state":"failed","cause":"coordinator.pod.not_enrolled"})
    );
    let plain = rows.iter().find(|r| r["id"] == other.as_str()).unwrap();
    assert!(plain.get("coordinator").is_none(), "{plain}");
    let started = ws
        .ask(json!({"id":21,"type":"start_provisioned_daemon","daemon":other}))
        .await;
    assert_eq!(
        started["type"], "ok",
        "another daemon is the owner's: {started}"
    );
}
