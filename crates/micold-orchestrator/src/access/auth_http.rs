//! `/auth/*` (#1733, `contracts/auth-http.md`): hand-written HTTP/1.1 on the client API listener,
//! no web framework. M1 serves the provider list, the refresh cookie (rotation, replay, logout)
//! and the redemption of the one-time local access link; M2 adds provider sign-in (`/auth/start`,
//! `/auth/callback`, `/auth/token`: the client's PKCE toward the orchestrator, the orchestrator's
//! own toward the provider, a one-time 60 s `auth_code` in between) and rate limiting (FR-017).
//! Every refusal is the same
//! `{"error":"refused"}` whatever the cause (FR-009); a response carries `Cache-Control:
//! no-store`, and a listed `Origin` gets the CORS headers of the contract (never `*`).

use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use micold_core::access::audit::{AuditStore, NewAuditEntry};
use micold_core::access::auth::{AuthStore, Identity, Provider, TokenHash, UserId};
use micold_core::access::flow::{
    pkce_matches, Completed, Pending, Purpose, SignInFlow, AUTH_CODE_TTL_SECS,
};
use micold_core::access::signin::{
    decide, random_token, Issued, Outcome, ProviderIdentity, Refusal, TokenIssuer,
};
use micold_core::access::users::{self, LinkError};
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_core::platform::limits::KeyedLimiter;
use micold_core::platform::metrics::{Metrics, RefusalKind};
use micold_core::platform::ratelimit::RateLimiter;
use serde::Deserialize;
use tokio::net::TcpStream;

use super::idp::IdpClient;
use crate::platform::http_min::{self, Head, Reply};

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
    /// The one-time `auth_code` of a finished sign-in and its PKCE verifier.
    AuthCode,
    /// The caller's access token as `Authorization: Bearer` (a signed-in user linking an identity).
    Bearer,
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
    // Opens a sign-in: needs nothing, its redirect URI must be on the allow-list.
    Route {
        method: "POST",
        path: "/auth/start",
        needs: Needs::Nothing,
    },
    // The provider's redirect: the unguessable single-use `state` is the credential; a refusal
    // is a page, never a redirect to an unchecked URI.
    Route {
        method: "GET",
        path: "/auth/callback",
        needs: Needs::Nothing,
    },
    Route {
        method: "POST",
        path: "/auth/token",
        needs: Needs::AuthCode,
    },
    // A signed-in user starts linking a further identity (FR-018, purpose `link`).
    Route {
        method: "POST",
        path: "/auth/link/start",
        needs: Needs::Bearer,
    },
];

