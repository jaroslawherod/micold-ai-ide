//! #1733 M2 (T019, in process): provider sign-in end to end against the fake identity provider of
//! the e2e crate, on a real listener in the test process. The kind suite `auth` (`signin.rs`) runs
//! the same browser steps against a cluster; this one runs in `cargo test`, so CI sees a regression
//! of the sign-in path without kind. Before M2 every case fails: `/auth/start` is a 404.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use micold_core::access::audit::{AuditStore, MemoryAuditStore};
use micold_core::access::auth::{AuthStore, MemoryAuthStore, Provider, Role, TokenHash, UserId};
use micold_core::access::signin::{arm_bootstrap, create_invite, Armed, TokenIssuer};
use micold_core::access::token::KeySet;
use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_core::platform::metrics::Metrics;
use micold_e2e::access::fake_idp::FakeIdp;
use micold_e2e::access::signin::{Browser, Landed};
use micold_orchestrator::access::auth_http::{AuthHttp, SignIn};
use micold_orchestrator::access::authn::{unix_now, TokenAuthenticator};
use micold_orchestrator::access::idp::IdpClient;
use micold_orchestrator::platform::config::ProviderSettings;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::json;

use crate::ws_support::{fast, Api, Ws, ALLOWED};

const REDIRECT: &str = "http://127.0.0.1:8731/signin/complete";
const GITHUB_SECRET: &str = "github-client-secret-for-the-test";
const GOOGLE_SECRET: &str = "google-client-secret-for-the-test";

pub(crate) struct Rig {
    pub(crate) api: Api,
    fake: FakeIdp,
    idp: SocketAddr,
    store: Arc<MemoryAuthStore>,
    audit: Arc<MemoryAuditStore>,
    _dir: tempfile::TempDir,
}

fn secret_file(dir: &std::path::Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("{text}\n")).unwrap();
    path
}

async fn rig(rate_limit_per_minute: u32) -> Rig {
    rig_with(rate_limit_per_minute, Arc::default()).await
}

/// [`rig`], counting refused sign-ins in `metrics` (#1742).
pub(crate) async fn rig_with(rate_limit_per_minute: u32, metrics: Arc<Metrics>) -> Rig {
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
        issuer,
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
        rate_limit_per_minute,
        trusted_proxies: vec![std::net::IpAddr::from([127, 0, 0, 1])],
    })
    .with_metrics(Arc::clone(&metrics));
    let api = Api::start_with(ApiOptions {
        authenticator: Some(authenticator as _),
        auth_http: Some(Arc::new(http)),
        auth_timeout: Duration::from_millis(500),
        metrics,
        ..fast()
    })
    .await;
    Rig {
        api,
        fake,
        idp,
        store,
        audit,
        _dir: dir,
    }
}

impl Rig {
    pub(crate) fn browser(&self, client: &str) -> Browser {
        Browser {
            api: self.api.addr,
            idp: self.idp,
            origin: ALLOWED.to_owned(),
            redirect_uri: REDIRECT.to_owned(),
            forwarded_for: Some(client.to_owned()),
        }
    }

    fn invite(&self, role: Role, email: Option<&str>) -> String {
        let by = UserId::new("owner").unwrap();
        create_invite(
            self.store.as_ref(),
            &by,
            role,
            email.map(str::to_owned),
            3600,
            unix_now(),
        )
        .unwrap()
        .expose()
        .clone()
    }

    fn users(&self) -> usize {
        self.store.users().unwrap().len()
    }

    fn refusals(&self) -> usize {
        self.audit
            .recent(1000, None)
            .unwrap()
            .iter()
            .filter(|e| e.action == "signin_refused")
            .count()
    }
}

/// Run blocking browser steps off the runtime.
pub(crate) async fn off<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work).await.unwrap()
}

fn signed(landed: Landed) -> micold_e2e::fleet::cluster::SignedIn {
    match landed {
        Landed::Signed(signed) => signed,
        other => panic!("expected a sign-in, got {other:?}"),
    }
}

