//! #1733 M2 (T019, US2-US4, FR-004, 005, 009..011, 013, 017, 021, 024, SC-003, SC-004): provider
//! sign-in on the cluster. The release is the provider sign-in release of T048b (its own namespace,
//! every pod address, GitHub and Google against the fake identity provider pod), driven by a test
//! client playing the browser (`micold_e2e::access::signin::Browser`). Invites are seeded through the
//! `AUTH_TEST_CONTROL` hook (T049), which also reads the store, so "nothing was stored" is checked
//! in the store. The bootstrap cases reinstall the release empty, once with a generated code (one
//! `BOOTSTRAP-CODE-ONCE` log line) and once with the code from the mounted Secret (no such line).
//!
//! Fails before M2: `/auth/start` does not exist (404).

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use micold_e2e::access::signin::{Browser, Landed};
use micold_e2e::fleet::cluster::{http_post, Cluster, PortForward};
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::ws::Ws;
use serde_json::{json, Value};

use crate::support::{Api, Control, ORIGIN};

pub(crate) const REDIRECT: &str = "http://127.0.0.1:8081/signin/complete";
pub(crate) const MARKER: &str = "BOOTSTRAP-CODE-ONCE";

static INSTALLED: AtomicBool = AtomicBool::new(false);

/// The sign-in release, (re)installed empty in `mode` (`generated` or `secret`); with `None`,
/// installed once for the cases that need no empty store.
pub(crate) fn signin_release(shared: &Cluster, mode: Option<&str>) -> Cluster {
    let namespace = std::env::var("MICOLD_E2E_SIGNIN_NAMESPACE")
        .expect("MICOLD_E2E_SIGNIN_NAMESPACE: run by scripts/e2e/e2e-kind.sh");
    if mode.is_some() || !INSTALLED.load(Ordering::SeqCst) {
        let script = std::env::var("MICOLD_E2E_SIGNIN_REINSTALL")
            .expect("MICOLD_E2E_SIGNIN_REINSTALL: run by scripts/e2e/e2e-kind.sh");
        let status = Command::new(script)
            .arg(mode.unwrap_or("generated"))
            .status()
            .expect("scripts/e2e/e2e-signin-release.sh runs");
        assert!(status.success(), "the sign-in release installs");
        INSTALLED.store(true, Ordering::SeqCst);
    }
    let cluster = Cluster {
        namespace,
        context: shared.context.clone(),
    };
    cluster
        .wait_ready(Duration::from_secs(120))
        .expect("the sign-in orchestrator is Ready");
    cluster
}

/// Everything a case talks to on the sign-in release.
pub(crate) struct Rig {
    pub(crate) cluster: Cluster,
    pub(crate) api: Api,
    pub(crate) control: Control,
    pub(crate) idp: PortForward,
}

impl Rig {
    pub(crate) fn open(cluster: Cluster) -> Self {
        let idp = cluster
            .port_forward("pod/fake-idp", 8080)
            .expect("kubectl port-forward to the fake identity provider");
        Self {
            api: Api::open(&cluster),
            control: Control::open(&cluster),
            idp,
            cluster,
        }
    }

    /// A browser with its own rate-limit key: 127.0.0.1 (the port-forward) is a trusted proxy.
    pub(crate) fn browser(&self, client: &str) -> Browser {
        Browser {
            api: self.api.addr,
            idp: self.idp.addr,
            origin: ORIGIN.to_owned(),
            redirect_uri: REDIRECT.to_owned(),
            forwarded_for: Some(client.to_owned()),
        }
    }

