//! #1733 M4 (T036, US3 scenario 6, US4 scenario 5, US7, FR-012, FR-013 reset, FR-018, FR-019,
//! FR-020, FR-021, SC-005, SC-007, SC-008): the owner's operations over the socket, the bootstrap
//! reset, `config check` and the bind rule, and the secret scan, on the provider sign-in release
//! (T048b: its own namespace, every pod address, GitHub and Google against the fake identity
//! provider), reinstalled empty per case. The owner of a case comes from the bootstrap code of the
//! release (`secret` mode: the code in the mounted Secret, which is never logged).
//!
//! Fails before M4: `invite_create`, `user_set_role`, `user_remove` and `identity_unlink` are
//! unknown types, `/auth/link/start` is a 404, `bootstrap-code --reset` and `config check` do not
//! exist.

use std::process::Command;
use std::time::{Duration, Instant};

use micold_e2e::access::secret_scan::{marker_lines, without_marker_lines, SecretScan};
use micold_e2e::access::signin::Landed;
use micold_e2e::fleet::cluster::{Cluster, SignedIn};
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::ws::Ws;
use serde_json::{json, Value};

use crate::signin::{rig_or_skip, unique, Rig, MARKER};
use crate::support::{sub_of, ORIGIN};

const ID_PATH: &str = "/etc/micold/auth";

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

/// The owner of a freshly installed release: the bootstrap code of the Secret binds a GitHub
/// identity to the first owner. The user id, the identity's subject and the tokens.
struct Owner {
    id: String,
    subject: String,
    tokens: SignedIn,
}

fn owner_of(rig: &Rig, client: &str) -> Owner {
    let code = rig.secret("bootstrap-code");
    let subject = unique("1");
    let tokens = signed(rig.browser(client).sign_in(
        "github",
        Some(&code),
        &[("id", &subject), ("login", "owner")],
    ));
    let id = rig
        .control
        .identity("github", &subject)
        .expect("the owner's identity is linked");
    Owner {
        id,
        subject,
        tokens,
    }
}

fn socket(rig: &Rig, token: &str) -> Ws {
    Ws::connect(rig.api.addr, ORIGIN, token).expect("a token signs the socket in")
}

/// Sign in a new user with an invite for `role` made over `owner`'s socket: the user's id, the
/// provider subject and the tokens.
fn invitee(rig: &Rig, owner: &mut Ws, role: &str, client: &str) -> (String, String, SignedIn) {
    let reply = owner
        .ask(json!({"type": "invite_create", "role": role, "ttl_seconds": 3600}))
        .unwrap();
    assert_eq!(reply["type"], "invite_created", "{reply}");
    let invite = reply["token"].as_str().expect("the token").to_owned();
    let subject = unique("2");
    let tokens = signed(rig.browser(client).sign_in(
        "github",
        Some(&invite),
        &[("id", &subject), ("login", "guest")],
    ));
    let id = rig.control.identity("github", &subject).expect("linked");
    (id, subject, tokens)
}

#[test]
fn an_invite_made_over_the_socket_is_redeemed_and_the_role_follows_the_next_message() {
    let Some(rig) = rig_or_skip(
        "an_invite_made_over_the_socket_is_redeemed_and_the_role_follows_the_next_message",
        Some("secret"),
    ) else {
        return;
    };
    let owner = owner_of(&rig, "10.6.0.1");
    let mut owner_ws = socket(&rig, &owner.tokens.access_token);
    let (guest, _, tokens) = invitee(&rig, &mut owner_ws, "viewer", "10.6.0.2");
    assert!(rig
        .control
        .users()
        .contains(&(guest.clone(), "viewer".to_owned())));
    let mut guest_ws = socket(&rig, &tokens.access_token);
    assert_eq!(
        guest_ws
            .ask(json!({"type": "list_enrollment_tokens"}))
            .unwrap()["code"],
        "forbidden"
    );
    let reply = owner_ws
        .ask(json!({"type": "user_set_role", "user": guest, "role": "owner"}))
        .unwrap();
    assert_eq!(reply["type"], "ok", "{reply}");
    assert_ne!(
        guest_ws
            .ask(json!({"type": "list_enrollment_tokens"}))
            .unwrap()["code"],
        "forbidden",
        "the new role applies to the very next message"
    );
    assert_eq!(rig.control.audit_count("invite_create"), 1);
    assert_eq!(rig.control.audit_count("role_change"), 1);
}