/// The provider sign-in part of the service (#1733 M2).
pub struct SignIn {
    /// The configured providers' clients.
    pub providers: Vec<Arc<IdpClient>>,
    /// The client URLs a sign-in may return to, matched exactly (FR-005).
    pub redirect_uris: Vec<String>,
    /// How long an unfinished sign-in may take, seconds.
    pub flow_ttl: u64,
    /// Attempts per key per minute (FR-017).
    pub rate_limit_per_minute: u32,
    /// Peers whose `X-Forwarded-For` is believed.
    pub trusted_proxies: Vec<IpAddr>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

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
    /// Test builds only: plain http on a loopback listener drops `Secure` even with a provider.
    plain_loopback_cookie: bool,
    providers: Vec<ProviderInfo>,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    idps: Vec<Arc<IdpClient>>,
    redirect_uris: Vec<String>,
    flow_ttl: u64,
    trusted_proxies: Vec<IpAddr>,
    flows: Mutex<Pending<SignInFlow>>,
    codes: Mutex<Pending<Completed>>,
    limiter: Mutex<Box<dyn KeyedLimiter<String> + Send>>,
    started: std::time::Instant,
    /// Counts each sign-in the limiter refuses (#1742, FR-009).
    metrics: Arc<Metrics>,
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

#[derive(Deserialize)]
struct StartRequest {
    provider: String,
    redirect_uri: String,
    code_challenge: String,
    invite: Option<String>,
}

#[derive(Deserialize)]
struct TokenRequest {
    auth_code: String,
    code_verifier: String,
}

fn refused() -> Reply {
    Reply::error(401, "refused")
}

/// The address a request counts against for rate limiting (research R3): the peer, or, when the
/// peer is one of `trusted_proxies`, the last address the last `X-Forwarded-For` line names
/// (`last_forwarded_for`): the value the proxy itself added, whether it appended to the client's
/// line or sent a line of its own. Shared by sign-in and the `/api/ws` upgrade.
pub fn forwarded_address(
    trusted_proxies: &[IpAddr],
    peer: IpAddr,
    last_forwarded_for: Option<&str>,
) -> IpAddr {
    if !trusted_proxies.contains(&peer) {
        return peer;
    }
    last_forwarded_for
        .and_then(|list| list.rsplit(',').next())
        .and_then(|last| last.trim().parse().ok())
        .unwrap_or(peer)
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
            plain_loopback_cookie: false,
            providers: Vec::new(),
            clock,
            idps: Vec::new(),
            redirect_uris: Vec::new(),
            flow_ttl: micold_core::access::flow::FLOW_TTL_SECS,
            trusted_proxies: Vec::new(),
            flows: Mutex::default(),
            codes: Mutex::default(),
            limiter: Mutex::new(Box::new(RateLimiter::new(10, Duration::from_secs(60)))),
            started: std::time::Instant::now(),
            metrics: Arc::default(),
        }
    }

    /// Count the sign-ins the limiter refuses in `metrics` (#1742, FR-009).
    #[must_use]
    pub fn with_metrics(mut self, metrics: Arc<Metrics>) -> Self {
        self.metrics = metrics;
        self
    }

    /// For the web e2e stack, a provider-configured orchestrator on loopback over plain http: the
    /// refresh cookie drops `Secure` as in local mode, because Playwright's WebKit keeps no
    /// `Secure` cookie from `http://127.0.0.1`. Called only by `auth-test-control` builds, never
    /// the release image.
    #[cfg(feature = "auth-test-control")]
    pub fn with_plain_loopback_cookie(mut self) -> Self {
        self.plain_loopback_cookie = true;
        self
    }

    /// With provider sign-in (#1733 M2): the providers listed, `/auth/start` and the rest served,
    /// and `/auth/*` sign-in rate limited.
    pub fn with_sign_in(mut self, sign_in: SignIn) -> Self {
        self.providers = sign_in
            .providers
            .iter()
            .map(|idp| ProviderInfo {
                id: idp.provider().as_str().to_owned(),
                name: match idp.provider() {
                    Provider::GitHub => "GitHub",
                    Provider::Google => "Google",
                }
                .to_owned(),
            })
            .collect();
        self.idps = sign_in.providers;
        self.redirect_uris = sign_in.redirect_uris;
        self.flow_ttl = sign_in.flow_ttl;
        self.trusted_proxies = sign_in.trusted_proxies;
        self.limiter = Mutex::new(Box::new(RateLimiter::new(
            sign_in.rate_limit_per_minute.max(1) as usize,
            Duration::from_secs(60),
        )));
        self
    }

    /// Serve one connection: read the request, answer it, close.
    pub async fn serve(self: Arc<Self>, mut stream: TcpStream) {
        let peer = stream
            .peer_addr()
            .map_or(IpAddr::from([0, 0, 0, 0]), |addr| addr.ip());
        let exchange = self.exchange(&mut stream, peer);
        let reply = match tokio::time::timeout(IO_TIMEOUT, exchange).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) | Err(_) => Reply::error(408, "request_timeout"),
        };
        let _ = http_min::write_reply(&mut stream, &reply).await;
    }

    async fn exchange<S>(&self, stream: &mut S, peer: IpAddr) -> std::io::Result<Reply>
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
        let reply = self.route(stream, &head, peer).await?;
        Ok(match allowed_origin {
            Some(origin) => reply
                .with(format!("Access-Control-Allow-Origin: {origin}"))
                .with("Access-Control-Allow-Credentials: true")
                .with("Vary: Origin"),
            None => reply,
        })
    }

    async fn route<S>(&self, stream: &mut S, head: &Head, peer: IpAddr) -> std::io::Result<Reply>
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
        Ok(self.handle(route, head, &body, peer).await)
    }

    async fn handle(&self, route: &Route, head: &Head, body: &[u8], peer: IpAddr) -> Reply {
        if matches!(
            route.path,
            "/auth/start" | "/auth/callback" | "/auth/token" | "/auth/link/start"
        ) {
            // One window per route and client address, so one sign-in costs one attempt each.
            let key = format!("{}:{}", route.path, self.client_address(head, peer));
            if let Some(limited) = self.limited(&key) {
                return limited;
            }
        }
        match route.path {
            "/auth/providers" => self.providers(),
            "/auth/start" => self.start(body, Purpose::SignIn, None).await,
            "/auth/link/start" => self.link_start(head, body).await,
            "/auth/callback" => self.callback(head).await,
            "/auth/token" => self.token(body, self.secure_cookie(head)).await,
            "/auth/refresh" | "/auth/logout" => {
                let origin_ok = head
                    .header("origin")
                    .is_some_and(|origin| self.allow.allows(Some(origin), false));
                if !origin_ok {
                    tracing::warn!(
                        origin = head.header("origin").unwrap_or("<none>"),
                        path = route.path,
                        "auth call refused: the page's Origin is not on the allow-list"
                    );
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
    /// provider means a deployment, which keeps `Secure`, but for the e2e hook's builds): Safari (WebKit) stores no `Secure` cookie from `http://127.0.0.1`
    /// (Chromium and Firefox exempt loopback), so every reload and new tab would lose sign-in.
    /// Plain http is judged by the proxy header and the page `Origin`; either saying https keeps it.
    fn secure_cookie(&self, head: &Head) -> bool {
        let https =
            |v: Option<&str>| v.is_some_and(|v| v.trim().to_ascii_lowercase().starts_with("https"));
        !(self.loopback && (self.providers.is_empty() || self.plain_loopback_cookie))
            || https(head.header("x-forwarded-proto"))
            || https(head.header("origin"))
    }

    /// The client's address for rate limiting, see [`forwarded_address`].
    fn client_address(&self, head: &Head, peer: IpAddr) -> IpAddr {
        forwarded_address(
            &self.trusted_proxies,
            peer,
            head.last_header("x-forwarded-for"),
        )
    }

    /// Count an attempt of `key`; the 429 reply when the key used its window (FR-017). Each
    /// refusal is counted as `sign_in_rate` (#1742, FR-009).
    fn limited(&self, key: &str) -> Option<Reply> {
        let now_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let refused = lock(&self.limiter).hit(&key.to_owned(), now_ms).err()?;
        self.metrics.refused(RefusalKind::SignInRate);
        let secs =
            refused.retry_after.as_secs() + u64::from(refused.retry_after.subsec_nanos() > 0);
        Some(Reply::error(429, "rate_limited").with(format!("Retry-After: {}", secs.max(1))))
    }

    /// `POST /auth/start`: check the redirect URI before anything else, keep the flow, answer
    /// the provider URL the client sends the browser to.
    async fn start(&self, body: &[u8], purpose: Purpose, link_user: Option<UserId>) -> Reply {
        let Ok(request) = serde_json::from_slice::<StartRequest>(body) else {
            return Reply::error(400, "malformed_request");
        };
        if !self
            .redirect_uris
            .iter()
            .any(|uri| uri == &request.redirect_uri)
        {
            return Reply::error(400, "redirect_uri");
        }
        let Some(idp) = self
            .idps
            .iter()
            .find(|idp| idp.provider().as_str() == request.provider)
            .cloned()
        else {
            return Reply::error(400, "provider");
        };
        let challenge_ok = request.code_challenge.len() == 43
            && request
                .code_challenge
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !challenge_ok {
            return Reply::error(400, "code_challenge");
        }
        let (Ok(state), Ok(nonce), Ok(verifier)) = (random_token(), random_token(), random_token())
        else {
            return Reply::error(503, "unavailable");
        };
        let authorize = {
            let (idp, state, nonce, verifier) = (
                Arc::clone(&idp),
                state.expose().clone(),
                nonce.expose().clone(),
                verifier.expose().clone(),
            );
            tokio::task::spawn_blocking(move || idp.authorize_url(&state, &nonce, &verifier)).await
        };
        let url = match authorize {
            Ok(Ok(url)) => url,
            Ok(Err(e)) => {
                tracing::warn!(provider = %request.provider, error = %e, "sign-in start: the provider is unavailable");
                return Reply::error(502, "provider_unavailable");
            }
            Err(_) => return Reply::error(503, "unavailable"),
        };
        let flow = SignInFlow {
            provider: idp.provider(),
            redirect_uri: request.redirect_uri,
            code_challenge: request.code_challenge,
            presented: request
                .invite
                .filter(|text| !text.trim().is_empty())
                .map(|text| TokenHash::hash_of(text.trim())),
            purpose,
            link_user,
            nonce,
            provider_verifier: verifier,
        };
        let now = (self.clock)();
        if !lock(&self.flows).insert(state.expose(), flow, now, now + self.flow_ttl) {
            return Reply::error(503, "busy");
        }
        Reply::json(200, serde_json::json!({ "authorize_url": url }).to_string())
    }

    /// `POST /auth/link/start`: the signed-in user (`Authorization: Bearer`, an access token of an
    /// active user) starts a flow that links the identity the provider returns to their own user
    /// (FR-018). Anything but a valid token is the one refusal.
    async fn link_start(&self, head: &Head, body: &[u8]) -> Reply {
        let token = head
            .header("authorization")
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim);
        let Some(user) = token.and_then(|token| {
            let claims = self.issuer.verify(token, (self.clock)()).ok()?;
            UserId::new(&claims.sub).ok()
        }) else {
            return refused();
        };
        let store = Arc::clone(&self.store);
        let id = user.clone();
        let active = tokio::task::spawn_blocking(move || store.user(&id)).await;
        match active {
            Ok(Ok(Some(found))) if found.removed_at.is_none() => {}
            _ => return refused(),
        }
        self.start(body, Purpose::Link, Some(user)).await
    }

    /// `GET /auth/callback`: take the flow by its state once, exchange the code at the provider,
    /// decide, and send the browser back to the client with a one-time `auth_code` or an error.
    async fn callback(&self, head: &Head) -> Reply {
        let query = head.query().to_owned();
        let param = |name| http_min::query_param(&query, name);
        let now = (self.clock)();
        let flow = param("state").and_then(|state| lock(&self.flows).take(&state, now));
        let Some(flow) = flow else {
            // Unknown, used or expired: a page, no redirect to anything unchecked.
            return Reply::error(400, "refused");
        };
        let back = |outcome: &str| redirect(&flow.redirect_uri, outcome);
        if param("error").is_some() {
            return back("error=cancelled");
        }
        let Some(code) = param("code") else {
            return back("error=failed");
        };
        let Some(idp) = self
            .idps
            .iter()
            .find(|i| i.provider() == flow.provider)
            .cloned()
        else {
            return back("error=failed");
        };
        let identity = {
            let (verifier, nonce) = (
                flow.provider_verifier.expose().clone(),
                flow.nonce.expose().clone(),
            );
            tokio::task::spawn_blocking(move || idp.identity(&code, &verifier, &nonce, now)).await
        };
        let identity = match identity {
            Ok(Ok(identity)) => identity,
            Ok(Err(e)) => {
                tracing::warn!(provider = flow.provider.as_str(), error = %e, "sign-in failed at the provider; nothing stored");
                return back("error=failed");
            }
            Err(_) => return back("error=failed"),
        };
        let account = format!(
            "account:{}:{}",
            identity.provider.as_str(),
            identity.subject
        );
        if self.limited(&account).is_some() {
            // The browser is mid-redirect: send it back to the client page, which says so.
            return back("error=rate_limited");
        }
        if let (Purpose::Link, Some(user)) = (flow.purpose, flow.link_user.clone()) {
            return self.finish_link(identity, user, now, &back).await;
        }
        let (store, audit, presented) = (
            Arc::clone(&self.store),
            Arc::clone(&self.audit),
            flow.presented.clone(),
        );
        let decided = tokio::task::spawn_blocking(move || {
            decide(
                store.as_ref(),
                audit.as_ref(),
                &identity,
                presented.as_ref(),
                now,
            )
        })
        .await;
        let user = match decided {
            Ok(Ok(Outcome::Refused(_))) => return back("error=refused"),
            Ok(Ok(outcome)) => match outcome.user() {
                Some(user) => user.clone(),
                None => return back("error=refused"),
            },
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "sign-in failed: the store is unavailable");
                return back("error=failed");
            }
            Err(_) => return back("error=failed"),
        };
        let Ok(auth_code) = random_token() else {
            return back("error=failed");
        };
        let done = Completed {
            user,
            code_challenge: flow.code_challenge.clone(),
        };
        if !lock(&self.codes).insert(auth_code.expose(), done, now, now + AUTH_CODE_TTL_SECS) {
            return back("error=failed");
        }
        back(&format!("auth_code={}", auth_code.expose()))
    }

    /// The end of a link flow: bind the identity to `user` unless another user owns it, and send
    /// the browser back with `linked=1` or `error=...`. No tokens are issued.
    async fn finish_link(
        &self,
        identity: ProviderIdentity,
        user: UserId,
        now: u64,
        back: &impl Fn(&str) -> Reply,
    ) -> Reply {
        let (store, audit) = (Arc::clone(&self.store), Arc::clone(&self.audit));
        let bound = Identity {
            provider: identity.provider,
            subject: identity.subject,
            user,
            email: identity.email,
            email_verified: identity.email_verified,
        };
        let done = tokio::task::spawn_blocking(move || {
            users::link(store.as_ref(), audit.as_ref(), &bound, now)
        })
        .await;
        match done {
            Ok(Ok(())) => back("linked=1"),
            Ok(Err(LinkError::OwnedByAnother)) => back("error=owned_by_another"),
            Ok(Err(LinkError::UnknownUser)) => back("error=refused"),
            Ok(Err(LinkError::Store(e))) => {
                tracing::warn!(error = %e, "linking an identity failed: the store is unavailable");
                back("error=failed")
            }
            Err(_) => back("error=failed"),
        }
    }

    /// `POST /auth/token`: the one-time `auth_code` and the verifier of the flow's challenge give
    /// the tokens; anything else is the one refusal.
    async fn token(&self, body: &[u8], secure: bool) -> Reply {
        let Ok(request) = serde_json::from_slice::<TokenRequest>(body) else {
            return refused();
        };
        let now = (self.clock)();
        let Some(done) = lock(&self.codes).take(&request.auth_code, now) else {
            return refused();
        };
        if !pkce_matches(&request.code_verifier, &done.code_challenge) {
            return refused();
        }
        let user = done.user;
        match self
            .blocking(move |issuer, store, now| issuer.sign_in(store, &user, now))
            .await
        {
            Some(Ok(issued)) => issued_reply(&issued, secure),
            Some(Err(e)) => {
                tracing::warn!(error = %e, "token issue failed: the store is unavailable");
                Reply::error(503, "unavailable")
            }
            None => Reply::error(503, "unavailable"),
        }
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
                self.audit("refresh_replay", user.as_str(), "family revoked")
                    .await;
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
                )
                .await;
                issued_reply(&issued, secure)
            }
            Err(Refusal::Store(e)) => {
                tracing::warn!(error = %e, "local link redemption failed: the store is unavailable");
                Reply::error(503, "unavailable")
            }
            Err(_) => {
                // Logged so an operator sees why a local sign-in failed (#2270); the token is not.
                tracing::warn!(
                    "local access link refused: unknown, already used or expired; \
                     make a new one with `mise run local-stack-link`"
                );
                refused()
            }
        }
    }

    /// Append an audit entry; a failure is logged, never shown. The store blocks (Postgres), so
    /// the append runs on the blocking pool: from async code it would refuse (#1733).
    async fn audit(&self, action: &'static str, actor: &str, detail: &str) {
        let now = (self.clock)();
        match NewAuditEntry::new(now, actor, action, "auth", detail) {
            Ok(entry) => {
                let audit = Arc::clone(&self.audit);
                match tokio::task::spawn_blocking(move || audit.append(&entry)).await {
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) => tracing::warn!(error = %e, action, "audit entry not written"),
                    Err(e) => tracing::warn!(error = %e, action, "audit entry not written"),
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

/// A 302 to the client's checked `redirect_uri` with `query` added.
fn redirect(uri: &str, query: &str) -> Reply {
    let join = if uri.contains('?') { '&' } else { '?' };
    Reply::json(302, String::new()).with(format!("Location: {uri}{join}{query}"))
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
    use micold_core::access::audit::{AuditEntry, MemoryAuditStore};
    use micold_core::access::auth::MemoryAuthStore;
    use micold_core::access::signin::create_local_link;
    use micold_core::access::token::KeySet;
    use micold_core::fleet::record::TenantId;
    use micold_core::fleet::store::StoreError;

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
        fx.http
            .exchange(&mut stream, IpAddr::from([127, 0, 0, 1]))
            .await
            .unwrap()
            .render()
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

    #[cfg(feature = "auth-test-control")]
    #[tokio::test]
    async fn the_test_hook_build_drops_secure_on_plain_loopback_even_with_a_provider() {
        let mut fx = fixture(true);
        fx.http.providers.push(ProviderInfo {
            id: "github".to_owned(),
            name: "GitHub".to_owned(),
        });
        let issue = |fx: &Fixture, headers: &str| {
            let link =
                create_local_link(fx.store.as_ref(), super::super::authn::unix_now()).unwrap();
            post(
                "/auth/local",
                headers,
                &format!("{{\"token\":\"{}\"}}", link.expose()),
            )
        };
        let plain = "Origin: http://127.0.0.1:5173\r\n";
        let cookie = |reply: &str| {
            reply
                .lines()
                .find(|l| l.starts_with("Set-Cookie:"))
                .unwrap()
                .to_owned()
        };
        // A provider keeps Secure by default.
        let reply = call(&fx, &issue(&fx, plain)).await;
        assert!(cookie(&reply).contains("Secure"), "{}", cookie(&reply));
        fx.http = fx.http.with_plain_loopback_cookie();
        let reply = call(&fx, &issue(&fx, plain)).await;
        assert!(!cookie(&reply).contains("Secure"), "{}", cookie(&reply));
        // An https page still gets Secure.
        let reply = call(&fx, &issue(&fx, "Origin: https://app.example\r\n")).await;
        assert!(cookie(&reply).contains("Secure"), "{}", cookie(&reply));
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
    async fn the_rate_limit_key_is_what_the_trusted_proxy_added_last() {
        let mut fx = fixture(true);
        fx.http.trusted_proxies = vec![IpAddr::from([127, 0, 0, 1])];
        let head = |text: &str| {
            let text = text.to_owned();
            async move {
                http_min::read_head(&mut text.as_bytes())
                    .await
                    .unwrap()
                    .unwrap()
            }
        };
        let proxy = IpAddr::from([127, 0, 0, 1]);
        // The client's own line first, the proxy's line after it: the proxy's counts.
        let two =
            head("GET / HTTP/1.1\r\nX-Forwarded-For: 9.9.9.9\r\nX-Forwarded-For: 10.0.0.1\r\n\r\n")
                .await;
        assert_eq!(
            fx.http.client_address(&two, proxy),
            IpAddr::from([10, 0, 0, 1])
        );
        let appended = head("GET / HTTP/1.1\r\nX-Forwarded-For: 9.9.9.9, 10.0.0.2\r\n\r\n").await;
        assert_eq!(
            fx.http.client_address(&appended, proxy),
            IpAddr::from([10, 0, 0, 2])
        );
        // An untrusted peer's header is ignored.
        let stranger = IpAddr::from([192, 0, 2, 1]);
        assert_eq!(fx.http.client_address(&appended, stranger), stranger);
    }

    /// An audit store that, like the Postgres one (`StoreHandle::block_on`), cannot run from inside
    /// an async task (#1733, #2126 M9 follow-up).
    struct SyncOnlyAudit(MemoryAuditStore);

    impl AuditStore for SyncOnlyAudit {
        fn append(&self, entry: &NewAuditEntry) -> Result<AuditEntry, StoreError> {
            let blocked = std::panic::catch_unwind(|| {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .unwrap();
                rt.block_on(async {});
            });
            if blocked.is_err() {
                return Err(StoreError::Unavailable {
                    target: "<test>".to_owned(),
                    reason: "runtime within runtime".to_owned(),
                });
            }
            self.0.append(entry)
        }
        fn recent(&self, limit: u32, before: Option<i64>) -> Result<Vec<AuditEntry>, StoreError> {
            self.0.recent(limit, before)
        }
        fn by_actor(&self, actor: &str, limit: u32) -> Result<Vec<AuditEntry>, StoreError> {
            self.0.by_actor(actor, limit)
        }
    }

    #[tokio::test]
    async fn a_redeemed_local_link_is_audited_by_a_store_that_blocks() {
        let fx = fixture(true);
        let audit = Arc::new(SyncOnlyAudit(MemoryAuditStore::new(TenantId::default())));
        let http = AuthHttp::new(
            Arc::new(TokenIssuer::new(KeySet::generate().unwrap().1, 900, 3600)),
            Arc::clone(&fx.store) as Arc<dyn AuthStore>,
            Arc::clone(&audit) as Arc<dyn AuditStore>,
            OriginAllowList::new([ORIGIN]).unwrap(),
            true,
            Arc::new(super::super::authn::unix_now),
        );
        let fx = Fixture {
            http,
            store: fx.store,
            audit: fx.audit,
        };
        assert_eq!(status(&sign_in(&fx).await), "200");
        let rows = audit.recent(10, None).unwrap();
        assert!(
            rows.iter().any(|r| r.action == "local_link_redeem"),
            "{rows:?}"
        );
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
        assert_eq!(checked, 5);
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

    /// A log writer the test reads back.
    #[derive(Clone, Default)]
    struct Logs(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Logs {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_refused_local_link_and_a_refused_origin_are_logged_without_the_token() {
        // #2270: the operator saw "refused" in the page and nothing in the orchestrator's log.
        let logs = Logs::default();
        let writer = logs.clone();
        let _guard = tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_writer(move || writer.clone())
                .with_ansi(false)
                .finish(),
        );
        let fx = fixture(true);
        let refused = call(
            &fx,
            &post("/auth/local", "", "{\"token\":\"no-such-link\"}"),
        )
        .await;
        assert_eq!(status(&refused), "401");
        let foreign = call(
            &fx,
            &post("/auth/refresh", "Origin: http://evil.example\r\n", ""),
        )
        .await;
        assert_eq!(status(&foreign), "403");
        let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
        assert!(text.contains("local access link refused"), "{text}");
        assert!(text.contains("mise run local-stack-link"), "{text}");
        assert!(!text.contains("no-such-link"), "{text}");
        assert!(text.contains("not on the allow-list"), "{text}");
        assert!(text.contains("http://evil.example"), "{text}");
    }
}