fn error_of(landed: Landed) -> String {
    match landed {
        Landed::Error(error) => error,
        other => panic!("expected an error redirect, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invited_github_identity_signs_in_and_its_token_opens_a_socket() {
    let rig = rig(1000).await;
    let invite = rig.invite(Role::Operator, None);
    let invite_text = invite.clone();
    let browser = rig.browser("10.0.1.1");
    let landed =
        off(move || browser.sign_in("github", Some(&invite), &[("id", "4242"), ("login", "ann")]))
            .await;
    let signed = signed(landed);
    let user = rig
        .store
        .user_by_identity(Provider::GitHub, "4242")
        .unwrap()
        .expect("the identity is linked");
    assert_eq!(user.role, Role::Operator);
    let mut ws = Ws::connect_with_token(rig.api.addr, Some(ALLOWED), &signed.access_token)
        .await
        .unwrap();
    assert_eq!(
        ws.ask(json!({"id": 1, "type": "ping"})).await["type"],
        "pong"
    );
    // The orchestrator sent the client secret from its file to the token endpoint.
    let sent: Vec<_> = rig
        .fake
        .requests()
        .into_iter()
        .filter_map(|r| r["client_secret"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(sent, vec![GITHUB_SECRET.to_owned()]);
    // Signing in again needs no invite.
    let browser = rig.browser("10.0.1.1");
    let again = off(move || browser.sign_in("github", None, &[("id", "4242")])).await;
    assert!(matches!(again, Landed::Signed(_)));
    assert_eq!(rig.users(), 1);
    // Both sign-ins are audited, under the user, and no entry holds the invite token (FR-021).
    let trail = rig.audit.recent(100, None).unwrap();
    let signins: Vec<_> = trail.iter().filter(|e| e.action == "signin").collect();
    assert_eq!(signins.len(), 2);
    assert!(signins.iter().all(|e| e.actor == user.id.as_str()));
    assert!(trail
        .iter()
        .all(|e| !e.detail.contains(&invite_text) && !e.target.contains(&invite_text)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_google_invite_for_an_email_needs_it_verified_and_equal() {
    let rig = rig(1000).await;
    let invite = rig.invite(Role::Viewer, Some("Ann@Example.test"));
    for (who, email, verified) in [
        ("g-1", "ann@example.test", "false"),
        ("g-2", "bob@example.test", "true"),
    ] {
        let (browser, invite) = (rig.browser("10.0.2.1"), invite.clone());
        let landed = off(move || {
            browser.sign_in(
                "google",
                Some(&invite),
                &[("sub", who), ("email", email), ("email_verified", verified)],
            )
        })
        .await;
        assert_eq!(error_of(landed), "refused");
    }
    assert_eq!(rig.users(), 0);
    let invite_row = rig
        .store
        .invite_by_hash(&TokenHash::hash_of(&invite))
        .unwrap()
        .unwrap();
    assert!(
        invite_row.redeemed_at.is_none(),
        "the refusals spent nothing"
    );
    let browser = rig.browser("10.0.2.1");
    let landed = off(move || {
        browser.sign_in(
            "google",
            Some(&invite),
            &[
                ("sub", "g-3"),
                ("email", "ann@example.test"),
                ("email_verified", "true"),
            ],
        )
    })
    .await;
    signed(landed);
    let user = rig.store.user_by_identity(Provider::Google, "g-3").unwrap();
    assert_eq!(user.unwrap().role, Role::Viewer);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_uninvited_identity_is_refused_with_no_row_and_one_audit_entry() {
    let rig = rig(1000).await;
    let browser = rig.browser("10.0.3.1");
    let landed = off(move || browser.sign_in("github", None, &[("id", "777")])).await;
    assert_eq!(error_of(landed), "refused");
    assert_eq!(rig.users(), 0);
    assert!(rig
        .store
        .user_by_identity(Provider::GitHub, "777")
        .unwrap()
        .is_none());
    assert_eq!(rig.refusals(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn tampered_replayed_and_unlisted_steps_are_refused_and_issue_nothing() {
    let rig = rig(1000).await;
    let invite = rig.invite(Role::Viewer, None);
    let browser = rig.browser("10.0.4.1");
    let fake = rig.fake.clone();
    off(move || {
        // An unlisted redirect URI is refused before any provider call.
        let before = fake.requests().len();
        let reply = browser
            .start_raw(
                &json!({"provider": "github", "redirect_uri": "http://evil.example/cb",
                               "code_challenge": "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"}),
            )
            .unwrap();
        assert_eq!(reply.status, 400, "{}", reply.body);
        assert_eq!(fake.requests().len(), before);
        // A tampered state.
        let started = browser.start("github", Some(&invite)).unwrap();
        let callback = browser.at_provider(&started, &[("id", "55")]);
        let tampered = callback.replace("state=", "state=x");
        assert_eq!(browser.callback(&tampered).status, 400);
        // The real state still works once; replaying the callback is refused.
        let code = browser.outcome_of(&browser.callback(&callback)).unwrap();
        assert_eq!(browser.callback(&callback).status, 400);
        // A wrong verifier burns the code; the code is never good twice.
        assert_eq!(browser.token(&code, "wrong-verifier").status, 401);
        assert_eq!(browser.token(&code, &started.verifier).status, 401);
        // A fresh sign-in of the same, now linked, identity: its code works once.
        let started = browser.start("github", None).unwrap();
        let callback = browser.at_provider(&started, &[("id", "55")]);
        let code = browser.outcome_of(&browser.callback(&callback)).unwrap();
        assert_eq!(browser.token(&code, &started.verifier).status, 200);
        assert_eq!(browser.token(&code, &started.verifier).status, 401);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_timeout_malformed_answer_or_cancel_stores_nothing() {
    let rig = rig(1000).await;
    let invite = rig.invite(Role::Viewer, None);
    for (error, expected) in [
        ("timeout", "failed"),
        ("malformed", "failed"),
        ("status", "failed"),
        ("denied", "cancelled"),
    ] {
        rig.fake.next_error(error);
        let (browser, invite) = (rig.browser("10.0.5.1"), invite.clone());
        let landed = off(move || browser.sign_in("google", Some(&invite), &[("sub", "g-x")])).await;
        assert_eq!(error_of(landed), expected, "{error}");
    }
    assert_eq!(rig.users(), 0);
    assert!(rig
        .store
        .invite_by_hash(&TokenHash::hash_of(&invite))
        .unwrap()
        .unwrap()
        .redeemed_at
        .is_none());
}

async fn twenty(rig: &Rig, credential: String) -> usize {
    let browsers: Vec<Browser> = (0..20)
        .map(|i| rig.browser(&format!("10.0.6.{i}")))
        .collect();
    off(move || {
        let handles: Vec<_> = browsers
            .into_iter()
            .enumerate()
            .map(|(i, browser)| {
                let credential = credential.clone();
                std::thread::spawn(move || {
                    let id = format!("{}", 9000 + i);
                    matches!(
                        browser.sign_in("github", Some(&credential), &[("id", &id)]),
                        Landed::Signed(_)
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| usize::from(h.join().unwrap()))
            .sum()
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_concurrent_redeems_of_one_invite_sign_one_person_in() {
    let rig = rig(1000).await;
    let invite = rig.invite(Role::Viewer, None);
    assert_eq!(twenty(&rig, invite).await, 1);
    assert_eq!(rig.users(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_concurrent_bootstrap_attempts_make_one_owner_and_the_code_is_spent() {
    let rig = rig(1000).await;
    let Armed::Generated(code) = arm_bootstrap(rig.store.as_ref(), None, unix_now()).unwrap()
    else {
        panic!("a fresh store generates a code");
    };
    let code = code.expose().clone();
    assert_eq!(twenty(&rig, code.clone()).await, 1);
    let owners: Vec<_> = rig.store.users().unwrap();
    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].role, Role::Owner);
    let browser = rig.browser("10.0.7.1");
    let late = off(move || browser.sign_in("github", Some(&code), &[("id", "8888")])).await;
    assert_eq!(error_of(late), "refused");
    assert!(matches!(
        arm_bootstrap(rig.store.as_ref(), None, unix_now()).unwrap(),
        Armed::OwnerExists
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_burst_is_throttled_with_retry_after_while_another_client_is_not() {
    let rig = rig(3).await;
    let (noisy, quiet) = (rig.browser("10.0.8.1"), rig.browser("10.0.8.2"));
    off(move || {
        for _ in 0..3 {
            assert!(noisy.start("github", None).is_ok());
        }
        let limited = noisy.start("github", None).unwrap_err();
        assert_eq!(limited.status, 429);
        let retry: u64 = limited
            .header("retry-after")
            .expect("Retry-After")
            .parse()
            .unwrap();
        assert!((1..=60).contains(&retry), "{retry}");
        assert!(
            quiet.start("github", None).is_ok(),
            "another client is not limited"
        );
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_provider_list_names_both_and_a_provider_release_keeps_the_cookie_secure() {
    let rig = rig(1000).await;
    let invite = rig.invite(Role::Viewer, None);
    let api = rig.api.addr;
    let browser = rig.browser("10.0.9.1");
    off(move || {
        let (status, body) = micold_e2e::fleet::cluster::http_get(api, "/auth/providers").unwrap();
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
            json!([{"id": "github", "name": "GitHub"}, {"id": "google", "name": "Google"}])
        );
        let started = browser.start("github", Some(&invite)).unwrap();
        let callback = browser.at_provider(&started, &[("id", "31")]);
        let code = browser.outcome_of(&browser.callback(&callback)).unwrap();
        let reply = browser.token(&code, &started.verifier);
        let cookie = reply.header("set-cookie").unwrap();
        // Loopback and plain http, but a provider is configured: Secure stays (D-M1-cookie-scope).
        assert!(
            cookie.contains("HttpOnly; Secure; SameSite=Strict; Path=/auth"),
            "{cookie}"
        );
    })
    .await;
}
