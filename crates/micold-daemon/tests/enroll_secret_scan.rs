//! SC-005, FR-004 (#1729): after a token is created, nothing the orchestrator says contains it, and
//! nothing says a private key: not the lists, not the HTTP replies, not the audit rows, not the
//! captured log lines, not what `micold-daemon enroll` prints.

use std::io::Write;
use std::sync::{Arc, Mutex};

use micold_core::orchestrator::enroll::{CreateToken, TOKEN_PREFIX};
use micold_core::orchestrator::AuditStore as _;
use micold_daemon::enroll::{config_snippet, enroll, EnrollArgs};

#[path = "support/enroll_rig.rs"]
mod enroll_rig;
use enroll_rig::{csr, rig};
#[path = "support/provision_rig.rs"]
mod provision_rig;

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

/// The process's one log capture: every test's lines land in it.
fn captured_logs() -> Captured {
    static LOGS: std::sync::OnceLock<Captured> = std::sync::OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = Captured::default();
        tracing::subscriber::set_global_default(
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::TRACE)
                .with_ansi(false)
                .with_writer(logs.clone())
                .finish(),
        )
        .unwrap();
        logs
    })
    .clone()
}

fn assert_clean(what: &str, text: &str, secret: &str) {
    assert!(!text.contains(secret), "{what} holds the token: {text}");
    assert!(!text.contains(TOKEN_PREFIX), "{what} holds a token: {text}");
    assert!(!text.contains("PRIVATE KEY"), "{what} holds a private key");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_after_create_holds_a_token_or_a_private_key() {
    let logs = captured_logs();
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let created = rig
        .service
        .create(&rig.owner, &CreateToken::default(), enroll_rig::now())
        .unwrap();
    let secret = created.token.clone();
    // The create reply is the one place the secret is; everything below is after it.
    let mut seen = vec![format!("{:?}", rig.service.list().unwrap())];

    // Refusals first, then the daemon's own enroll, then a replay of the spent token.
    seen.push(rig.enroll(&secret, "not a csr").await.1);
    seen.push(rig.enroll("mce_unknown_token_value", &csr(None)).await.1);
    let token_file = dir.path().join("token");
    std::fs::write(&token_file, &secret).unwrap();
    let flags = [
        "--token-file".to_owned(),
        token_file.display().to_string(),
        "--enroll-url".to_owned(),
        format!("https://127.0.0.1:{}/v1/enroll", rig.addr.port()),
        "--ca-sha256".to_owned(),
        rig.ca_sha256.clone(),
    ];
    let flags: Vec<std::ffi::OsString> = flags.iter().map(Into::into).collect();
    let args = EnrollArgs::parse(&flags, dir.path()).unwrap();
    let enrolled = enroll(&args).await.unwrap();
    seen.push(config_snippet(&args, &enrolled));
    seen.push(rig.enroll(&secret, &csr(None)).await.1);
    seen.push(format!("{:?}", rig.service.list().unwrap()));

    let audit = format!("{:?}", rig.audit.recent(100, None).unwrap());
    assert!(
        audit.contains("enrollment.created") && audit.contains("daemon.enrolled"),
        "{audit}"
    );
    seen.push(audit);
    let log = String::from_utf8_lossy(&logs.0.lock().unwrap()).into_owned();
    assert!(
        log.contains("daemon enrolled"),
        "the scan reads real log lines: {log}"
    );
    seen.push(log);
    for (index, text) in seen.iter().enumerate() {
        assert_clean(&format!("output {index}"), text, &secret);
    }
    // The CA key file is the one place a private key is, and it is not among the outputs.
    let key_dir = rig.data.path().join("ca");
    assert!(std::fs::read_to_string(key_dir.join("ca.key"))
        .unwrap()
        .contains("PRIVATE KEY"));
    assert!(!std::fs::read_to_string(key_dir.join("ca.crt"))
        .unwrap()
        .contains("PRIVATE KEY"));
}

/// SC-003 (#1731): provisioning, a failed delivery included, leaves the token in the delivered
/// file only: not in the client reply, the audit rows, the token list, the captured log lines or
/// the refusal a failed delivery returns.
#[tokio::test(flavor = "multi_thread")]
async fn provisioning_leaves_the_token_in_the_delivered_file_only() {
    use micold_core::client_api::messages::ProvisionPlacement;
    use micold_daemon::orchestrator::provision_api::{provision, Request};
    let logs = captured_logs();
    let rig = provision_rig::provision_rig(true);
    let host = || ProvisionPlacement {
        kind: "host".into(),
        ssh_target: None,
        runtime: None,
        container: None,
        context: None,
        namespace: None,
    };
    let ask = |id: &str| Request {
        daemon_id: id.into(),
        placement: host(),
        ttl_seconds: None,
    };
    let now = provision_rig::now();
    let done = provision(
        Arc::clone(&rig.service),
        &rig.provisioner,
        "client:owner",
        ask("box-1"),
        now,
    )
    .await
    .unwrap();
    let secret =
        std::fs::read_to_string(rig.dir.path().join("managed/box-1/secrets/enroll.token")).unwrap();
    let mut seen = vec![serde_json::to_string(&done).unwrap()];
    // A delivery that fails: a file stands where the next daemon's directory belongs.
    std::fs::write(rig.dir.path().join("managed/box-2"), b"in the way").unwrap();
    let refused = provision(
        Arc::clone(&rig.service),
        &rig.provisioner,
        "client:owner",
        ask("box-2"),
        now,
    )
    .await
    .unwrap_err();
    seen.push(format!("{refused:?}"));
    seen.push(format!("{:?}", rig.service.list().unwrap()));
    seen.push(format!("{:?}", rig.audit.recent(100, None).unwrap()));
    let log = String::from_utf8_lossy(&logs.0.lock().unwrap()).into_owned();
    seen.push(log);
    for (index, text) in seen.iter().enumerate() {
        assert_clean(&format!("output {index}"), text, &secret);
    }
}
