//! The enrollment token of a provisioned daemon (#1957, T018): minted for one daemon id, single
//! use, revoked when unused.

// `pub(crate)`: `provisioned_store.rs` builds its enrollment service from the same rig.
#[path = "support/enroll_rig.rs"]
pub(crate) mod enroll_rig;

use std::sync::Arc;

use enroll_rig::{csr, now, rig};
use micold_core::access::enroll::Endpoints;
use micold_orchestrator::fleet::provisioning::{EnrollmentMinter, MintError, ServiceMinter};

#[tokio::test(flavor = "multi_thread")]
async fn a_minted_token_enrolls_its_daemon_once_and_no_other() {
    let rig = rig().await;
    let minter = ServiceMinter::new(
        Arc::clone(&rig.service),
        Endpoints {
            url: "https://orch.test".into(),
            enroll_url: "https://orch.test/v1/enroll".into(),
        },
        rig.owner.clone(),
        Arc::new(now),
    );
    let grant = minter.mint("d1").await.unwrap();
    assert!(!minter.enrolled("d1").await, "a token alone enrolls nobody");
    assert_eq!(grant.enroll_url, "https://orch.test/v1/enroll");
    assert_eq!(grant.ca_sha256, rig.ca_sha256);
    let token = grant.token.expose().clone();

    // Another daemon's id is refused and the token is still good for its own.
    assert!(rig
        .service
        .enroll(&token, csr(Some("d2")).as_bytes(), now())
        .is_err());
    let enrolled = rig
        .service
        .enroll(&token, csr(Some("d1")).as_bytes(), now())
        .unwrap();
    assert_eq!(enrolled.daemon_id.as_str(), "d1");
    assert!(
        rig.service
            .enroll(&token, csr(Some("d1")).as_bytes(), now())
            .is_err(),
        "single use"
    );
    // #3074 T006: enrolled, also before its first link; its volume is not given up from here on.
    assert!(minter.enrolled("d1").await);
    assert!(!minter.enrolled("d2").await);
    // #2460 M1 C2: the enrolled daemon needs no new token; a start after a stop runs without one.
    assert_eq!(minter.mint("d1").await.err(), Some(MintError::Enrolled));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_mint_and_a_revoke_leave_no_usable_token() {
    let rig = rig().await;
    let minter = ServiceMinter::new(
        Arc::clone(&rig.service),
        Endpoints {
            url: "u".into(),
            enroll_url: "e".into(),
        },
        rig.owner.clone(),
        Arc::new(now),
    );
    let first = minter.mint("d1").await.unwrap().token.expose().clone();
    let second = minter.mint("d1").await.unwrap().token.expose().clone();
    assert_ne!(first, second);
    assert!(rig
        .service
        .enroll(&first, csr(Some("d1")).as_bytes(), now())
        .is_err());
    minter.revoke_unused("d1").await;
    assert!(rig
        .service
        .enroll(&second, csr(Some("d1")).as_bytes(), now())
        .is_err());
    assert!(minter.mint("bad id").await.is_err());
    assert!(minter.enrolled("bad id").await, "not known counts as yes");
}
