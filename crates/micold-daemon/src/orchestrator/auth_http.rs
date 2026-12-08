//! `/auth/*` (#1733, `contracts/auth-http.md`): hand-written HTTP/1.1 on the client API listener,
//! no web framework. M1 serves the provider list, the refresh cookie (rotation, replay, logout)
//! and the redemption of the one-time local access link. Every refusal is the same
//! `{"error":"refused"}` whatever the cause (FR-009); a response carries `Cache-Control:
//! no-store`, and a listed `Origin` gets the CORS headers of the contract (never `*`).

use std::sync::Arc;
use std::time::Duration;

use micold_core::client_api::origin::OriginAllowList;
use micold_core::orchestrator::signin::{Issued, Refusal, TokenIssuer};
use micold_core::orchestrator::{AuditStore, AuthStore, NewAuditEntry};
use serde::Deserialize;
use tokio::net::TcpStream;

use super::http_min::{self, Head, Reply};

/// The longest request body accepted.
pub const MAX_BODY: usize = 16 * 1024;
/// The refresh cookie's name.
pub const COOKIE: &str = "micold_refresh";
/// The cookie's path.
pub const COOKIE_PATH: &str = "/auth";
/// How long a peer may take for its whole request.
const IO_TIMEOUT: Duration = Duration::from_secs(10);

/// What a route needs from the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// Nothing: the provider list and the sign-in endpoints.
    Nothing,
    /// The refresh cookie and an allowed `Origin`.
    Cookie,
    /// The one-time local access link token in the body.
    LinkToken,
}

/// One route of the table.
#[derive(Debug, Clone, Copy)]
pub struct Route {
    /// The method.
    pub method: &'static str,
    /// The path.
    pub path: &'static str,
    /// What it needs.
    pub needs: Needs,
}

/// Every route this listener answers besides `/api/ws`: the table SC-001's test enumerates.
pub const ROUTES: &[Route] = &[
    Route {
        method: "GET",
        path: "/auth/providers",
        needs: Needs::Nothing,
    },
    Route {
        method: "POST",
        path: "/auth/refresh",
        needs: Needs::Cookie,
    },
    Route {
        method: "POST",
        path: "/auth/logout",
        needs: Needs::Cookie,
    },
    Route {
        method: "POST",
        path: "/auth/local",
        needs: Needs::LinkToken,
    },
];

/// A configured sign-in provider, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    /// `github` or `google`.
    pub id: String,
    /// The name on the button.
    pub name: String,
}

/// The `/auth/*` service.
pub struct AuthHttp {
    issuer: Arc<TokenIssuer>,
    store: Arc<dyn AuthStore>,
    audit: Arc<dyn AuditStore>,
    allow: OriginAllowList,
    loopback: bool,
    providers: Vec<ProviderInfo>,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl std::fmt::Debug for AuthHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthHttp")
            .field("loopback", &self.loopback)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct LocalRequest {
    token: String,
}

fn refused() -> Reply {
    Reply::error(401, "refused")
}

impl AuthHttp {
    /// The service over `store`, issuing with `issuer`. `allow` is the CORS and `Origin`
    /// allow-list; `loopback` says whether the API listener is bound to loopback (only then
    /// `/auth/local` exists).
    pub fn new(
        issuer: Arc<TokenIssuer>,
        store: Arc<dyn AuthStore>,
        audit: Arc<dyn AuditStore>,
        allow: OriginAllowList,
        loopback: bool,
        clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    ) -> Self {
        Self {
            issuer,
            store,
            audit,
            allow,
            loopback,
            providers: Vec::new(),
            clock,
        }
    }