    fn idp_control(&self, path: &str, body: &Value) {
        let reply = http_post(self.idp.addr, path, &[], &body.to_string()).expect("a reply");
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    /// The fake's request log.
    fn idp_requests(&self) -> Vec<Value> {
        let (_, body) = micold_e2e::fleet::cluster::http_get(self.idp.addr, "/_control/requests")
            .expect("the fake answers");
        serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    /// One key of the Secret `micold-auth`.
    pub(crate) fn secret(&self, key: &str) -> String {
        let out = self
            .cluster
            .kubectl([
                "get",
                "secret",
                "micold-auth",
                "-o",
                &format!("jsonpath={{.data.{key}}}"),
            ])
            .output()
            .expect("kubectl get secret");
        let encoded = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        use base64::Engine as _;
        String::from_utf8(
            base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .expect("base64"),
        )
        .expect("UTF-8")
    }
}

pub(crate) fn unique(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{prefix}{}", nanos % 1_000_000_000_000)
}

pub(crate) fn rig_or_skip(test: &str, mode: Option<&str>) -> Option<Rig> {
    let shared = cluster_or_skip(test)?;
    Some(Rig::open(signin_release(&shared, mode)))
}

#[test]
fn invited_github_and_google_identities_sign_in_with_the_email_rule_both_ways() {
    let Some(rig) = rig_or_skip(
        "invited_github_and_google_identities_sign_in_with_the_email_rule_both_ways",
        None,
    ) else {
        return;
    };
    let github_id = unique("1");
    let invite = rig.control.invite("operator", None);
    let landed = rig
        .browser("10.1.0.1")
        .sign_in("github", Some(&invite), &[("id", &github_id)]);
    let Landed::Signed(signed) = landed else {
        panic!("the invited GitHub identity signs in: {landed:?}");
    };
    let mut ws = Ws::connect(rig.api.addr, ORIGIN, &signed.access_token)
        .expect("the provider sign-in's token opens a socket");
    assert_eq!(ws.ask(json!({"type": "ping"})).unwrap()["type"], "pong");
    let user = rig.control.identity("github", &github_id).expect("linked");
    assert!(rig.control.users().contains(&(user, "operator".to_owned())));
    // The client secret the orchestrator sent is the one of the mounted Secret.
    let github_secret = rig.secret("github-secret");
    assert!(rig
        .idp_requests()
        .iter()
        .any(|r| r["client_secret"] == github_secret.as_str()));

    // Google, an invite for an email: unverified or another email is refused and spends nothing.
    let email = format!("{}@example.test", unique("ann"));
    let invite = rig.control.invite("viewer", Some(&email.to_uppercase()));
    let sub = unique("g");
    for (address, verified) in [(email.as_str(), "false"), ("bob@example.test", "true")] {
        let landed = rig.browser("10.1.0.2").sign_in(
            "google",
            Some(&invite),
            &[
                ("sub", &sub),
                ("email", address),
                ("email_verified", verified),
            ],
        );
        assert!(
            matches!(&landed, Landed::Error(e) if e == "refused"),
            "{landed:?}"
        );
    }
    assert_eq!(rig.control.identity("google", &sub), None);
    let landed = rig.browser("10.1.0.2").sign_in(
        "google",
        Some(&invite),
        &[("sub", &sub), ("email", &email), ("email_verified", "true")],
    );
    assert!(matches!(landed, Landed::Signed(_)), "{landed:?}");
    assert!(rig.control.identity("google", &sub).is_some());
}

#[test]
fn an_uninvited_identity_leaves_zero_rows_and_one_refusal_entry() {
    let Some(rig) = rig_or_skip(
        "an_uninvited_identity_leaves_zero_rows_and_one_refusal_entry",
        None,
    ) else {
        return;
    };
    let (users, refusals) = (
        rig.control.users().len(),
        rig.control.audit_count("signin_refused"),
    );
    let id = unique("7");
    let landed = rig
        .browser("10.1.1.1")
        .sign_in("github", None, &[("id", &id)]);
    assert!(
        matches!(&landed, Landed::Error(e) if e == "refused"),
        "{landed:?}"
    );
    assert_eq!(rig.control.users().len(), users);
    assert_eq!(rig.control.identity("github", &id), None);
    assert_eq!(rig.control.audit_count("signin_refused"), refusals + 1);
}

#[test]
fn an_unlinked_identity_with_an_existing_users_email_is_refused_and_not_linked() {
    let Some(rig) = rig_or_skip(
        "an_unlinked_identity_with_an_existing_users_email_is_refused_and_not_linked",
        None,
    ) else {
        return;
    };
    let email = format!("{}@example.test", unique("own"));
    let invite = rig.control.invite("viewer", None);
    let first = unique("3");
    let landed = rig.browser("10.1.2.1").sign_in(
        "github",
        Some(&invite),
        &[("id", &first), ("email", &email)],
    );
    assert!(matches!(landed, Landed::Signed(_)), "{landed:?}");
    let other = unique("g");
    let landed = rig.browser("10.1.2.1").sign_in(
        "google",
        None,
        &[
            ("sub", &other),
            ("email", &email),
            ("email_verified", "true"),
        ],
    );
    assert!(
        matches!(&landed, Landed::Error(e) if e == "refused"),
        "{landed:?}"
    );
    assert_eq!(rig.control.identity("google", &other), None);
}

#[test]
fn tampered_state_replayed_code_wrong_verifier_and_unlisted_redirect_are_refused() {
    let Some(rig) = rig_or_skip(
        "tampered_state_replayed_code_wrong_verifier_and_unlisted_redirect_are_refused",
        None,
    ) else {
        return;
    };
    let browser = rig.browser("10.1.3.1");
    let before = rig.idp_requests().len();
    let reply = browser
        .start_raw(
            &json!({"provider": "github", "redirect_uri": "http://evil.example/cb",
                           "code_challenge": "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"}),
        )
        .unwrap();
    assert_eq!(reply.status, 400, "{}", reply.body);
    // Refused before any call to the provider (the log has only this test's read of it).
    assert_eq!(rig.idp_requests().len(), before + 1);
    let invite = rig.control.invite("viewer", None);
    let id = unique("5");
    let started = browser.start("github", Some(&invite)).unwrap();
    let callback = browser.at_provider(&started, &[("id", &id)]);
    assert_eq!(
        browser
            .callback(&callback.replace("state=", "state=x"))
            .status,
        400
    );
    let code = browser.outcome_of(&browser.callback(&callback)).unwrap();
    assert_eq!(browser.callback(&callback).status, 400, "a replayed state");
    assert_eq!(browser.token(&code, "wrong-verifier").status, 401);
    assert_eq!(
        browser.token(&code, &started.verifier).status,
        401,
        "a replayed code"
    );
}

#[test]
fn a_provider_timeout_or_malformed_answer_refuses_and_stores_nothing() {
    let Some(rig) = rig_or_skip(
        "a_provider_timeout_or_malformed_answer_refuses_and_stores_nothing",
        None,
    ) else {
        return;
    };
    let invite = rig.control.invite("viewer", None);
    let users = rig.control.users().len();
    for error in ["timeout", "malformed"] {
        rig.idp_control("/_control/next-error", &json!({"error": error}));
        let sub = unique("g");
        let landed = rig
            .browser("10.1.4.1")
            .sign_in("google", Some(&invite), &[("sub", &sub)]);
        assert!(
            matches!(&landed, Landed::Error(e) if e == "failed"),
            "{error}: {landed:?}"
        );
        assert_eq!(rig.control.identity("google", &sub), None);
    }
    assert_eq!(rig.control.users().len(), users);
}

/// 20 browsers, each its own identity and rate-limit key, present `credential` at once; how many
/// were signed in.
fn twenty(rig: &Rig, credential: &str, prefix: &str) -> usize {
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..20)
            .map(|i| {
                let browser = rig.browser(&format!("10.2.{}.{i}", prefix.len()));
                let id = format!("{}{i:02}", unique(prefix));
                scope.spawn(move || {
                    matches!(
                        browser.sign_in("github", Some(credential), &[("id", &id)]),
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
}

#[test]
fn twenty_concurrent_redeems_of_one_invite_give_one_success() {
    let Some(rig) = rig_or_skip(
        "twenty_concurrent_redeems_of_one_invite_give_one_success",
        None,
    ) else {
        return;
    };
    let invite = rig.control.invite("viewer", None);
    let users = rig.control.users().len();
    assert_eq!(twenty(&rig, &invite, "8"), 1);
    assert_eq!(rig.control.users().len(), users + 1);
}

#[test]
fn a_burst_is_throttled_with_retry_after_while_another_client_is_not() {
    let Some(rig) = rig_or_skip(
        "a_burst_is_throttled_with_retry_after_while_another_client_is_not",
        None,
    ) else {
        return;
    };
    let noisy = rig.browser("10.3.0.1");
    let mut limited = None;
    for _ in 0..11 {
        if let Err(reply) = noisy.start("github", None) {
            limited = Some(reply);
            break;
        }
    }
    let limited = limited.expect("deploy/environments/e2e/signin.yaml allows 10 a minute");
    assert_eq!(limited.status, 429, "{}", limited.body);
    let retry: u64 = limited
        .header("retry-after")
        .expect("Retry-After")
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry), "{retry}");
    assert!(rig.browser("10.3.1.1").start("github", None).is_ok());
}

#[test]
fn the_local_link_does_not_exist_on_the_provider_release() {
    let Some(rig) = rig_or_skip(
        "the_local_link_does_not_exist_on_the_provider_release",
        None,
    ) else {
        return;
    };
    let reply = http_post(
        rig.api.addr,
        "/auth/local",
        &[("Origin", ORIGIN)],
        "{\"token\":\"x\"}",
    )
    .expect("a reply");
    assert_eq!(reply.status, 404);
    let (status, body) =
        micold_e2e::fleet::cluster::http_get(rig.api.addr, "/auth/providers").unwrap();
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!([{"id": "github", "name": "GitHub"}, {"id": "google", "name": "Google"}])
    );
}

pub(crate) fn marker_lines(cluster: &Cluster) -> Vec<String> {
    cluster
        .logs("orchestrator", false)
        .expect("the orchestrator log")
        .lines()
        .filter(|line| line.contains(MARKER))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_generated_bootstrap_code_is_logged_once_binds_one_owner_of_twenty_and_never_again() {
    let Some(rig) = rig_or_skip(
        "a_generated_bootstrap_code_is_logged_once_binds_one_owner_of_twenty_and_never_again",
        Some("generated"),
    ) else {
        return;
    };
    let lines = marker_lines(&rig.cluster);
    assert_eq!(lines.len(), 1, "exactly one {MARKER} line: {lines:?}");
    let code = lines[0]
        .split(MARKER)
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the code follows the marker")
        .to_owned();
    assert_eq!(twenty(&rig, &code, "9"), 1);
    let owners: Vec<_> = rig
        .control
        .users()
        .into_iter()
        .filter(|(_, role)| role == "owner")
        .collect();
    assert_eq!(owners.len(), 1);
    let late = rig
        .browser("10.4.0.1")
        .sign_in("github", Some(&code), &[("id", &unique("6"))]);
    assert!(
        matches!(&late, Landed::Error(e) if e == "refused"),
        "{late:?}"
    );
    // A restart with an owner logs no code.
    rig.cluster
        .delete_orchestrator_pod()
        .expect("the pod is deleted");
    let cluster = rig.cluster.clone();
    cluster
        .wait_ready(Duration::from_secs(120))
        .expect("the orchestrator is Ready again");
    assert!(
        marker_lines(&cluster).is_empty(),
        "no code once an owner exists"
    );
}

#[test]
fn a_bootstrap_code_from_the_mounted_secret_is_never_logged_and_binds_the_owner() {
    let Some(rig) = rig_or_skip(
        "a_bootstrap_code_from_the_mounted_secret_is_never_logged_and_binds_the_owner",
        Some("secret"),
    ) else {
        return;
    };
    assert!(marker_lines(&rig.cluster).is_empty());
    let code = rig.secret("bootstrap-code");
    let logs = rig.cluster.logs("orchestrator", false).unwrap();
    assert!(!logs.contains(&code), "the Secret's code is never logged");
    let id = unique("4");
    let landed = rig
        .browser("10.5.0.1")
        .sign_in("github", Some(&code), &[("id", &id)]);
    assert!(matches!(landed, Landed::Signed(_)), "{landed:?}");
    let user = rig.control.identity("github", &id).expect("linked");
    assert!(rig.control.users().contains(&(user, "owner".to_owned())));
}
