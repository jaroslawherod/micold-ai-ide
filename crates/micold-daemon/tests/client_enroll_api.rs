//! #1729 M3, US5 (FR-019, FR-020, FR-022): the Owner's enrollment requests of `/api/ws`. An Owner
//! creates a token (the secret in that reply only), lists tokens, revokes a pending one (a used
//! one is refused `not_pending`) and revokes a daemon; an Operator or a Viewer is `forbidden` for
//! every one of them, the list included, and nothing changes; the Daemons list names each
//! enrolled daemon's certificate state.

#[path = "link_cert/support.rs"]
mod support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::client_api::messages::{DaemonDetail, DaemonStatus};
use micold_core::client_api::origin::OriginAllowList;
use micold_core::orchestrator::audit::MemoryAuditStore;
use micold_core::orchestrator::ca::{BuiltinCa, CertLifetime};
use micold_core::orchestrator::enroll::{CreateToken, Endpoints, EnrollmentService};
use micold_core::orchestrator::{MemoryAuthStore, Role, TenantId};
use micold_daemon::orchestrator::authn::{StaticAuthenticator, STATIC_TOKEN};
use micold_daemon::orchestrator::enroll_api::with_enrollment;
use micold_daemon::orchestrator::ws::{self, ApiOptions};
use serde_json::{json, Value};
use support::{enroll, now, orchestrator, owner, Ca};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

const ORIGIN: &str = "http://127.0.0.1:8731";
const ENROLL_URL: &str = "https://orch.example:8443/v1/enroll";

struct Rig {
    service: Arc<EnrollmentService>,
    ca: Ca,
    addr: SocketAddr,
}

/// An orchestrator over an in-memory store with a CA, serving `/api/ws` to a user of `role`.
async fn rig(role: Role) -> Rig {
    let ca = Ca::new();
    let tenant = TenantId::default();
    let service = Arc::new(
        EnrollmentService::new(
            tenant.clone(),
            Arc::new(MemoryAuthStore::new(tenant.clone())),
            Arc::new(MemoryAuditStore::new(tenant)),
            Arc::new(BuiltinCa::load(&ca.cert_pem, &ca.key_pem).unwrap()),
            CertLifetime::default(),
        )
        .with_endpoints(Endpoints {
            url: "https://orch.example:8443".into(),
            enroll_url: ENROLL_URL.into(),
        }),
    );
    let directory = orchestrator(&service).directory();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(ws::serve(
        listener,
        OriginAllowList::new([ORIGIN]).unwrap(),
        directory,
        ApiOptions {
            authenticator: Some(StaticAuthenticator::new(role)),
            ..ApiOptions::default()
        },
    ));
    Rig { service, ca, addr }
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

    async fn ask(&mut self, request: Value) -> Value {
        let id = request["id"].clone();
        self.0
            .send(Message::text(request.to_string()))
            .await
            .unwrap();
        loop {
            let next = tokio::time::timeout(Duration::from_secs(10), self.0.next())
                .await
                .expect("a reply arrives");
            if let Some(Ok(Message::Text(text))) = next {
                let reply: Value = serde_json::from_str(text.as_str()).unwrap();
                if reply["id"] == id {
                    return reply;
                }
            }
        }
    }
}