    /// Serve one connection: read the request, answer it, close.
    pub async fn serve(self: Arc<Self>, mut stream: TcpStream) {
        let reply = match tokio::time::timeout(IO_TIMEOUT, self.exchange(&mut stream)).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) | Err(_) => Reply::error(408, "request_timeout"),
        };
        let _ = http_min::write_reply(&mut stream, &reply).await;
    }

    async fn exchange<S>(&self, stream: &mut S) -> std::io::Result<Reply>
    where
        S: tokio::io::AsyncRead + Unpin,
    {
        let head = match http_min::read_head(stream).await? {
            Ok(head) => head,
            Err(_) => return Ok(Reply::error(400, "malformed_request")),
        };
        let allowed_origin = head
            .header("origin")
            .filter(|origin| self.allow.allows(Some(origin), false))
            .map(str::to_owned);
        let reply = self.route(stream, &head).await?;
        Ok(match allowed_origin {
            Some(origin) => reply
                .with(format!("Access-Control-Allow-Origin: {origin}"))
                .with("Access-Control-Allow-Credentials: true")
                .with("Vary: Origin"),
            None => reply,
        })
    }

    async fn route<S>(&self, stream: &mut S, head: &Head) -> std::io::Result<Reply>
    where
        S: tokio::io::AsyncRead + Unpin,
    {
        if head.method == "OPTIONS" && head.path().starts_with("/auth/") {
            let reply = Reply::json(204, String::new());
            return Ok(match head.header("origin") {
                Some(origin) if self.allow.allows(Some(origin), false) => reply
                    .with("Access-Control-Allow-Methods: GET, POST")
                    .with("Access-Control-Allow-Headers: Content-Type, Authorization")
                    .with("Access-Control-Max-Age: 600"),
                _ => reply,
            });
        }
        let Some(route) = ROUTES
            .iter()
            .find(|r| r.method == head.method && r.path == head.path())
        else {
            return Ok(Reply::error(404, "not_found"));
        };
        if route.path == "/auth/local" && !self.loopback {
            return Ok(Reply::error(404, "not_found"));
        }
        // A body is only read where one is declared: a browser's empty POST may send none.
        let body = if head.method == "POST" && head.content_length().is_some() {
            match http_min::read_body(stream, head, MAX_BODY).await? {
                Ok(body) => body,
                Err(http_min::Refused::TooLarge) => return Ok(Reply::error(413, "too_large")),
                Err(http_min::Refused::Malformed) => {
                    return Ok(Reply::error(400, "malformed_request"))
                }
            }
        } else {
            Vec::new()
        };
        Ok(self.handle(route, head, &body).await)
    }

    async fn handle(&self, route: &Route, head: &Head, body: &[u8]) -> Reply {
        match route.path {
            "/auth/providers" => self.providers(),
            "/auth/refresh" | "/auth/logout" => {
                let origin_ok = head
                    .header("origin")
                    .is_some_and(|origin| self.allow.allows(Some(origin), false));
                if !origin_ok {
                    return Reply::error(403, "refused");
                }
                let Some(cookie) = head.cookie(COOKIE).map(str::to_owned) else {
                    return refused();
                };
                let secure = self.secure_cookie(head);
                if route.path == "/auth/refresh" {
                    self.refresh(cookie, secure).await
                } else {
                    self.logout(cookie, secure).await
                }
            }
            _ => self.local(body, self.secure_cookie(head)).await,
        }
    }

    /// Whether the refresh cookie carries `Secure`. Always, except for a plain-http page of a
    /// loopback listener of an orchestrator with no sign-in provider (local mode; a configured
    /// provider means a deployment, which keeps `Secure`): Safari (WebKit) stores no `Secure` cookie from `http://127.0.0.1`
    /// (Chromium and Firefox exempt loopback), so every reload and new tab would lose sign-in.
    /// Plain http is judged by the proxy header and the page `Origin`; either saying https keeps it.
    fn secure_cookie(&self, head: &Head) -> bool {
        let https =
            |v: Option<&str>| v.is_some_and(|v| v.trim().to_ascii_lowercase().starts_with("https"));
        !(self.loopback && self.providers.is_empty())
            || https(head.header("x-forwarded-proto"))
            || https(head.header("origin"))
    }

    fn providers(&self) -> Reply {
        let rows: Vec<_> = self
            .providers
            .iter()
            .map(|p| serde_json::json!({ "id": p.id, "name": p.name }))
            .collect();
        Reply::json(200, serde_json::Value::Array(rows).to_string())
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&TokenIssuer, &dyn AuthStore, u64) -> T + Send + 'static,
    ) -> Option<T> {
        let (issuer, store, now) = (
            Arc::clone(&self.issuer),
            Arc::clone(&self.store),
            (self.clock)(),
        );
        tokio::task::spawn_blocking(move || work(&issuer, store.as_ref(), now))
            .await
            .ok()
    }

    async fn refresh(&self, cookie: String, secure: bool) -> Reply {
        let Some(result) = self
            .blocking(move |issuer, store, now| issuer.refresh(store, &cookie, now))
            .await
        else {
            return Reply::error(503, "unavailable");
        };
        match result {
            Ok(issued) => issued_reply(&issued, secure),
            Err(Refusal::Replay(user)) => {
                self.audit("refresh_replay", user.as_str(), "family revoked");
                cleared(refused(), secure)
            }
            Err(Refusal::Refused) => cleared(refused(), secure),
            Err(Refusal::Store(e)) => {
                tracing::warn!(error = %e, "refresh failed: the store is unavailable");
                Reply::error(503, "unavailable")
            }
        }
    }

    async fn logout(&self, cookie: String, secure: bool) -> Reply {
        let _ = self
            .blocking(move |issuer, store, now| issuer.logout(store, &cookie, now))
            .await;
        cleared(Reply::json(204, String::new()), secure)
    }

    async fn local(&self, body: &[u8], secure: bool) -> Reply {
        let Ok(request) = serde_json::from_slice::<LocalRequest>(body) else {
            return Reply::error(400, "malformed_request");
        };
        let Some(result) = self
            .blocking(move |issuer, store, now| {
                issuer.redeem_local_link(store, &request.token, now)
            })
            .await
        else {
            return Reply::error(503, "unavailable");
        };
        match result {
            Ok(issued) => {
                self.audit(
                    "local_link_redeem",
                    issued.user.as_str(),
                    "local access link",
                );
                issued_reply(&issued, secure)
            }
            Err(Refusal::Store(e)) => {
                tracing::warn!(error = %e, "local link redemption failed: the store is unavailable");
                Reply::error(503, "unavailable")
            }
            Err(_) => refused(),
        }
    }

    /// Append an audit entry; a failure is logged, never shown.
    fn audit(&self, action: &str, actor: &str, detail: &str) {
        let now = (self.clock)();
        match NewAuditEntry::new(now, actor, action, "auth", detail) {
            Ok(entry) => {
                if let Err(e) = self.audit.append(&entry) {
                    tracing::warn!(error = %e, action, "audit entry not written");
                }
            }
            Err(e) => tracing::warn!(error = %e, action, "audit entry refused"),
        }
    }
}

