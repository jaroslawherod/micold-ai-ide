//! #1733 M1 (T010, SC-001, SC-005, SC-006): every socket needs a token. The first frame signs it
//! in within the timeout; anything else closes it (4401, or 4408 on silence) and sends nothing;
//! the role is read at every message; removal and expiry close an open socket within 2 s; the
//! `/auth/*` routes share the listener.

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::audit::{AuditStore, MemoryAuditStore};
use micold_core::access::auth::{AuthStore, MemoryAuthStore, Role};
use micold_core::access::signin::{create_local_link, TokenIssuer};
use micold_core::access::token::KeySet;
use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_orchestrator::access::auth_http::AuthHttp;
use micold_orchestrator::access::authn::{
    unix_now, AuthEvent, StaticAuthenticator, TokenAuthenticator,
};
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::support::within;
use crate::ws_support::{fast, http_post, Api, Ws, ALLOWED};

fn short_timeout(authenticator: Arc<StaticAuthenticator>) -> ApiOptions {
    ApiOptions {
        authenticator: Some(authenticator),
        auth_timeout: Duration::from_millis(300),
        ..fast()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_socket_that_sends_no_frame_is_closed_4408_and_sent_nothing() {
    let api = Api::start_with(short_timeout(StaticAuthenticator::new(Role::Owner))).await;
    let mut ws = Ws::connect_unauthenticated(api.addr, "/api/ws", Some(ALLOWED))
        .await
        .unwrap();
    assert_eq!(ws.closed_code().await, Some(4408));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_frame_that_is_not_a_valid_token_closes_4401_and_sends_no_data() {
    let api = Api::start_with(short_timeout(StaticAuthenticator::new(Role::Owner))).await;
    let frames = [
        Message::text("garbage"),
        Message::text(json!({"id": 1, "type": "subscribe"}).to_string()),
        Message::text(json!({"type": "ping", "id": 2}).to_string()),
        Message::text(json!({"type": "auth"}).to_string()),
        Message::text(json!({"type": "auth", "token": ""}).to_string()),
        Message::text(json!({"type": "auth", "token": "expired.or.unknown"}).to_string()),
        Message::text(json!({"type": "auth", "token": 5}).to_string()),
        Message::binary(vec![1, 2, 3]),
    ];
    for frame in frames {
        let mut ws = Ws::connect_unauthenticated(api.addr, "/api/ws", Some(ALLOWED))
            .await
            .unwrap();
        futures_util::SinkExt::send(&mut ws.0, frame.clone())
            .await
            .unwrap();
        assert_eq!(ws.closed_code().await, Some(4401), "{frame:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_in_the_url_is_not_accepted() {
    let api = Api::start_with(short_timeout(StaticAuthenticator::new(Role::Owner))).await;
    let mut ws = Ws::connect_unauthenticated(api.addr, "/api/ws?token=test", Some(ALLOWED))
        .await
        .unwrap();
    ws.send(json!({"id": 1, "type": "subscribe"})).await;
    assert_eq!(ws.closed_code().await, Some(4401));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_valid_first_frame_signs_in_and_names_the_user_and_role() {
    let api = Api::start_with(short_timeout(StaticAuthenticator::new(Role::Operator))).await;
    let mut ws = Ws::connect_unauthenticated(api.addr, "/api/ws", Some(ALLOWED))
        .await
        .unwrap();
    ws.send(json!({"type": "auth", "token": "test"})).await;
    let ok = ws.next().await;
    assert_eq!(ok["type"], "auth_ok");
    assert_eq!(ok["user"]["role"], "operator");
    assert_eq!(
        ws.ask(json!({"id": 1, "type": "ping"})).await["type"],
        "pong"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_change_applies_to_the_next_message_with_no_reconnect() {
    let auth = StaticAuthenticator::new(Role::Owner);
    let api = Api::start_with(short_timeout(Arc::clone(&auth))).await;
    let mut ws = api.client().await;
    let request =
        |id: u64| json!({"id": id, "type": "create_enrollment_token", "ttl_seconds": 600});
    let before = ws.ask(request(1)).await;
    // The rig has no enrollment CA: past the role gate the answer is this refusal.
    assert_eq!(before["reason"], "unsupported", "{before}");
    auth.set_role(Role::Viewer);
    let after = ws.ask(request(2)).await;
    assert_eq!(after["code"], "forbidden", "{after}");
    auth.set_role(Role::Owner);
    let restored = ws.ask(request(3)).await;
    assert_eq!(restored["reason"], "unsupported", "{restored}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_user_loses_every_open_socket_within_two_seconds() {
    let auth = StaticAuthenticator::new(Role::Owner);
    let api = Api::start_with(short_timeout(Arc::clone(&auth))).await;
    let mut first = api.client().await;
    let mut second = api.client().await;
    let removed = Instant::now();
    auth.remove();
    assert_eq!(first.closed_code().await, Some(4401));
    assert_eq!(second.closed_code().await, Some(4401));
    assert!(
        removed.elapsed() < Duration::from_secs(2),
        "{:?}",
        removed.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_socket_closes_when_its_token_expires() {
    let auth = StaticAuthenticator::new(Role::Owner);
    auth.expire_at(unix_now() + 1);
    let api = Api::start_with(short_timeout(auth)).await;
    let mut ws = api.client().await;
    let started = Instant::now();
    assert_eq!(ws.closed_code().await, Some(4401));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_renewal_frame_keeps_an_open_socket_past_its_old_expiry() {
    let auth = StaticAuthenticator::new(Role::Owner);
    auth.expire_at(unix_now() + 2);
    let api = Api::start_with(short_timeout(Arc::clone(&auth))).await;
    let mut ws = api.client().await;
    auth.expire_at(u64::MAX);
    ws.send(json!({"type": "auth", "token": "test"})).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let renewed = ws
        .ask(json!({"id": 9, "type": "create_enrollment_token", "ttl_seconds": 600}))
        .await;
    assert_eq!(renewed["reason"], "unsupported", "{renewed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_renewal_frame_with_a_bad_token_closes_4401() {
    let auth = StaticAuthenticator::new(Role::Owner);
    let api = Api::start_with(short_timeout(auth)).await;
    let mut ws = api.client().await;
    ws.send(json!({"type": "auth", "token": "wrong"})).await;
    assert_eq!(ws.closed_code().await, Some(4401));
}

/// The real authenticator over a memory store, with `/auth/*` on the listener.
pub(crate) struct Real {
    pub(crate) api: Api,
    pub(crate) store: Arc<MemoryAuthStore>,
    pub(crate) authenticator: Arc<TokenAuthenticator>,
}

pub(crate) async fn real(loopback: bool) -> Real {
    let store = Arc::new(MemoryAuthStore::new(TenantId::default()));
    let issuer = Arc::new(TokenIssuer::new(KeySet::generate().unwrap().1, 900, 3600));
    let clock: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(unix_now);
    let authenticator = Arc::new(TokenAuthenticator::new(
        Arc::clone(&issuer),
        Arc::clone(&store) as Arc<dyn AuthStore>,
        Arc::clone(&clock),
    ));
    let http = AuthHttp::new(
        issuer,
        Arc::clone(&store) as Arc<dyn AuthStore>,
        Arc::new(MemoryAuditStore::new(TenantId::default())) as Arc<dyn AuditStore>,
        OriginAllowList::new([ALLOWED]).unwrap(),
        loopback,
        clock,
    );
    let api = Api::start_with(ApiOptions {
        authenticator: Some(Arc::clone(&authenticator) as _),
        auth_http: Some(Arc::new(http)),
        auth_timeout: Duration::from_millis(500),
        ..fast()
    })
    .await;
    Real {
        api,
        store,
        authenticator,
    }
}

/// A fresh local access link's token.
fn new_link(real: &Real) -> String {
    let link = create_local_link(real.store.as_ref(), unix_now()).unwrap();
    link.expose().clone()
}

/// Post `link` to `/auth/local`: the status, head and body.
async fn post_link(real: &Real, link: &str) -> (u16, String, String) {
    let body = json!({"token": link}).to_string();
    http_post(real.api.addr, "/auth/local", Some(ALLOWED), &body).await
}

/// Redeem a fresh local link (the owner): its token response and refresh cookie.
pub(crate) async fn redeem(real: &Real) -> (Value, String) {
    redeem_link(real, &new_link(real)).await
}

async fn redeem_link(real: &Real, link: &str) -> (Value, String) {
    let (status, head, body) = post_link(real, link).await;
    assert_eq!(status, 200, "{body}");
    let cookie = head
        .lines()
        .find_map(|l| l.strip_prefix("Set-Cookie: micold_refresh="))
        .and_then(|c| c.split(';').next())
        .unwrap()
        .to_owned();
    (serde_json::from_str(&body).unwrap(), cookie)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redeemed_link_gives_a_token_the_socket_accepts_and_a_second_use_is_refused() {
    let real = real(true).await;
    let link = new_link(&real);
    let (issued, _) = redeem_link(&real, &link).await;
    let token = issued["access_token"].as_str().unwrap();
    let mut ws = Ws::connect_with_token(real.api.addr, Some(ALLOWED), token)
        .await
        .unwrap();
    assert_eq!(
        ws.ask(json!({"id": 1, "type": "ping"})).await["type"],
        "pong"
    );
    // A well-formed token of the same user that another key signed is not this orchestrator's.
    let owner = real.store.users().unwrap().remove(0).id;
    let foreign = TokenIssuer::new(KeySet::generate().unwrap().1, 900, 3600)
        .sign_in(real.store.as_ref(), &owner, unix_now())
        .unwrap();
    let mut stranger = Ws::connect_unauthenticated(real.api.addr, "/api/ws", Some(ALLOWED))
        .await
        .unwrap();
    stranger
        .send(json!({"type": "auth", "token": foreign.access_token}))
        .await;
    assert_eq!(stranger.closed_code().await, Some(4401));
    assert_eq!(post_link(&real, &link).await.0, 401, "a used link");
    assert_eq!(post_link(&real, "never-made").await.0, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_link_on_an_empty_store_makes_the_owner_and_a_second_signs_the_same_one_in() {
    let real = real(true).await;
    assert!(real.store.users().unwrap().is_empty());
    let (first, _) = redeem(&real).await;
    let mut ws = Ws::connect_unauthenticated(real.api.addr, "/api/ws", Some(ALLOWED))
        .await
        .unwrap();
    ws.send(json!({"type": "auth", "token": first["access_token"]}))
        .await;
    let ok = ws.next().await;
    assert_eq!(ok["user"]["role"], "owner", "{ok}");
    redeem(&real).await;
    let users = real.store.users().unwrap();
    assert_eq!(users.len(), 1, "nobody else is made: {users:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_the_user_closes_the_real_socket_and_refuses_the_next_refresh() {
    let real = real(true).await;
    let (issued, cookie) = redeem(&real).await;
    let mut ws = Ws::connect_with_token(
        real.api.addr,
        Some(ALLOWED),
        issued["access_token"].as_str().unwrap(),
    )
    .await
    .unwrap();
    let user = real.store.users().unwrap().remove(0).id;
    real.store.remove_user(&user, unix_now()).unwrap();
    real.authenticator.publish(AuthEvent::Removed(user));
    assert_eq!(ws.closed_code().await, Some(4401));
    let headers = format!("Cookie: micold_refresh={cookie}");
    let (status, _, _) = refresh(real.api.addr, &headers).await;
    assert_eq!(status, 401);
}

async fn refresh(addr: std::net::SocketAddr, cookie: &str) -> (u16, String, String) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST /auth/refresh HTTP/1.1\r\nHost: h\r\nOrigin: {ALLOWED}\r\n{cookie}\r\nContent-Length: 0\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    within("the HTTP reply", stream.read_to_string(&mut reply))
        .await
        .unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap_or((&reply, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap();
    (status, head.to_owned(), body.to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_over_the_listener_rotates_and_the_old_cookie_is_a_replay() {
    let real = real(true).await;
    let (_, first) = redeem(&real).await;
    let (status, head, body) =
        refresh(real.api.addr, &format!("Cookie: micold_refresh={first}")).await;
    assert_eq!(status, 200, "{body}");
    let second = head
        .lines()
        .find_map(|l| l.strip_prefix("Set-Cookie: micold_refresh="))
        .and_then(|c| c.split(';').next())
        .unwrap()
        .to_owned();
    assert_ne!(first, second);
    let (replay, _, _) = refresh(real.api.addr, &format!("Cookie: micold_refresh={first}")).await;
    assert_eq!(replay, 401);
    let (after, _, _) = refresh(real.api.addr, &format!("Cookie: micold_refresh={second}")).await;
    assert_eq!(after, 401, "the replay revoked the family");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_local_link_does_not_exist_on_a_non_loopback_bind() {
    let real = real(false).await;
    let link = create_local_link(real.store.as_ref(), unix_now()).unwrap();
    let (status, _, _) = http_post(
        real.api.addr,
        "/auth/local",
        Some(ALLOWED),
        &json!({"token": link.expose()}).to_string(),
    )
    .await;
    assert_eq!(status, 404);
    assert!(real.store.users().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_paths_without_a_service_and_other_paths_are_404() {
    let api = Api::start().await;
    let (status, _, _) = http_post(api.addr, "/auth/local", None, "{}").await;
    assert_eq!(status, 404);
    assert!(Ws::connect_path(api.addr, "/other", Some(ALLOWED))
        .await
        .is_err());
}