fn create_request(id: u64) -> Value {
    json!({"id":id,"type":"create_enrollment_token","ttl_seconds":600,"label":"build box"})
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_creates_a_token_and_only_that_reply_holds_the_secret() {
    let rig = rig(Role::Owner).await;
    let mut ws = Client::connect(rig.addr).await;
    let created = ws.ask(create_request(1)).await;
    assert_eq!(created["type"], "enrollment_token_created", "{created}");
    let token = created["token"].as_str().unwrap();
    assert!(token.starts_with("mce_"), "{created}");
    assert_eq!(created["enroll_url"], ENROLL_URL);
    assert_eq!(created["url"], "https://orch.example:8443");
    assert_eq!(created["ca_sha256"], rig.service.ca().fingerprint());
    assert!(created["expires_at"].as_u64().unwrap() > now());
    let command = created["command"].as_str().unwrap();
    for part in [
        "micold-daemon enroll",
        "--enroll-url https://orch.example:8443/v1/enroll",
        &format!("--ca-sha256 {}", rig.service.ca().fingerprint()),
        "--token-file",
    ] {
        assert!(command.contains(part), "{command}");
    }
    assert!(
        !command.contains(token),
        "the command never carries the secret"
    );
    let line = created["config_line"].as_str().unwrap();
    assert!(line.starts_with("[orchestrator]\n"), "{line}");
    assert!(line.contains("enroll_url = \"https://orch.example:8443/v1/enroll\""));
    assert!(line.contains(&format!(
        "ca_sha256 = \"{}\"",
        rig.service.ca().fingerprint()
    )));
    assert!(line.contains("enrollment_token_file = "));
    assert!(!line.contains(token));

    let listed = ws
        .ask(json!({"id":2,"type":"list_enrollment_tokens"}))
        .await;
    assert_eq!(listed["type"], "enrollment_tokens", "{listed}");
    let row = &listed["tokens"][0];
    assert_eq!(row["token_id"], created["token_id"]);
    assert_eq!(row["state"], "pending");
    assert_eq!(row["label"], "build box");
    assert_eq!(row["created_by"], "client:owner");
    assert!(
        !listed.to_string().contains(token),
        "the list never shows the secret"
    );
    assert!(!listed.to_string().contains("mce_"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_lifetime_label_or_bound_id_is_refused_with_its_reason() {
    let rig = rig(Role::Owner).await;
    let mut ws = Client::connect(rig.addr).await;
    for (request, reason) in [
        (
            json!({"id":1,"type":"create_enrollment_token","ttl_seconds":10}),
            "ttl_out_of_range",
        ),
        (
            json!({"id":2,"type":"create_enrollment_token","label":"a\u{7}b"}),
            "invalid_label",
        ),
        (
            json!({"id":3,"type":"create_enrollment_token","bound_daemon_id":"not an id!"}),
            "invalid_daemon_id",
        ),
    ] {
        let reply = ws.ask(request).await;
        assert_eq!(reply["code"], "refused", "{reply}");
        assert_eq!(reply["reason"], reason, "{reply}");
    }
    let listed = ws
        .ask(json!({"id":4,"type":"list_enrollment_tokens"}))
        .await;
    assert_eq!(listed["tokens"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pending_token_is_revoked_and_a_used_or_revoked_one_is_not_pending() {
    let rig = rig(Role::Owner).await;
    let mut ws = Client::connect(rig.addr).await;
    let first = ws.ask(create_request(1)).await;
    let (id, token) = (
        first["token_id"].as_str().unwrap().to_owned(),
        first["token"].as_str().unwrap().to_owned(),
    );
    let ok = ws
        .ask(json!({"id":2,"type":"revoke_enrollment_token","token_id":id}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    let again = ws
        .ask(json!({"id":3,"type":"revoke_enrollment_token","token_id":id}))
        .await;
    assert_eq!(again["reason"], "not_pending", "{again}");
    // Presented, a revoked token is refused.
    let service = Arc::clone(&rig.service);
    let refused = support::off(move || service.enroll(&token, b"x", now())).await;
    assert!(refused.is_err());

    // A token a daemon redeemed is used, not pending.
    let (daemon, _, _) = enroll(&rig.service, &rig.ca).await;
    let listed = ws
        .ask(json!({"id":4,"type":"list_enrollment_tokens"}))
        .await;
    let rows = listed["tokens"].as_array().unwrap();
    let used = rows.iter().find(|r| r["state"] == "redeemed").unwrap();
    assert_eq!(used["used_by_daemon"], daemon);
    assert!(rows.iter().any(|r| r["state"] == "revoked"));
    let reply = ws
        .ask(json!({"id":5,"type":"revoke_enrollment_token","token_id":used["token_id"]}))
        .await;
    assert_eq!(reply["reason"], "not_pending", "{reply}");
    let unknown = ws
        .ask(json!({"id":6,"type":"revoke_enrollment_token","token_id":"nope"}))
        .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_revokes_an_enrolled_daemon_and_the_list_names_its_certificate_state() {
    let rig = rig(Role::Owner).await;
    let mut ws = Client::connect(rig.addr).await;
    let (daemon, _, _) = enroll(&rig.service, &rig.ca).await;
    let detail = |id: &str| DaemonDetail {
        id: id.to_owned(),
        name: id.to_owned(),
        status: DaemonStatus::Online,
        kind: "host".into(),
        protocol_version: 1,
        last_seen: 0,
        capabilities: Vec::new(),
        cert: None,
        enrollment: None,
        env_notice: Vec::new(),
    };
    let service = Arc::clone(&rig.service);
    let rows = with_enrollment(
        Some(service),
        None,
        vec![detail(&daemon), detail("plain")],
        now(),
    )
    .await
    .unwrap();
    let cert = rows[0]
        .cert
        .as_ref()
        .expect("an enrolled daemon has a certificate");
    assert_eq!(cert.state, "valid");
    assert!(cert.expires_at.unwrap() > now());
    assert!(
        rows[1].cert.is_none(),
        "a daemon that never enrolled has none"
    );
    // Past its expiry and not renewed.
    let later = now() + 30 * 86_400;
    let rows = with_enrollment(
        Some(Arc::clone(&rig.service)),
        None,
        vec![detail(&daemon)],
        later,
    )
    .await
    .unwrap();
    assert_eq!(rows[0].cert.as_ref().unwrap().state, "expired");

    let ok = ws
        .ask(json!({"id":1,"type":"revoke_daemon","daemon_id":daemon,"reason":"lost laptop"}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    let rows = with_enrollment(
        Some(Arc::clone(&rig.service)),
        None,
        vec![detail(&daemon)],
        now(),
    )
    .await
    .unwrap();
    assert_eq!(rows[0].cert.as_ref().unwrap().state, "revoked");
    let unknown = ws
        .ask(json!({"id":2,"type":"revoke_daemon","daemon_id":"no-such-daemon","reason":"x"}))
        .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_or_a_viewer_is_forbidden_every_enrollment_request_and_nothing_changes() {
    for role in [Role::Operator, Role::Viewer] {
        let rig = rig(role).await;
        let (daemon, _, _) = enroll(&rig.service, &rig.ca).await;
        let pending = {
            let service = Arc::clone(&rig.service);
            support::off(move || {
                service
                    .create(&owner(), &CreateToken::default(), now())
                    .unwrap()
                    .token_id
            })
            .await
        };
        let mut ws = Client::connect(rig.addr).await;
        for request in [
            create_request(1),
            json!({"id":2,"type":"list_enrollment_tokens"}),
            json!({"id":3,"type":"revoke_enrollment_token","token_id":pending}),
            json!({"id":4,"type":"revoke_daemon","daemon_id":daemon,"reason":"x"}),
            json!({"id":5,"type":"provision_daemon","daemon_id":"box-9","placement":{"kind":"host"}}),
        ] {
            let reply = ws.ask(request).await;
            assert_eq!(reply["type"], "error", "{role:?} {reply}");
            assert_eq!(reply["code"], "forbidden", "{role:?} {reply}");
        }
        let service = Arc::clone(&rig.service);
        let (rows, enrolled) = support::off(move || {
            (
                service.list().unwrap(),
                service.enrolled(&daemon.parse().unwrap()).unwrap().unwrap(),
            )
        })
        .await;
        assert_eq!(rows.len(), 2, "{role:?}: no token was created");
        assert!(rows
            .iter()
            .any(|r| r.token_id == pending && r.revoked_at.is_none()));
        assert!(
            enrolled.revoked_at.is_none(),
            "{role:?}: the daemon is not revoked"
        );
    }
}
