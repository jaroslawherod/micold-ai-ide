//! #1953 M1 (T006): the owner's read of the users over `/api/ws` and the screen's operations on
//! them, against the in-memory stores on a real listener. Covers US1 scenarios 1-5, FR-001,
//! FR-011, FR-015 and SC-005. M2 (T015) adds `list_invites` (US2, FR-002, FR-013, FR-016, SC-004).

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::client_api::origin::OriginAllowList;
use micold_core::orchestrator::signin::TokenIssuer;
use micold_core::orchestrator::token::KeySet;
use micold_core::orchestrator::{
    AuditStore, AuthStore, Identity, MemoryAuditStore, MemoryAuthStore, NewUser, Provider, Role,
    TenantId, UserId,
};
use micold_daemon::orchestrator::auth_http::AuthHttp;
use micold_daemon::orchestrator::authn::{unix_now, TokenAuthenticator};
use micold_daemon::orchestrator::user_ops::UserOps;
use micold_daemon::orchestrator::ws::ApiOptions;
use micold_e2e::cluster::http_post;
use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws, ALLOWED};

struct Rig {
    api: Api,
    store: Arc<MemoryAuthStore>,
    audit: Arc<MemoryAuditStore>,
    issuer: Arc<TokenIssuer>,
}

async fn rig() -> Rig {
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
    );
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
        store,
        audit,
        issuer,
    }
}

/// A signed-in user: the access token and the refresh token.
struct Login {
    id: UserId,
    access: String,
    refresh: String,
}

impl Rig {
    /// A user of `role` linked to a GitHub identity `subject`, signed in.
    fn user(&self, name: &str, role: Role, subject: &str) -> Login {
        let id = UserId::new(name).unwrap();
        self.store
            .create_user(&NewUser {
                id: id.clone(),
                display_name: name.to_owned(),
                role,
                created_at: 100,
            })
            .unwrap();
        self.store
            .link_identity(&Identity {
                provider: Provider::GitHub,
                subject: subject.to_owned(),
                user: id.clone(),
                email: Some(format!("{name}@example.test")),
                email_verified: true,
            })
            .unwrap();
        let issued = self
            .issuer
            .sign_in(self.store.as_ref(), &id, unix_now())
            .unwrap();
        Login {
            id,
            access: issued.access_token,
            refresh: issued.refresh_token.expose().clone(),
        }
    }

    async fn socket(&self, login: &Login) -> Ws {
        Ws::connect_with_token(self.api.addr, Some(ALLOWED), &login.access)
            .await
            .unwrap()
    }
}