#[test]
fn a_removal_cuts_the_sockets_and_the_refresh_within_two_seconds() {
    let Some(rig) = rig_or_skip(
        "a_removal_cuts_the_sockets_and_the_refresh_within_two_seconds",
        Some("secret"),
    ) else {
        return;
    };
    let owner = owner_of(&rig, "10.7.0.1");
    let mut owner_ws = socket(&rig, &owner.tokens.access_token);
    let (guest, _, tokens) = invitee(&rig, &mut owner_ws, "operator", "10.7.0.2");
    let mut first = socket(&rig, &tokens.access_token);
    let mut second = socket(&rig, &tokens.access_token);
    let started = Instant::now();
    let reply = owner_ws
        .ask(json!({"type": "user_remove", "user": guest}))
        .unwrap();
    assert_eq!(reply["type"], "ok", "{reply}");
    assert_eq!(first.await_close().unwrap(), Some(4401));
    assert_eq!(second.await_close().unwrap(), Some(4401));
    let refresh = rig.api.refresh(&tokens.refresh_cookie, Some(ORIGIN));
    assert_eq!(refresh.status, 401, "{}", refresh.body);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "SC-005: {:?}",
        started.elapsed()
    );
    assert!(!rig.control.users().iter().any(|(id, _)| *id == guest));
    assert_eq!(rig.control.audit_count("user_remove"), 1);
}

#[test]
fn the_last_owner_cannot_be_removed_or_demoted() {
    let Some(rig) = rig_or_skip(
        "the_last_owner_cannot_be_removed_or_demoted",
        Some("secret"),
    ) else {
        return;
    };
    let owner = owner_of(&rig, "10.8.0.1");
    let mut ws = socket(&rig, &owner.tokens.access_token);
    refused(
        &ws.ask(json!({"type": "user_set_role", "user": owner.id, "role": "viewer"}))
            .unwrap(),
        "last_owner",
    );
    refused(
        &ws.ask(json!({"type": "user_remove", "user": owner.id}))
            .unwrap(),
        "last_owner",
    );
    assert!(rig
        .control
        .users()
        .contains(&(owner.id.clone(), "owner".to_owned())));
    // Another owner lifts the guard for one of them, never for both.
    let (second, _, second_tokens) = invitee(&rig, &mut ws, "operator", "10.8.0.2");
    let promoted = ws
        .ask(json!({"type": "user_set_role", "user": second, "role": "owner"}))
        .unwrap();
    assert_eq!(promoted["type"], "ok", "{promoted}");
    let demoted = ws
        .ask(json!({"type": "user_set_role", "user": owner.id, "role": "operator"}))
        .unwrap();
    assert_eq!(demoted["type"], "ok", "{demoted}");
    let mut second_ws = socket(&rig, &second_tokens.access_token);
    refused(
        &second_ws
            .ask(json!({"type": "user_remove", "user": second}))
            .unwrap(),
        "last_owner",
    );
}

#[test]
fn a_second_provider_is_linked_and_signs_in_and_an_identity_of_another_user_is_refused() {
    let Some(rig) = rig_or_skip(
        "a_second_provider_is_linked_and_signs_in_and_an_identity_of_another_user_is_refused",
        Some("secret"),
    ) else {
        return;
    };
    let owner = owner_of(&rig, "10.9.0.1");
    let mut ws = socket(&rig, &owner.tokens.access_token);
    let (_, other_subject, _) = invitee(&rig, &mut ws, "viewer", "10.9.0.2");
    let google = unique("g");
    let who = [
        ("sub", google.as_str()),
        ("email", "owner@example.com"),
        ("email_verified", "true"),
    ];
    let linked = rig
        .browser("10.9.0.3")
        .link("google", &owner.tokens.access_token, &who);
    assert!(matches!(linked, Landed::Linked), "{linked:?}");
    let again = signed(rig.browser("10.9.0.4").sign_in("google", None, &who));
    assert_eq!(sub_of(&again.access_token), owner.id, "the same user");
    // An identity another user owns stays with them.
    let refused_link = rig.browser("10.9.0.5").link(
        "github",
        &owner.tokens.access_token,
        &[("id", &other_subject), ("login", "guest")],
    );
    assert!(
        matches!(&refused_link, Landed::Error(e) if e == "owned_by_another"),
        "{refused_link:?}"
    );
    assert_ne!(
        rig.control.identity("github", &other_subject),
        Some(owner.id.clone())
    );
    // A link needs a valid token.
    let anonymous = rig
        .browser("10.9.0.6")
        .link("github", "not-a-token", &[("id", "1")]);
    assert!(matches!(anonymous, Landed::Status(401, _)), "{anonymous:?}");
    // Two identities: one can go; the last stays.
    let unlinked = ws
        .ask(json!({"type": "identity_unlink", "provider": "github", "subject": owner.subject}))
        .unwrap();
    assert_eq!(unlinked["type"], "ok", "{unlinked}");
    refused(
        &ws.ask(json!({"type": "identity_unlink", "provider": "google", "subject": google}))
            .unwrap(),
        "last_identity",
    );
    assert_eq!(rig.control.identity("google", &google), Some(owner.id));
    assert_eq!(rig.control.audit_count("identity_link"), 1);
    assert_eq!(rig.control.audit_count("identity_unlink"), 1);
}

