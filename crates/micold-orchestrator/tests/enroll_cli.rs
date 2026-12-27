//! `micold-daemon enroll` against a real enrollment endpoint on loopback (#1729, FR-003, FR-010,
//! FR-017, SC-006): the key is made and kept locally (0600), only a CSR and the token are sent, the
//! server must be the pinned CA (a file, or a fingerprint checked against the reply), and a
//! refusal leaves no file and the token unspent.

// unix-only: asserts the 0600 key file mode through `std::os::unix::fs::PermissionsExt`.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use micold_core::access::auth::EnrollmentState;
use micold_core::access::enroll::CreateToken;
use micold_daemon::access::enroll::{config_snippet, enroll, request_body, EnrollArgs};
use x509_parser::prelude::{FromDer, X509Certificate};

#[path = "support/enroll_rig.rs"]
mod enroll_rig;
use enroll_rig::{rig, Rig};

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// Arguments enrolling `rig` with a token file in `dir`.
fn args(rig: &Rig, dir: &Path, token: &str, pin: Pin<'_>) -> EnrollArgs {
    let token_file = dir.join("token");
    std::fs::write(&token_file, format!("{token}\n")).unwrap();
    let (ca_file, ca_sha256) = match pin {
        Pin::File(path) => (Some(path.to_path_buf()), None),
        Pin::Fingerprint(hash) => (None, Some(hash.to_owned())),
    };
    let strings = |pairs: &[(&str, String)]| -> Vec<std::ffi::OsString> {
        pairs
            .iter()
            .flat_map(|(flag, value)| [(*flag).into(), value.into()])
            .collect()
    };
    let mut flags = vec![
        ("--token-file", token_file.display().to_string()),
        (
            "--enroll-url",
            format!("https://127.0.0.1:{}/v1/enroll", rig.addr.port()),
        ),
    ];
    if let Some(file) = &ca_file {
        flags.push(("--ca-file", file.display().to_string()));
    }
    if let Some(hash) = &ca_sha256 {
        flags.push(("--ca-sha256", hash.clone()));
    }
    EnrollArgs::parse(&strings(&flags), &dir.join("out")).unwrap()
}

enum Pin<'a> {
    File(&'a Path),
    Fingerprint(&'a str),
}

fn ca_file(rig: &Rig, dir: &Path) -> std::path::PathBuf {
    let path = dir.join("pinned-ca.crt");
    std::fs::write(&path, &rig.ca_pem).unwrap();
    path
}

fn pending(rig: &Rig) -> bool {
    rig.service.list().unwrap()[0].state(enroll_rig::now()) == EnrollmentState::Pending
}

fn nothing_written(args: &EnrollArgs) {
    for path in [&args.key_file, &args.cert_file, &args.ca_out] {
        assert!(!path.exists(), "{} was written", path.display());
    }
}

#[tokio::test]
async fn enrolling_with_a_ca_file_writes_a_0600_key_and_a_certificate_for_that_key() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let token = rig.token(CreateToken::default());
    let ca = ca_file(&rig, dir.path());
    let args = args(&rig, dir.path(), &token, Pin::File(&ca));
    let enrolled = enroll(&args).await.unwrap();
    assert_eq!(mode(&args.key_file), 0o600);
    assert!(std::fs::read_to_string(&args.key_file)
        .unwrap()
        .contains("PRIVATE KEY"));
    let cert_pem = std::fs::read_to_string(&args.cert_file).unwrap();
    assert!(!cert_pem.contains("PRIVATE KEY"));
    let (_, pem) = x509_parser::pem::parse_x509_pem(cert_pem.as_bytes()).unwrap();
    let (_, cert) = X509Certificate::from_der(&pem.contents).unwrap();
    let san = format!(
        "{:?}",
        cert.subject_alternative_name().unwrap().unwrap().value
    );
    assert!(
        san.contains(&format!("urn:micold:daemon:{}", enrolled.daemon_id)),
        "{san}"
    );
    assert!(
        !args.ca_out.exists(),
        "a CA file was given: no copy is written"
    );
    assert_eq!(enrolled.ca_file, ca);
    let row = rig.service.list().unwrap().remove(0);
    assert_eq!(row.used_by_daemon.unwrap().as_str(), enrolled.daemon_id);
    let snippet = config_snippet(&args, &enrolled);
    assert!(
        snippet.contains("[orchestrator]") && snippet.contains("key_file"),
        "{snippet}"
    );
    assert!(
        snippet.contains(&format!("id = \"{}\"", enrolled.daemon_id))
            && snippet.contains("[daemon] table")
            && snippet.matches("\n[daemon]").count() == 0,
        "the snippet must tell the user to set [daemon] id, without a second [daemon] table: {snippet}"
    );
    assert!(!snippet.contains(&token) && !snippet.contains("PRIVATE KEY"));
}