fn issued_reply(issued: &Issued, secure: bool) -> Reply {
    let body = serde_json::json!({
        "access_token": issued.access_token,
        "expires_in": issued.expires_in,
    })
    .to_string();
    Reply::json(200, body).with(http_min::set_cookie(
        COOKIE,
        issued.refresh_token.expose(),
        COOKIE_PATH,
        issued.refresh_max_age,
        secure,
    ))
}

fn cleared(reply: Reply, secure: bool) -> Reply {
    reply.with(http_min::set_cookie(COOKIE, "", COOKIE_PATH, 0, secure))
}

/// Whether `path` is one of this module's (`/auth/...`).
pub fn is_auth_path(path: &str) -> bool {
    path == "/auth" || path.starts_with("/auth/")
}

#[cfg(test)]
mod tests {
    use micold_core::orchestrator::signin::create_local_link;
    use micold_core::orchestrator::token::KeySet;
    use micold_core::orchestrator::{MemoryAuditStore, MemoryAuthStore, TenantId};

    use super::*;

    const ORIGIN: &str = "http://127.0.0.1:8731";

    struct Fixture {
        http: AuthHttp,
        store: Arc<MemoryAuthStore>,
        audit: Arc<MemoryAuditStore>,
    }

    fn fixture(loopback: bool) -> Fixture {
        let store = Arc::new(MemoryAuthStore::new(TenantId::default()));
        let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
        let issuer = Arc::new(TokenIssuer::new(KeySet::generate().unwrap().1, 900, 3600));
        let http = AuthHttp::new(
            issuer,
            Arc::clone(&store) as Arc<dyn AuthStore>,
            Arc::clone(&audit) as Arc<dyn AuditStore>,
            OriginAllowList::new([ORIGIN]).unwrap(),
            loopback,
            Arc::new(super::super::authn::unix_now),
        );
        Fixture { http, store, audit }
    }