#[test]
fn the_bootstrap_reset_is_allowed_with_no_owner_and_refused_with_one() {
    let Some(rig) = rig_or_skip(
        "the_bootstrap_reset_is_allowed_with_no_owner_and_refused_with_one",
        Some("secret"),
    ) else {
        return;
    };
    let old = rig.secret("bootstrap-code");
    let fresh = rig
        .cluster
        .bootstrap_reset()
        .expect("a reset with no owner is allowed");
    assert_ne!(fresh, old, "a new code");
    assert_eq!(fresh.len(), 32);
    // The old code no longer binds an owner; the new one does.
    let stale = rig
        .browser("10.10.0.1")
        .sign_in("github", Some(&old), &[("id", &unique("3"))]);
    assert!(
        matches!(&stale, Landed::Error(e) if e == "refused"),
        "{stale:?}"
    );
    let subject = unique("3");
    let tokens = signed(rig.browser("10.10.0.2").sign_in(
        "github",
        Some(&fresh),
        &[("id", &subject)],
    ));
    assert!(!sub_of(&tokens.access_token).is_empty());
    // With an owner, the reset is refused and the code stays spent.
    let error = rig
        .cluster
        .bootstrap_reset()
        .expect_err("a reset with an owner is refused");
    assert!(error.contains("owner exists"), "{error}");
    assert_eq!(rig.control.audit_count("bootstrap_reset"), 1);
}

/// A configuration whose `[auth]` is sound against the Secret files of the provider release.
fn sound_config() -> String {
    format!(
        r#"schema = 1
[daemon]
name = "check"
kind = "kubernetes"
[auth]
callback_url = "https://orchestrator.example/auth/callback"
redirect_uris = ["https://app.example/sign-in"]
[auth.providers.github]
client_id = "id"
client_secret_file = "{ID_PATH}/github-secret"
"#
    )
}

#[test]
fn config_check_reports_every_seeded_fault_with_its_key() {
    let Some(rig) = rig_or_skip(
        "config_check_reports_every_seeded_fault_with_its_key",
        Some("secret"),
    ) else {
        return;
    };
    rig.cluster
        .config_check(&sound_config(), Some("127.0.0.1:8730"))
        .expect("a sound configuration passes");
    let faulty = format!(
        r#"schema = 1
[daemon]
name = "check"
kind = "kubernetes"
[auth]
callback_url = "ftp://orchestrator.example/cb"
redirect_uris = ["/relative", "http://app.example/sign-in"]
signing_key_file = "{ID_PATH}/github-secret"
bootstrap_code_file = "{ID_PATH}/missing"
[auth.providers.github]
client_id = ""
client_secret_file = "{ID_PATH}/missing"
[auth.providers.gitlab]
client_id = "x"
client_secret_file = "{ID_PATH}/github-secret"
"#
    );
    let report = rig
        .cluster
        .config_check(&faulty, None)
        .expect_err("a faulty configuration fails");
    for key in [
        "auth.providers.gitlab",
        "auth.providers.github.client_id",
        "auth.providers.github.client_secret_file",
        "auth.redirect_uris",
        "auth.callback_url",
        "auth.signing_key_file",
        "auth.bootstrap_code_file",
    ] {
        assert!(report.contains(key), "{key} missing from:\n{report}");
    }
    let github = rig.secret("github-secret");
    assert!(!report.contains(&github), "the report shows no secret");
    // A non-loopback bind needs a provider.
    let bare = "schema = 1\n[daemon]\nname = \"check\"\nkind = \"kubernetes\"\n";
    let report = rig
        .cluster
        .config_check(bare, Some("0.0.0.0:8730"))
        .expect_err("no provider on a non-loopback bind");
    assert!(report.contains("auth.providers"), "{report}");
}

/// The release of the bind rule (`scripts/e2e/e2e-bindrule-release.sh`): every pod address and no
/// provider, installed without waiting.
fn bind_rule_release(shared: &Cluster) -> Cluster {
    let namespace = std::env::var("MICOLD_E2E_BINDRULE_NAMESPACE")
        .expect("MICOLD_E2E_BINDRULE_NAMESPACE: run by scripts/e2e/e2e-kind.sh");
    let script = std::env::var("MICOLD_E2E_BINDRULE_INSTALL")
        .expect("MICOLD_E2E_BINDRULE_INSTALL: run by scripts/e2e/e2e-kind.sh");
    let status = Command::new(script)
        .status()
        .expect("scripts/e2e/e2e-bindrule-release.sh runs");
    assert!(status.success(), "the bind-rule release installs");
    Cluster {
        namespace,
        context: shared.context.clone(),
    }
}

