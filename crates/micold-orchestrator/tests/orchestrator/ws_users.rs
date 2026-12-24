//! #1733 M4 (T036, in process): the owner's user operations over `/api/ws` against the real
//! sign-in path and the fake identity provider, on a real listener in the test process. The kind
//! suite `auth` (`ops.rs`) runs the same steps against a cluster; this one runs in `cargo test`.
//! Before M4 every case fails: `invite_create`, `user_set_role`, `user_remove` and
//! `identity_unlink` are unknown types and `/auth/link/start` is a 404.
//!
//! Covers FR-012 (invite, role change, removal cut sockets and refresh within 2 s, the last owner
//! stays), FR-018 (link a second provider, an identity owned by another user is refused, the last
//! identity stays), FR-021 (audit without secrets) and SC-005, SC-007 (secret scan).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::audit::{AuditStore, MemoryAuditStore};
use micold_core::access::auth::{AuthStore, MemoryAuthStore, NewUser, Provider, Role, UserId};
use micold_core::access::signin::TokenIssuer;
use micold_core::access::token::KeySet;
use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_e2e::access::fake_idp::FakeIdp;
use micold_e2e::access::secret_scan::SecretScan;
use micold_e2e::access::signin::{Browser, Landed};
use micold_e2e::fleet::cluster::{http_post, SignedIn};
use micold_orchestrator::access::auth_http::{AuthHttp, SignIn};
use micold_orchestrator::access::authn::{unix_now, TokenAuthenticator};
use micold_orchestrator::access::idp::IdpClient;
use micold_orchestrator::access::user_ops::UserOps;
use micold_orchestrator::platform::config::ProviderSettings;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws, ALLOWED};

const REDIRECT: &str = "http://127.0.0.1:8731/signin/complete";
const GITHUB_SECRET: &str = "github-client-secret-for-the-ops-test";
const GOOGLE_SECRET: &str = "google-client-secret-for-the-ops-test";

struct Rig {
    api: Api,
    idp: SocketAddr,
    store: Arc<MemoryAuthStore>,
    audit: Arc<MemoryAuditStore>,
    issuer: Arc<TokenIssuer>,
    _fake: FakeIdp,
    _dir: tempfile::TempDir,
}

fn secret_file(dir: &std::path::Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("{text}\n")).unwrap();
    path
}

async fn rig() -> Rig {
    let (fake, base) = FakeIdp::start();
    let idp: SocketAddr = base.trim_start_matches("http://").parse().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let github = ProviderSettings {
        provider: Provider::GitHub,
        client_id: "github-client".into(),
        client_secret_file: secret_file(dir.path(), "github", GITHUB_SECRET),
        authorize_url: format!("{base}/login/oauth/authorize"),
        token_url: format!("{base}/login/oauth/access_token"),
        api_url: base.clone(),
        discovery_url: String::new(),
    };
    let google = ProviderSettings {
        provider: Provider::Google,
        client_id: "google-client".into(),
        client_secret_file: secret_file(dir.path(), "google", GOOGLE_SECRET),
        authorize_url: String::new(),
        token_url: String::new(),
        api_url: String::new(),
        discovery_url: format!("{base}/.well-known/openid-configuration"),
    };
    let callback = "http://orchestrator.test/auth/callback".to_owned();
    let providers = [github, google]
        .into_iter()
        .map(|p| Arc::new(IdpClient::new(p, callback.clone()).unwrap()))
        .collect();
    let store = Arc::new(MemoryAuthStore::new(TenantId::default()));
    let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
    let issuer = Arc::new(TokenIssuer::new(KeySet::generate().unwrap().1, 900, 3600));
    let clock: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(unix_now);
    let authenticator = Arc::new(TokenAuthenticator::new(
        Arc::clone(&issuer),
        Arc::clone(&store) as Arc<dyn AuthStore>,
        Arc::clone(&clock),
    ));
    let http = AuthHttp::new(
        Arc::clone(&issuer),
        Arc::clone(&store) as Arc<dyn AuthStore>,
        Arc::clone(&audit) as Arc<dyn AuditStore>,
        OriginAllowList::new([ALLOWED]).unwrap(),
        true,
        clock,
    )
    .with_sign_in(SignIn {
        providers,
        redirect_uris: vec![REDIRECT.to_owned()],
        flow_ttl: 600,
        rate_limit_per_minute: 1000,
        trusted_proxies: vec![std::net::IpAddr::from([127, 0, 0, 1])],
    });
    let users = UserOps::new(
        Arc::clone(&store) as Arc<dyn AuthStore>,
        Arc::clone(&audit) as Arc<dyn AuditStore>,
        Arc::clone(&authenticator),
    );
    let api = Api::start_with(ApiOptions {
        authenticator: Some(authenticator as _),
        auth_http: Some(Arc::new(http)),
        users: Some(Arc::new(users)),
        auth_timeout: Duration::from_millis(500),
        ..fast()
    })
    .await;
    Rig {
        api,
        idp,
        store,
        audit,
        issuer,
        _fake: fake,
        _dir: dir,
    }
}