    async fn call(fx: &Fixture, text: &str) -> String {
        let mut stream = text.as_bytes();
        fx.http.exchange(&mut stream).await.unwrap().render()
    }

    fn post(path: &str, headers: &str, body: &str) -> String {
        format!(
            "POST {path} HTTP/1.1\r\nHost: h\r\n{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    fn status(reply: &str) -> &str {
        reply.split(' ').nth(1).unwrap()
    }

    fn json(reply: &str) -> serde_json::Value {
        serde_json::from_str(reply.split("\r\n\r\n").nth(1).unwrap()).unwrap()
    }

    fn cookie_of(reply: &str) -> String {
        let line = reply
            .lines()
            .find(|l| l.starts_with("Set-Cookie:"))
            .unwrap();
        line["Set-Cookie: micold_refresh=".len()..]
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    }

    async fn sign_in(fx: &Fixture) -> String {
        let link = create_local_link(fx.store.as_ref(), super::super::authn::unix_now()).unwrap();
        call(
            fx,
            &post(
                "/auth/local",
                "",
                &format!("{{\"token\":\"{}\"}}", link.expose()),
            ),
        )
        .await
    }

    #[tokio::test]
    async fn the_local_link_signs_in_once_with_the_cookie_attributes_of_the_contract() {
        let fx = fixture(true);
        let link = create_local_link(fx.store.as_ref(), super::super::authn::unix_now()).unwrap();
        let body = format!("{{\"token\":\"{}\"}}", link.expose());
        let reply = call(
            &fx,
            &post("/auth/local", "X-Forwarded-Proto: https\r\n", &body),
        )
        .await;
        assert_eq!(status(&reply), "200");
        assert!(json(&reply)["access_token"]
            .as_str()
            .is_some_and(|t| t.matches('.').count() == 2));
        assert_eq!(json(&reply)["expires_in"], 900);
        assert!(reply.contains("HttpOnly; Secure; SameSite=Strict; Path=/auth; Max-Age=3600\r\n"));
        assert!(reply.contains("Cache-Control: no-store\r\n"));
        let again = call(&fx, &post("/auth/local", "", &body)).await;
        assert_eq!(
            (status(&again), json(&again)),
            ("401", serde_json::json!({"error":"refused"}))
        );
    }

    #[tokio::test]
    async fn the_cookie_drops_secure_only_for_plain_http_on_a_loopback_listener() {
        let attrs = |reply: &str| {
            reply
                .lines()
                .find(|l| l.starts_with("Set-Cookie:"))
                .unwrap()
                .to_owned()
        };
        let redeem = |fx: &Fixture, headers: &str| {
            let link =
                create_local_link(fx.store.as_ref(), super::super::authn::unix_now()).unwrap();
            let body = format!("{{\"token\":\"{}\"}}", link.expose());
            post("/auth/local", headers, &body)
        };
        let loop_fx = fixture(true);
        let plain = call(
            &loop_fx,
            &redeem(&loop_fx, "Origin: http://127.0.0.1:5173\r\n"),
        )
        .await;
        assert!(!attrs(&plain).contains("Secure"), "{}", attrs(&plain));
        assert!(attrs(&plain).contains("HttpOnly; SameSite=Strict; Path=/auth;"));
        // A TLS-terminating proxy or an https page keeps Secure, even on loopback.
        let proxied = call(&loop_fx, &redeem(&loop_fx, "X-Forwarded-Proto: https\r\n")).await;
        assert!(attrs(&proxied).contains("HttpOnly; Secure; SameSite=Strict"));
        let https = call(
            &loop_fx,
            &redeem(&loop_fx, "Origin: https://app.example\r\n"),
        )
        .await;
        assert!(attrs(&https).contains("HttpOnly; Secure; SameSite=Strict"));
        // Refresh and logout follow the same rule.
        let cookie = cookie_of(&plain);
        let headers = format!("Origin: {ORIGIN}\r\nCookie: micold_refresh={cookie}\r\n");
        let out = call(&loop_fx, &post("/auth/logout", &headers, "")).await;
        assert!(attrs(&out).contains("Max-Age=0") && !attrs(&out).contains("Secure"));
        // Plain-http refresh on loopback drops it.
        let fresh = cookie_of(&call(&loop_fx, &redeem(&loop_fx, "")).await);
        let headers = format!("Origin: {ORIGIN}\r\nCookie: micold_refresh={fresh}\r\n");
        let plain_refresh = call(&loop_fx, &post("/auth/refresh", &headers, "")).await;
        assert_eq!(status(&plain_refresh), "200");
        assert!(!attrs(&plain_refresh).contains("Secure"));
        // A TLS front end that forwards the scheme keeps Secure on refresh.
        let cookie = cookie_of(&plain_refresh);
        let proxied_headers = format!(
            "Origin: {ORIGIN}\r\nX-Forwarded-Proto: https\r\nCookie: micold_refresh={cookie}\r\n"
        );
        let proxied_refresh = call(&loop_fx, &post("/auth/refresh", &proxied_headers, "")).await;
        assert!(attrs(&proxied_refresh).contains("HttpOnly; Secure; SameSite=Strict"));
        // No Origin at all (plain http redeem) drops it as well.
        let bare = call(&loop_fx, &redeem(&loop_fx, "")).await;
        assert!(!attrs(&bare).contains("Secure"), "{}", attrs(&bare));
        // A non-loopback listener never drops it, whatever the request says.
        let open_fx = fixture(false);
        let refreshed = call(&open_fx, &post("/auth/refresh", &headers, "")).await;
        assert!(attrs(&refreshed).contains("HttpOnly; Secure; SameSite=Strict"));
        // Neither does a loopback orchestrator with a sign-in provider (a deployment).
        let mut deployed = fixture(true);
        deployed.http.providers.push(ProviderInfo {
            id: "p".into(),
            name: "P".into(),
        });
        let link = create_local_link(deployed.store.as_ref(), super::super::authn::unix_now());
        let body = format!("{{\"token\":\"{}\"}}", link.unwrap().expose());
        let signed = call(&deployed, &post("/auth/local", "", &body)).await;
        assert!(attrs(&signed).contains("HttpOnly; Secure; SameSite=Strict"));
    }

    #[tokio::test]
    async fn local_is_404_on_a_non_loopback_bind() {
        let fx = fixture(false);
        let reply = call(&fx, &post("/auth/local", "", "{\"token\":\"x\"}")).await;
        assert_eq!(status(&reply), "404");
    }

    #[tokio::test]
    async fn refresh_rotates_and_a_replay_revokes_the_family_and_is_audited() {
        let fx = fixture(true);
        let first = cookie_of(&sign_in(&fx).await);
        let headers =
            |cookie: &str| format!("Origin: {ORIGIN}\r\nCookie: micold_refresh={cookie}\r\n");
        let second = call(&fx, &post("/auth/refresh", &headers(&first), "")).await;
        assert_eq!(status(&second), "200");
        let rotated = cookie_of(&second);
        assert_ne!(rotated, first);
        let replay = call(&fx, &post("/auth/refresh", &headers(&first), "")).await;
        assert_eq!(status(&replay), "401");
        let after = call(&fx, &post("/auth/refresh", &headers(&rotated), "")).await;
        assert_eq!(status(&after), "401");
        let trail = fx.audit.recent(10, None).unwrap();
        assert!(trail.iter().any(|e| e.action == "refresh_replay"));
        assert!(trail.iter().all(|e| !e.detail.contains(&first)));
    }

    #[tokio::test]
    async fn refresh_and_logout_need_an_allowed_origin_and_a_cookie() {
        let fx = fixture(true);
        let cookie = cookie_of(&sign_in(&fx).await);
        let with = |origin: &str| format!("{origin}Cookie: micold_refresh={cookie}\r\n");
        for path in ["/auth/refresh", "/auth/logout"] {
            for headers in [
                with(""),
                with("Origin: http://evil.example\r\n"),
                with("Origin: null\r\n"),
            ] {
                assert_eq!(
                    status(&call(&fx, &post(path, &headers, "")).await),
                    "403",
                    "{path} {headers}"
                );
            }
            let none = format!("Origin: {ORIGIN}\r\n");
            assert_eq!(
                status(&call(&fx, &post(path, &none, "")).await),
                "401",
                "{path}"
            );
        }
        // Neither refused call spent the cookie.
        let good = format!("Origin: {ORIGIN}\r\nCookie: micold_refresh={cookie}\r\n");
        assert_eq!(
            status(&call(&fx, &post("/auth/refresh", &good, "")).await),
            "200"
        );
    }

    #[tokio::test]
    async fn logout_revokes_the_family_and_clears_the_cookie() {
        let fx = fixture(true);
        let cookie = cookie_of(&sign_in(&fx).await);
        let headers = format!("Origin: {ORIGIN}\r\nCookie: micold_refresh={cookie}\r\n");
        let out = call(&fx, &post("/auth/logout", &headers, "")).await;
        assert_eq!(status(&out), "204");
        assert!(out.contains("Max-Age=0"));
        assert_eq!(
            status(&call(&fx, &post("/auth/refresh", &headers, "")).await),
            "401"
        );
    }

    #[tokio::test]
    async fn cors_echoes_a_listed_origin_only_and_answers_the_preflight() {
        let fx = fixture(true);
        let listed = call(
            &fx,
            &format!("GET /auth/providers HTTP/1.1\r\nOrigin: {ORIGIN}\r\n\r\n"),
        )
        .await;
        assert!(listed.contains(&format!("Access-Control-Allow-Origin: {ORIGIN}\r\n")));
        assert!(listed.contains("Access-Control-Allow-Credentials: true\r\n"));
        assert!(listed.contains("Vary: Origin\r\n"));
        assert_eq!(json(&listed), serde_json::json!([]));
        let foreign = call(
            &fx,
            "GET /auth/providers HTTP/1.1\r\nOrigin: http://evil.example\r\n\r\n",
        )
        .await;
        assert!(!foreign.contains("Access-Control-Allow-Origin"));
        let preflight = call(
            &fx,
            &format!("OPTIONS /auth/refresh HTTP/1.1\r\nOrigin: {ORIGIN}\r\n\r\n"),
        )
        .await;
        assert_eq!(status(&preflight), "204");
        assert!(preflight.contains("Access-Control-Allow-Methods: GET, POST\r\n"));
        assert!(preflight.contains("Access-Control-Allow-Headers: Content-Type, Authorization\r\n"));
        assert!(preflight.contains("Access-Control-Max-Age: 600\r\n"));
        let refused_preflight = call(
            &fx,
            "OPTIONS /auth/refresh HTTP/1.1\r\nOrigin: http://evil.example\r\n\r\n",
        )
        .await;
        assert!(!refused_preflight.contains("Access-Control-"));
    }

    /// SC-001: every route of the table answers a caller with no credential with a refusal, and
    /// nothing of the table's other routes is served.
    #[tokio::test]
    async fn every_route_that_needs_a_credential_refuses_a_caller_without_one() {
        let fx = fixture(true);
        let mut checked = 0;
        for route in ROUTES.iter().filter(|r| r.needs != Needs::Nothing) {
            let reply = call(
                &fx,
                &post(
                    route.path,
                    &format!("Origin: {ORIGIN}\r\n"),
                    "{\"token\":\"nope\"}",
                ),
            )
            .await;
            assert_eq!(status(&reply), "401", "{} {}", route.method, route.path);
            assert_eq!(json(&reply), serde_json::json!({"error":"refused"}));
            checked += 1;
        }
        assert_eq!(checked, 3);
        let unknown = call(&fx, "GET /auth/anything HTTP/1.1\r\n\r\n").await;
        assert_eq!(status(&unknown), "404");
        let wrong_method = call(&fx, "GET /auth/refresh HTTP/1.1\r\n\r\n").await;
        assert_eq!(status(&wrong_method), "404");
    }

    #[tokio::test]
    async fn the_parser_limits_hold() {
        let fx = fixture(true);
        let huge = post("/auth/local", "", &"x".repeat(MAX_BODY + 1));
        assert_eq!(status(&call(&fx, &huge).await), "413");
        let long = format!(
            "GET /auth/providers HTTP/1.1\r\nX: {}",
            "a".repeat(http_min::MAX_HEAD + 5)
        );
        assert_eq!(status(&call(&fx, &long).await), "400");
        assert_eq!(
            status(&call(&fx, &post("/auth/local", "", "not json")).await),
            "400"
        );
    }
}