fn row<'a>(reply: &'a Value, id: &str) -> &'a Value {
    reply["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap_or_else(|| panic!("no row {id} in {reply}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_lists_active_users_with_identities_and_only_their_own_subject() {
    let rig = rig().await;
    let ann = rig.user("ann", Role::Owner, "1001");
    rig.user("bo", Role::Operator, "1002");
    let cy = rig.user("cy", Role::Viewer, "1003");
    rig.store.remove_user(&cy.id, unix_now()).unwrap();
    let mut owner = rig.socket(&ann).await;
    let reply = owner.ask(json!({"id": 1, "type": "list_users"})).await;
    assert_eq!(reply["type"], "users", "{reply}");
    assert_eq!(reply["rows"].as_array().unwrap().len(), 2, "{reply}");
    let own = row(&reply, "ann");
    assert_eq!(own["role"], "owner");
    assert_eq!(own["name"], "ann");
    assert_eq!(own["created_at"], 100);
    assert_eq!(
        own["identities"][0],
        json!({"provider": "github", "email": "ann@example.test", "verified": true, "subject": "1001"})
    );
    assert_eq!(
        row(&reply, "bo")["identities"][0],
        json!({"provider": "github", "email": "bo@example.test", "verified": true}),
        "another user's subject is dropped"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_or_viewer_is_refused_before_any_read() {
    let rig = rig().await;
    rig.user("ann", Role::Owner, "1");
    let operator = rig.user("bo", Role::Operator, "2");
    let viewer = rig.user("cy", Role::Viewer, "3");
    for login in [&operator, &viewer] {
        let mut ws = rig.socket(login).await;
        let reply = ws.ask(json!({"id": 1, "type": "list_users"})).await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], "forbidden", "{reply}");
        assert!(!reply.to_string().contains("ann"), "{reply}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_change_shows_in_the_list_and_applies_on_the_next_message() {
    let rig = rig().await;
    let ann = rig.user("ann", Role::Owner, "1");
    let bo = rig.user("bo", Role::Owner, "2");
    let mut owner = rig.socket(&ann).await;
    let mut demoted = rig.socket(&bo).await;
    let before = demoted.ask(json!({"id": 1, "type": "list_users"})).await;
    assert_eq!(before["type"], "users", "{before}");
    let ok = owner
        .ask(json!({"id": 1, "type": "user_set_role", "user": "bo", "role": "viewer"}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    let reply = owner.ask(json!({"id": 2, "type": "list_users"})).await;
    assert_eq!(row(&reply, "bo")["role"], "viewer");
    // The open socket is served as a viewer now: an owner-only read is refused.
    let after = demoted.ask(json!({"id": 2, "type": "list_users"})).await;
    assert_eq!(after["code"], "forbidden", "{after}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_owner_is_refused_and_two_owners_demoting_themselves_leave_one() {
    let rig = rig().await;
    let ann = rig.user("ann", Role::Owner, "1");
    let mut alone = rig.socket(&ann).await;
    for (id, body) in [
        (
            1,
            json!({"type": "user_set_role", "user": "ann", "role": "viewer"}),
        ),
        (2, json!({"type": "user_remove", "user": "ann"})),
    ] {
        let mut request = body;
        request["id"] = json!(id);
        let reply = alone.ask(request).await;
        assert_eq!(reply["code"], "refused", "{reply}");
        assert_eq!(reply["reason"], "last_owner", "{reply}");
    }
    let bo = rig.user("bo", Role::Owner, "2");
    let mut first = rig.socket(&ann).await;
    let mut second = rig.socket(&bo).await;
    let demote =
        |who: &str| json!({"id": 9, "type": "user_set_role", "user": who, "role": "viewer"});
    let (a, b) = tokio::join!(first.ask(demote("ann")), second.ask(demote("bo")));
    let oks = [&a, &b].iter().filter(|r| r["type"] == "ok").count();
    let last = [&a, &b]
        .iter()
        .filter(|r| r["reason"] == "last_owner")
        .count();
    assert_eq!((oks, last), (1, 1), "{a} {b}");
    assert_eq!(rig.store.owners().unwrap(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removal_closes_the_sockets_drops_the_row_and_fails_the_refresh() {
    let rig = rig().await;
    let ann = rig.user("ann", Role::Owner, "1");
    let bo = rig.user("bo", Role::Operator, "2");
    let mut owner = rig.socket(&ann).await;
    let mut gone = rig.socket(&bo).await;
    let started = Instant::now();
    let ok = owner
        .ask(json!({"id": 1, "type": "user_remove", "user": "bo"}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    assert_eq!(gone.closed_code().await, Some(4401));
    assert!(started.elapsed() < Duration::from_secs(2), "SC-005");
    let reply = owner.ask(json!({"id": 2, "type": "list_users"})).await;
    assert_eq!(reply["rows"].as_array().unwrap().len(), 1, "{reply}");
    let (addr, cookie) = (rig.api.addr, format!("micold_refresh={}", bo.refresh));
    let refresh = tokio::task::spawn_blocking(move || {
        http_post(
            addr,
            "/auth/refresh",
            &[("Origin", ALLOWED), ("Cookie", cookie.as_str())],
            "",
        )
        .unwrap()
    })
    .await
    .unwrap();
    assert_eq!(refresh.status, 401, "{}", refresh.body);
    let again = owner
        .ask(json!({"id": 3, "type": "user_remove", "user": "bo"}))
        .await;
    assert_eq!(again["reason"], "unknown_user", "{again}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_or_viewer_is_refused_list_invites() {
    let rig = rig().await;
    rig.user("ann", Role::Owner, "1");
    let operator = rig.user("bo", Role::Operator, "2");
    let viewer = rig.user("cy", Role::Viewer, "3");
    for login in [&operator, &viewer] {
        let mut ws = rig.socket(login).await;
        let reply = ws.ask(json!({"id": 1, "type": "list_invites"})).await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], "forbidden", "{reply}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_created_invite_lists_without_its_token_and_an_unaddressed_one_has_no_email() {
    let rig = rig().await;
    let ann = rig.user("ann", Role::Owner, "1");
    let mut owner = rig.socket(&ann).await;
    let empty = owner.ask(json!({"id": 1, "type": "list_invites"})).await;
    assert_eq!(empty["type"], "invites", "{empty}");
    assert_eq!(empty["rows"], json!([]));
    let addressed = owner
        .ask(json!({"id": 2, "type": "invite_create", "role": "operator", "email": "new@example.test", "ttl_seconds": 3600}))
        .await;
    assert_eq!(addressed["type"], "invite_created", "{addressed}");
    let token = addressed["token"].as_str().unwrap().to_owned();
    assert!(
        !addressed.to_string().contains("new@example.test"),
        "the create reply carries no invitee email: {addressed}"
    );
    let open = owner
        .ask(json!({"id": 3, "type": "invite_create", "role": "viewer"}))
        .await;
    assert_eq!(open["type"], "invite_created", "{open}");
    let reply = owner.ask(json!({"id": 4, "type": "list_invites"})).await;
    assert_eq!(reply["type"], "invites", "{reply}");
    let rows = reply["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{reply}");
    let by_role = |role: &str| rows.iter().find(|r| r["role"] == role).unwrap();
    let (mine, any) = (by_role("operator"), by_role("viewer"));
    assert_eq!(mine["email"], "new@example.test");
    assert_eq!(mine["created_by"], "ann");
    assert_eq!(mine["redeemed"], false);
    assert_eq!(mine["expired"], false);
    assert_eq!(mine["expires_at"], addressed["expires_at"]);
    assert!(any.get("email").is_none(), "unaddressed: {any}");
    let text = reply.to_string();
    for secret in [token.as_str(), open["token"].as_str().unwrap()] {
        assert!(!text.contains(secret), "no token in the list: {text}");
    }
    assert!(!text.contains("token"), "no token field: {text}");
    let audit = format!("{:?}", rig.audit.recent(50, None).unwrap());
    assert!(audit.contains("invite_create"), "{audit}");
    assert!(
        !audit.contains(&token) && !audit.contains("new@example.test"),
        "SC-004, FR-013: {audit}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_email_or_lifetime_is_refused_and_no_invite_exists() {
    let rig = rig().await;
    let ann = rig.user("ann", Role::Owner, "1");
    let mut owner = rig.socket(&ann).await;
    let bad_email = owner
        .ask(json!({"id": 1, "type": "invite_create", "role": "viewer", "email": "nobody"}))
        .await;
    assert_eq!(bad_email["reason"], "invalid_email", "{bad_email}");
    for ttl in [59_u64, 30 * 24 * 3600 + 1] {
        let reply = owner
            .ask(json!({"id": 2, "type": "invite_create", "role": "viewer", "ttl_seconds": ttl}))
            .await;
        assert_eq!(reply["reason"], "invalid_ttl", "{reply}");
    }
    let list = owner.ask(json!({"id": 3, "type": "list_invites"})).await;
    assert_eq!(list["rows"], json!([]), "{list}");
}