impl Rig {
    fn browser(&self, client: &str) -> Browser {
        Browser {
            api: self.api.addr,
            idp: self.idp,
            origin: ALLOWED.to_owned(),
            redirect_uri: REDIRECT.to_owned(),
            forwarded_for: Some(client.to_owned()),
        }
    }

    /// An owner with no identity (a local owner) and its tokens.
    fn owner(&self, name: &str) -> (UserId, String) {
        let id = UserId::new(name).unwrap();
        self.store
            .create_user(&NewUser {
                id: id.clone(),
                display_name: name.to_owned(),
                role: Role::Owner,
                created_at: unix_now(),
            })
            .unwrap();
        let issued = self
            .issuer
            .sign_in(self.store.as_ref(), &id, unix_now())
            .unwrap();
        (id, issued.access_token)
    }

    async fn socket(&self, token: &str) -> Ws {
        Ws::connect_with_token(self.api.addr, Some(ALLOWED), token)
            .await
            .unwrap()
    }

    fn audit_actions(&self) -> Vec<String> {
        self.audit
            .recent(1000, None)
            .unwrap()
            .into_iter()
            .map(|e| e.action)
            .collect()
    }
}

async fn off<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work).await.unwrap()
}

fn signed(landed: Landed) -> SignedIn {
    match landed {
        Landed::Signed(signed) => signed,
        other => panic!("expected a sign-in, got {other:?}"),
    }
}

fn refused(reply: &Value, reason: &str) {
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["code"], "refused", "{reply}");
    assert_eq!(reply["reason"], reason, "{reply}");
}