#[tokio::test]
async fn a_fingerprint_alone_pins_the_ca_and_stores_the_ca_certificate_after_the_hash_check() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let token = rig.token(CreateToken::default());
    let args = args(&rig, dir.path(), &token, Pin::Fingerprint(&rig.ca_sha256));
    let enrolled = enroll(&args).await.unwrap();
    assert_eq!(enrolled.ca_file, args.ca_out);
    assert_eq!(std::fs::read_to_string(&args.ca_out).unwrap(), rig.ca_pem);
    assert_eq!(mode(&args.key_file), 0o600);
}

#[tokio::test]
async fn a_wrong_fingerprint_refuses_the_server_writes_nothing_and_leaves_the_token_unspent() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let token = rig.token(CreateToken::default());
    let args = args(&rig, dir.path(), &token, Pin::Fingerprint(&"0".repeat(64)));
    let error = enroll(&args).await.unwrap_err().to_string();
    assert!(error.contains("pinned"), "{error}");
    nothing_written(&args);
    assert!(pending(&rig), "the token never left the machine");
}

#[tokio::test]
async fn a_server_from_another_ca_is_refused_before_the_token_is_sent() {
    let (rig, other, dir) = (rig().await, rig().await, tempfile::tempdir().unwrap());
    let token = rig.token(CreateToken::default());
    let foreign_ca = ca_file(&other, dir.path());
    let args = args(&rig, dir.path(), &token, Pin::File(&foreign_ca));
    let error = enroll(&args).await.unwrap_err().to_string();
    assert!(error.contains("not verified"), "{error}");
    nothing_written(&args);
    assert!(pending(&rig));
}

#[tokio::test]
async fn a_refusal_writes_nothing_and_names_the_reason_not_the_token() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let ca = ca_file(&rig, dir.path());
    let args = args(&rig, dir.path(), "mce_NeverIssuedSecret", Pin::File(&ca));
    let error = enroll(&args).await.unwrap_err().to_string();
    assert!(error.contains("unknown_token"), "{error}");
    assert!(!error.contains("mce_NeverIssuedSecret"));
    nothing_written(&args);
}

#[test]
fn only_the_token_and_the_csr_are_in_the_request() {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let csr = rcgen::CertificateParams::new(Vec::<String>::new())
        .unwrap()
        .serialize_request(&key)
        .unwrap()
        .pem()
        .unwrap();
    let body = request_body("mce_t", &csr);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 2);
    assert!(json["csr_pem"]
        .as_str()
        .unwrap()
        .contains("CERTIFICATE REQUEST"));
    assert!(!body.contains("PRIVATE KEY"));
}

#[test]
fn the_arguments_need_a_token_file_an_url_and_a_ca_to_trust() {
    let parse = |list: &[&str]| {
        EnrollArgs::parse(
            &list
                .iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>(),
            Path::new("/d"),
        )
    };
    assert!(parse(&[
        "--enroll-url",
        "https://o:1",
        "--ca-sha256",
        &"a".repeat(64)
    ])
    .is_err());
    assert!(parse(&["--token-file", "/t", "--ca-sha256", &"a".repeat(64)]).is_err());
    let no_ca = parse(&["--token-file", "/t", "--enroll-url", "https://o:1"]).unwrap_err();
    assert!(no_ca.contains("--ca-file or --ca-sha256"), "{no_ca}");
    assert!(parse(&[
        "--token-file",
        "/t",
        "--enroll-url",
        "http://o",
        "--ca-sha256",
        &"a".repeat(64)
    ])
    .is_err());
    assert!(parse(&[
        "--token-file",
        "/t",
        "--enroll-url",
        "https://o",
        "--ca-sha256",
        "xyz"
    ])
    .is_err());
    let ok = parse(&[
        "--token-file",
        "/t",
        "--enroll-url",
        "https://o:1",
        "--ca-sha256",
        &"A".repeat(64),
    ])
    .unwrap();
    assert_eq!(ok.key_file, Path::new("/d/daemon.key"));
    assert_eq!(ok.ca_sha256.as_deref(), Some("a".repeat(64).as_str()));
}

#[test]
fn the_binary_exits_non_zero_with_a_usage_message_when_asked_nothing() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_micold-daemon"))
        .arg("enroll")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--token-file"));
}
