//! #1731 M1, US1 (FR-001, FR-002, FR-003, FR-005, FR-007..FR-009, FR-011): `provision_daemon` for a
//! host placement mints a bound token, delivers a valid `daemon.toml` and a private token file,
//! refuses what it must before delivering anything, leaves no usable token when delivery fails,
//! replaces an unused token on retry and writes the audit entry.

#[path = "support/provision_rig.rs"]
mod provision_rig;
#[path = "link_cert/support.rs"]
mod support;

use std::sync::Arc;

use micold_core::client_api::messages::{DaemonProvisioned, ProvisionPlacement};
use micold_core::daemon_config::parse;
use micold_core::orchestrator::auth::EnrollmentState;
use micold_core::orchestrator::AuditStore as _;
use micold_daemon::orchestrator::directory::ApiError;
use micold_daemon::orchestrator::enroll_api::with_enrollment;
use micold_daemon::orchestrator::provision_api::{provision, Request};
use provision_rig::{now, provision_rig, ProvisionRig, ENROLL_URL, URL};

fn host() -> ProvisionPlacement {
    ProvisionPlacement {
        kind: "host".into(),
        ssh_target: None,
        runtime: None,
        container: None,
        context: None,
        namespace: None,
    }
}

async fn run(
    rig: &ProvisionRig,
    id: &str,
    placement: ProvisionPlacement,
) -> Result<DaemonProvisioned, ApiError> {
    provision(
        Arc::clone(&rig.service),
        &rig.provisioner,
        "client:owner",
        Request {
            daemon_id: id.into(),
            placement,
            ttl_seconds: None,
        },
        now(),
    )
    .await
}

fn files(rig: &ProvisionRig, id: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = rig.dir.path().join("managed").join(id);
    (base.join("daemon.toml"), base.join("secrets/enroll.token"))
}

fn reason(error: ApiError) -> String {
    error.reason.unwrap_or_else(|| format!("{:?}", error.code))
}