/// Invite `role` over `ws` as its owner; the token.
async fn invite_over(ws: &mut Ws, id: u64, role: &str) -> String {
    let reply = ws
        .ask(json!({"id": id, "type": "invite_create", "role": role, "ttl_seconds": 3600}))
        .await;
    assert_eq!(reply["type"], "invite_created", "{reply}");
    reply["token"].as_str().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invite_made_over_the_socket_is_redeemed_through_the_provider() {
    let rig = rig().await;
    let (_, owner_token) = rig.owner("owner");
    let mut owner = rig.socket(&owner_token).await;
    let invite = invite_over(&mut owner, 1, "operator").await;
    let browser = rig.browser("10.0.2.1");
    let text = invite.clone();
    let landed =
        off(move || browser.sign_in("github", Some(&text), &[("id", "4242"), ("login", "ann")]))
            .await;
    let ann = signed(landed);
    let user = rig
        .store
        .user_by_identity(Provider::GitHub, "4242")
        .unwrap()
        .expect("the identity is linked");
    assert_eq!(user.role, Role::Operator);
    rig.socket(&ann.access_token).await;
    // The invite was one use, and its token is in no audit row.
    let again = rig.browser("10.0.2.2");
    let text = invite.clone();
    let landed =
        off(move || again.sign_in("github", Some(&text), &[("id", "5151"), ("login", "bo")])).await;
    assert!(
        matches!(&landed, Landed::Error(e) if e == "refused"),
        "{landed:?}"
    );
    assert!(rig.audit_actions().contains(&"invite_create".to_owned()));
    let rows = format!("{:?}", rig.audit.recent(1000, None).unwrap());
    assert!(!rows.contains(&invite), "{rows}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_change_applies_to_the_next_message_and_a_removal_cuts_sockets_and_refresh() {
    let rig = rig().await;
    let (_, owner_token) = rig.owner("owner");
    let mut owner = rig.socket(&owner_token).await;
    let invite = invite_over(&mut owner, 1, "viewer").await;
    let browser = rig.browser("10.0.3.1");
    let landed =
        off(move || browser.sign_in("github", Some(&invite), &[("id", "77"), ("login", "cy")]))
            .await;
    let cy = signed(landed);
    let cy_id = rig
        .store
        .user_by_identity(Provider::GitHub, "77")
        .unwrap()
        .unwrap()
        .id;
    let mut cy_ws = rig.socket(&cy.access_token).await;
    assert_eq!(
        cy_ws
            .ask(json!({"id": 1, "type": "list_enrollment_tokens"}))
            .await["code"],
        "forbidden"
    );
    // Promote: the very next message of the open socket is served as an owner.
    let ok = owner
        .ask(json!({"id": 2, "type": "user_set_role", "user": cy_id.as_str(), "role": "owner"}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    assert_ne!(
        cy_ws
            .ask(json!({"id": 2, "type": "list_enrollment_tokens"}))
            .await["code"],
        "forbidden"
    );
    // Remove: the socket closes within 2 s and the refresh cookie no longer works.
    let started = Instant::now();
    let ok = owner
        .ask(json!({"id": 3, "type": "user_remove", "user": cy_id.as_str()}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    assert_eq!(cy_ws.closed_code().await, Some(4401));
    assert!(started.elapsed() < Duration::from_secs(2), "SC-005");
    let (addr, cookie) = (
        rig.api.addr,
        format!("micold_refresh={}", cy.refresh_cookie),
    );
    let reply = off(move || {
        http_post(
            addr,
            "/auth/refresh",
            &[("Origin", ALLOWED), ("Cookie", cookie.as_str())],
            "",
        )
        .unwrap()
    })
    .await;
    assert_eq!(reply.status, 401, "{}", reply.body);
    let actions = rig.audit_actions();
    for expected in ["role_change", "user_remove"] {
        assert!(actions.contains(&expected.to_owned()), "{actions:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_owner_cannot_be_removed_or_demoted_and_only_an_owner_may_ask() {
    let rig = rig().await;
    let (owner_id, owner_token) = rig.owner("owner");
    let mut owner = rig.socket(&owner_token).await;
    refused(
        &owner
            .ask(json!({"id": 1, "type": "user_set_role", "user": owner_id.as_str(), "role": "viewer"}))
            .await,
        "last_owner",
    );
    refused(
        &owner
            .ask(json!({"id": 2, "type": "user_remove", "user": owner_id.as_str()}))
            .await,
        "last_owner",
    );
    refused(
        &owner
            .ask(json!({"id": 3, "type": "user_remove", "user": "nobody"}))
            .await,
        "unknown_user",
    );
    assert_eq!(rig.store.owners().unwrap(), 1);
    // An operator is told no, and nothing changes.
    let invite = invite_over(&mut owner, 4, "operator").await;
    let browser = rig.browser("10.0.4.1");
    let landed =
        off(move || browser.sign_in("github", Some(&invite), &[("id", "9"), ("login", "di")]))
            .await;
    let di = signed(landed);
    let mut di_ws = rig.socket(&di.access_token).await;
    for request in [
        json!({"id": 1, "type": "invite_create", "role": "owner"}),
        json!({"id": 2, "type": "user_set_role", "user": owner_id.as_str(), "role": "viewer"}),
        json!({"id": 3, "type": "user_remove", "user": owner_id.as_str()}),
        json!({"id": 4, "type": "identity_unlink", "provider": "github", "subject": "9"}),
    ] {
        assert_eq!(di_ws.ask(request).await["code"], "forbidden");
    }
    assert_eq!(rig.store.owners().unwrap(), 1);
    // Bad invite parameters are refused, not stored.
    refused(
        &owner
            .ask(json!({"id": 5, "type": "invite_create", "role": "viewer", "ttl_seconds": 1}))
            .await,
        "invalid_ttl",
    );
    refused(
        &owner
            .ask(json!({"id": 6, "type": "invite_create", "role": "viewer", "email": "nope"}))
            .await,
        "invalid_email",
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_provider_is_linked_while_signed_in_and_an_identity_of_another_user_is_refused() {
    let rig = rig().await;
    let (owner_id, owner_token) = rig.owner("owner");
    let mut owner = rig.socket(&owner_token).await;
    // Another user already owns github 4242.
    let invite = invite_over(&mut owner, 1, "viewer").await;
    let browser = rig.browser("10.0.5.1");
    off(move || browser.sign_in("github", Some(&invite), &[("id", "4242"), ("login", "ann")]))
        .await;
    // Link github 7 to the owner, then sign in with it.
    let browser = rig.browser("10.0.5.2");
    let token = owner_token.clone();
    let landed = off(move || browser.link("github", &token, &[("id", "7"), ("login", "me")])).await;
    assert!(matches!(landed, Landed::Linked), "{landed:?}");
    let browser = rig.browser("10.0.5.3");
    let back =
        signed(off(move || browser.sign_in("github", None, &[("id", "7"), ("login", "me")])).await);
    assert_eq!(
        rig.store
            .user_by_identity(Provider::GitHub, "7")
            .unwrap()
            .unwrap()
            .id,
        owner_id
    );
    rig.socket(&back.access_token).await;
    // An identity owned by another user is refused and stays where it was.
    let browser = rig.browser("10.0.5.4");
    let token = owner_token.clone();
    let landed =
        off(move || browser.link("github", &token, &[("id", "4242"), ("login", "ann")])).await;
    assert!(
        matches!(&landed, Landed::Error(e) if e == "owned_by_another"),
        "{landed:?}"
    );
    assert_ne!(
        rig.store
            .user_by_identity(Provider::GitHub, "4242")
            .unwrap()
            .unwrap()
            .id,
        owner_id
    );
    // Linking needs a valid access token.
    let browser = rig.browser("10.0.5.5");
    let landed = off(move || browser.link("github", "not-a-token", &[("id", "8")])).await;
    assert!(matches!(landed, Landed::Status(401, _)), "{landed:?}");
    // The last identity stays; with a second one linked, the first can go.
    refused(
        &owner
            .ask(json!({"id": 2, "type": "identity_unlink", "provider": "github", "subject": "7"}))
            .await,
        "last_identity",
    );
    let browser = rig.browser("10.0.5.6");
    let token = owner_token.clone();
    let landed = off(move || {
        browser.link(
            "google",
            &token,
            &[
                ("sub", "g-1"),
                ("email", "o@example.com"),
                ("email_verified", "true"),
            ],
        )
    })
    .await;
    assert!(matches!(landed, Landed::Linked), "{landed:?}");
    let ok = owner
        .ask(json!({"id": 3, "type": "identity_unlink", "provider": "github", "subject": "7"}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    assert!(rig
        .store
        .user_by_identity(Provider::GitHub, "7")
        .unwrap()
        .is_none());
    let actions = rig.audit_actions();
    for expected in ["identity_link", "identity_unlink"] {
        assert!(actions.contains(&expected.to_owned()), "{actions:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_secret_the_run_used_appears_in_a_reply_or_an_audit_row() {
    let rig = rig().await;
    let (owner_id, owner_token) = rig.owner("owner");
    let mut owner = rig.socket(&owner_token).await;
    let invite = invite_over(&mut owner, 1, "operator").await;
    let browser = rig.browser("10.0.6.1");
    let text = invite.clone();
    let ann = signed(
        off(move || browser.sign_in("github", Some(&text), &[("id", "31"), ("login", "ann")]))
            .await,
    );
    let mut replies = Vec::new();
    for request in [
        json!({"id": 2, "type": "user_set_role", "user": owner_id.as_str(), "role": "viewer"}),
        json!({"id": 3, "type": "user_remove", "user": "nobody"}),
        json!({"id": 4, "type": "invite_create", "role": "viewer", "ttl_seconds": 5}),
        json!({"id": 5, "type": "identity_unlink", "provider": "github", "subject": "x"}),
    ] {
        replies.push(owner.ask(request).await.to_string());
    }
    let browser = rig.browser("10.0.6.2");
    let refused_link = off(move || browser.link("github", "bad-token-text", &[("id", "1")])).await;
    replies.push(format!("{refused_link:?}"));
    let scan = SecretScan::new()
        .secret("github client secret", GITHUB_SECRET)
        .secret("google client secret", GOOGLE_SECRET)
        .secret("invite token", &invite)
        .secret("owner access token", &owner_token)
        .secret("invitee access token", &ann.access_token)
        .secret("invitee refresh cookie", &ann.refresh_cookie);
    let audit = format!("{:?}", rig.audit.recent(1000, None).unwrap());
    let errors = replies.join("\n");
    scan.assert_none(&[("api error bodies", &errors), ("audit rows", &audit)]);
}
