//! The CA's files (#1729, FR-004, research R3): created on the first start with owner-only modes,
//! loaded unchanged on the next, the server certificate reissued in the last third of its life.

// unix-only: asserts the 0600 and 0700 file modes through `std::os::unix::fs::PermissionsExt`.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::time::Duration;

use micold_core::access::ca::{CertLifetime, CertificateAuthority};
use micold_orchestrator::access::ca_files::{ca_dir, load_or_create};

const NOW: u64 = 1_800_000_000;
const HOUR: u64 = 3_600;

fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn lifetime() -> CertLifetime {
    CertLifetime::new(Duration::from_secs(3 * HOUR)).unwrap()
}

#[test]
fn the_first_start_creates_the_ca_directory_0700_with_a_0600_key_and_a_certificate() {
    let data = tempfile::tempdir().unwrap();
    let material = load_or_create(data.path(), "orch.example", lifetime(), NOW).unwrap();
    let dir = ca_dir(data.path());
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&dir.join("ca.key")), 0o600);
    assert_eq!(mode(&dir.join("server.key")), 0o600);
    let key = std::fs::read_to_string(dir.join("ca.key")).unwrap();
    assert!(key.contains("PRIVATE KEY"));
    let cert = std::fs::read_to_string(dir.join("ca.crt")).unwrap();
    assert_eq!(cert, material.ca.ca_certificate());
    assert!(!cert.contains("PRIVATE KEY"));
    assert_eq!(material.ca.fingerprint().len(), 64);
}

#[test]
fn the_second_start_loads_the_same_ca() {
    let data = tempfile::tempdir().unwrap();
    let first = load_or_create(data.path(), "orch.example", lifetime(), NOW).unwrap();
    let second = load_or_create(data.path(), "orch.example", lifetime(), NOW + 60).unwrap();
    assert_eq!(first.ca.fingerprint(), second.ca.fingerprint());
    assert_eq!(
        first.server_chain_pem, second.server_chain_pem,
        "not yet due"
    );
}

#[test]
fn the_server_certificate_is_reissued_within_the_last_third_of_its_lifetime_only() {
    let data = tempfile::tempdir().unwrap();
    let first = load_or_create(data.path(), "orch.example", lifetime(), NOW).unwrap();
    let before = load_or_create(
        data.path(),
        "orch.example",
        lifetime(),
        NOW + 2 * HOUR - 300,
    )
    .unwrap();
    assert_eq!(first.server_chain_pem, before.server_chain_pem);
    let after = load_or_create(
        data.path(),
        "orch.example",
        lifetime(),
        NOW + 2 * HOUR + 300,
    )
    .unwrap();
    assert_ne!(first.server_chain_pem, after.server_chain_pem);
    assert_eq!(first.ca.fingerprint(), after.ca.fingerprint());
}

#[test]
fn a_changed_host_gets_a_new_server_certificate() {
    let data = tempfile::tempdir().unwrap();
    let first = load_or_create(data.path(), "orch.example", lifetime(), NOW).unwrap();
    let moved = load_or_create(data.path(), "other.example", lifetime(), NOW + 1).unwrap();
    assert_ne!(first.server_chain_pem, moved.server_chain_pem);
}

#[test]
fn a_lone_ca_certificate_is_refused_not_replaced() {
    let data = tempfile::tempdir().unwrap();
    load_or_create(data.path(), "orch.example", lifetime(), NOW).unwrap();
    std::fs::remove_file(ca_dir(data.path()).join("ca.key")).unwrap();
    let error = load_or_create(data.path(), "orch.example", lifetime(), NOW).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("admin-guide/kubernetes-install.md"),
        "{error}"
    );
}