fn states(rig: &ProvisionRig) -> Vec<EnrollmentState> {
    rig.service
        .list()
        .unwrap()
        .iter()
        .map(|row| row.state(now()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_delivered_config_passes_config_check_and_names_the_token_file() {
    let rig = provision_rig(true);
    let done = run(&rig, "box-1", host()).await.unwrap();
    let (config, token) = files(&rig, "box-1");
    assert_eq!(
        done.delivered,
        [config.display().to_string(), token.display().to_string()]
    );
    let text = std::fs::read_to_string(&config).unwrap();
    let parsed = parse(&text, "daemon.toml").unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    let orchestrator = parsed.orchestrator.unwrap();
    assert_eq!(orchestrator.url.as_deref(), Some(URL));
    assert_eq!(orchestrator.enroll_url.as_deref(), Some(ENROLL_URL));
    assert_eq!(
        orchestrator.ca_sha256.as_deref(),
        Some(rig.service.ca().fingerprint())
    );
    assert_eq!(
        orchestrator.enrollment_token_file.unwrap().path(),
        token.as_path()
    );
    let secret = std::fs::read_to_string(&token).unwrap();
    assert!(secret.starts_with("mce_"), "the token file holds the token");
    assert!(!text.contains(&secret), "the config has no token text");
    let reply = serde_json::to_string(&done).unwrap();
    assert!(
        !reply.contains(&secret) && !reply.contains("\"token\""),
        "{reply}"
    );
    assert_eq!(states(&rig), [EnrollmentState::Pending]);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn both_files_are_private_and_owned_by_the_daemons_user() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let rig = provision_rig(true);
    run(&rig, "box-1", host()).await.unwrap();
    let me = std::fs::metadata(rig.dir.path()).unwrap().uid();
    let (config, token) = files(&rig, "box-1");
    for path in [config, token] {
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600, "{path:?}");
        assert_eq!(meta.uid(), me, "{path:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_an_enrollment_address_nothing_is_made_or_delivered() {
    let rig = provision_rig(false);
    let error = run(&rig, "box-1", host()).await.unwrap_err();
    assert_eq!(reason(error), "enroll_not_configured");
    assert!(rig.service.list().unwrap().is_empty());
    assert!(!rig.dir.path().join("managed").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_placement_is_refused_before_any_token_is_made() {
    let rig = provision_rig(true);
    let mut unknown = host();
    unknown.kind = "mainframe".into();
    let mut ssh = host();
    ssh.kind = "ssh".into();
    for placement in [unknown, ssh] {
        let error = run(&rig, "box-1", placement).await.unwrap_err();
        assert_eq!(reason(error), "invalid_placement");
    }
    let error = run(&rig, "../escape", host()).await.unwrap_err();
    assert_eq!(reason(error), "invalid_daemon_id");
    assert!(rig.service.list().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_enrolled_daemon_is_refused_until_it_is_revoked() {
    let rig = provision_rig(true);
    let service = Arc::clone(&rig.service);
    let id = support::off(move || {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        let csr = params.serialize_request(&key).unwrap().pem().unwrap();
        let owner = support::owner();
        let created = service.create(&owner, &Default::default(), now()).unwrap();
        service
            .enroll(&created.token, csr.as_bytes(), now())
            .unwrap()
            .daemon_id
    })
    .await;
    let error = run(&rig, id.as_str(), host()).await.unwrap_err();
    assert_eq!(reason(error), "daemon_enrolled");
    assert!(!rig.dir.path().join("managed").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_delivery_leaves_no_usable_token_and_names_the_step() {
    let rig = provision_rig(true);
    // A file where the daemon's directory belongs: the delivery cannot write.
    std::fs::write(rig.dir.path().join("managed"), b"in the way").unwrap();
    let error = run(&rig, "box-1", host()).await.unwrap_err();
    assert_eq!(reason(error), "delivery_failed");
    assert_eq!(states(&rig), [EnrollmentState::Revoked]);
    let rows = with_enrollment(
        Some(Arc::clone(&rig.service)),
        Some(Arc::clone(rig.provisioner.log())),
        Vec::new(),
        now(),
    )
    .await
    .unwrap();
    let view = rows[0].enrollment.as_ref().unwrap();
    assert_eq!(
        (rows[0].id.as_str(), view.state.as_str()),
        ("box-1", "delivery_failed")
    );
    assert_eq!(view.step.as_deref(), Some("token"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_retry_replaces_both_files_and_revokes_the_unused_token_first() {
    let rig = provision_rig(true);
    run(&rig, "box-1", host()).await.unwrap();
    let (config, token) = files(&rig, "box-1");
    let first = std::fs::read_to_string(&token).unwrap();
    std::fs::write(&config, "stale").unwrap();
    run(&rig, "box-1", host()).await.unwrap();
    let second = std::fs::read_to_string(&token).unwrap();
    assert_ne!(first, second, "the token file holds the new token");
    assert!(std::fs::read_to_string(&config)
        .unwrap()
        .contains("[orchestrator]"));
    let mut seen = states(&rig);
    seen.sort_by_key(|state| *state == EnrollmentState::Pending);
    assert_eq!(seen, [EnrollmentState::Revoked, EnrollmentState::Pending]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_audit_entry_names_actor_daemon_kind_and_outcome_and_never_the_token() {
    let rig = provision_rig(true);
    run(&rig, "box-1", host()).await.unwrap();
    let secret = std::fs::read_to_string(files(&rig, "box-1").1).unwrap();
    let rows = rig.audit.recent(10, None).unwrap();
    let entry = rows
        .iter()
        .find(|row| row.action == "daemon.provisioned")
        .expect("a provisioning entry");
    assert_eq!(
        (
            entry.actor.as_str(),
            entry.target.as_str(),
            entry.detail.as_str()
        ),
        ("client:owner", "box-1", "kind=host outcome=delivered")
    );
    assert!(!format!("{rows:?}").contains(&secret));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provisioned_daemon_not_linked_yet_is_listed_pending() {
    let rig = provision_rig(true);
    let done = run(&rig, "box-1", host()).await.unwrap();
    let rows = with_enrollment(
        Some(Arc::clone(&rig.service)),
        Some(Arc::clone(rig.provisioner.log())),
        Vec::new(),
        now(),
    )
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    let view = rows[0].enrollment.as_ref().unwrap();
    assert_eq!(view.state, "pending");
    assert_eq!(view.expires_at, Some(done.expires_at));
}