#[test]
fn a_non_loopback_bind_without_a_provider_never_becomes_ready_and_the_log_names_the_key() {
    let Some(shared) = cluster_or_skip(
        "a_non_loopback_bind_without_a_provider_never_becomes_ready_and_the_log_names_the_key",
    ) else {
        return;
    };
    let cluster = bind_rule_release(&shared);
    let started = Instant::now();
    let mut named = false;
    while started.elapsed() < Duration::from_secs(90) {
        assert!(
            !cluster.is_ready().unwrap_or(false),
            "the pod became Ready without a provider on a non-loopback bind"
        );
        let logs = [false, true].map(|previous| {
            cluster
                .logs(micold_e2e::fleet::cluster::ORCHESTRATOR_CONTAINER, previous)
                .unwrap_or_default()
        });
        if logs.iter().any(|log| log.contains("auth.providers")) {
            named = true;
            std::thread::sleep(Duration::from_secs(10));
            break;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    assert!(
        named,
        "no orchestrator log named auth.providers within 90 s"
    );
    assert!(
        !cluster.is_ready().unwrap_or(false),
        "the pod became Ready after refusing the bind"
    );
}

#[test]
fn no_secret_the_run_used_appears_in_logs_errors_audit_rows_or_the_database() {
    let Some(rig) = rig_or_skip(
        "no_secret_the_run_used_appears_in_logs_errors_audit_rows_or_the_database",
        Some("generated"),
    ) else {
        return;
    };
    // The one marked line shows the generated code, exactly once.
    let log = rig.cluster.logs("orchestrator", false).expect("the log");
    let lines = marker_lines(&log);
    assert_eq!(lines.len(), 1, "exactly one {MARKER} line: {lines:?}");
    let code = lines[0]
        .split(MARKER)
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the code follows the marker")
        .to_owned();
    let subject = unique("5");
    let owner_tokens = signed(rig.browser("10.11.0.1").sign_in(
        "github",
        Some(&code),
        &[("id", &subject), ("login", "owner")],
    ));
    let mut owner_ws = socket(&rig, &owner_tokens.access_token);
    let (guest, _, guest_tokens) = invitee(&rig, &mut owner_ws, "operator", "10.11.0.2");
    let invite = owner_ws
        .ask(json!({"type": "invite_create", "role": "viewer", "ttl_seconds": 3600}))
        .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    // Refusals of every kind, so the error bodies exist to be scanned. Only these replies are
    // scanned: the invite_create success replies carry their token by design.
    let first_refusal = owner_ws.replies().len();
    let _ = owner_ws.ask(json!({"type": "user_remove", "user": "nobody"}));
    let _ = owner_ws.ask(json!({"type": "user_set_role", "user": guest, "role": "viewer"}));
    let _ = owner_ws.ask(json!({"type": "invite_create", "role": "viewer", "ttl_seconds": 1}));
    let _ =
        rig.browser("10.11.0.3")
            .sign_in("github", Some("not-an-invite"), &[("id", &unique("6"))]);
    let _ = rig.api.refresh("not-a-cookie", Some(ORIGIN));
    let _ = owner_ws.ask(json!({"type": "user_remove", "user": guest}));
    let scan = SecretScan::new()
        .secret("github client secret", &rig.secret("github-secret"))
        .secret("google client secret", &rig.secret("google-secret"))
        .secret("bootstrap code", &code)
        .secret("invite token", &invite)
        .secret("owner access token", &owner_tokens.access_token)
        .secret("owner refresh cookie", &owner_tokens.refresh_cookie)
        .secret("guest access token", &guest_tokens.access_token)
        .secret("guest refresh cookie", &guest_tokens.refresh_cookie);
    let log = rig.cluster.logs("orchestrator", false).expect("the log");
    let errors = owner_ws.replies()[first_refusal..].join("\n");
    let audit = rig.control.audit_rows();
    let dump = rig.control.db_dump();
    scan.assert_none(&[
        ("pod logs", &without_marker_lines(&log)),
        ("api error bodies", &errors),
        ("audit rows", &audit),
        ("database dump", &dump),
    ]);
    // With an owner, a restart logs no code at all.
    rig.cluster
        .delete_orchestrator_pod()
        .expect("the pod is deleted");
    let cluster = rig.cluster.clone();
    cluster
        .wait_ready(Duration::from_secs(120))
        .expect("the orchestrator is Ready again");
    let after = cluster.logs("orchestrator", false).expect("the log");
    assert!(
        marker_lines(&after).is_empty(),
        "no code once an owner exists"
    );
    scan.assert_none(&[("pod logs after a restart", &after)]);
}
