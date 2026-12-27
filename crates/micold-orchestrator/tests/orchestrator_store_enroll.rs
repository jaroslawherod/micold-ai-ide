//! The enrollment CA's store operations (#1729, FR-005..FR-009, FR-013): the same cases on the
//! in-memory store, SQLite and PostgreSQL, so the implementations behave alike through `AuthStore`.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use micold_core::access::auth::{
    AuthStore, CertSerial, EnrollmentState, NewEnrollment, RedeemError, RedeemRefusal, Redemption,
    RenewedFrom, TokenHash,
};
use micold_core::fleet::record::TenantId;
use micold_core::platform::protocol::routing::WireDaemonId;
use store_support::{FullBackend, MemoryBackend, PostgresBackend, SqliteBackend};

const T: u64 = 1_000;

fn tenant() -> TenantId {
    TenantId::new(None)
}

fn wire(id: &str) -> WireDaemonId {
    WireDaemonId::new(id).unwrap()
}

fn serial(text: &str) -> CertSerial {
    CertSerial::new(text).unwrap()
}

fn hash(token: &str) -> TokenHash {
    TokenHash::hash_of(token)
}

fn enrollment(token: &str, expires_at: u64) -> NewEnrollment {
    NewEnrollment {
        token_hash: hash(token),
        token_id: format!("id-{token}"),
        label: Some(format!("label {token}")),
        bound_daemon_id: None,
        created_by: None,
        created_at: T,
        expires_at,
    }
}

fn redemption(daemon: &str, serial_hex: &str) -> Redemption {
    Redemption {
        daemon: wire(daemon),
        serial: serial(serial_hex),
        issued_at: T,
        expires_at: T + 500,
    }
}

fn enrollments_list_newest_first_with_label_state_and_no_hash(backend: &mut impl FullBackend) {
    let auth = backend.auth(&tenant());
    let mut later = enrollment("b", T + 100);
    later.created_at = T + 5;
    auth.create_enrollment(&enrollment("a", T + 100)).unwrap();
    auth.create_enrollment(&later).unwrap();
    assert!(auth.create_enrollment(&enrollment("a", T + 100)).is_err());
    let mut same_id = enrollment("c", T + 100);
    same_id.token_id = "id-a".to_owned();
    assert!(
        auth.create_enrollment(&same_id).is_err(),
        "token ids are unique"
    );
    let listed = auth.enrollments().unwrap();
    let ids: Vec<_> = listed.iter().map(|row| row.token_id.as_str()).collect();
    assert_eq!(ids, vec!["id-b", "id-a"]);
    assert_eq!(listed[1].label.as_deref(), Some("label a"));
    assert_eq!(listed[1].state(T + 1), EnrollmentState::Pending);
    assert_eq!(listed[1].state(T + 100), EnrollmentState::Expired);
}

fn a_redeem_spends_records_the_daemon_and_serial_and_survives_reopen(
    backend: &mut impl FullBackend,
) {
    let auth = backend.auth(&tenant());
    auth.create_enrollment(&enrollment("a", T + 100)).unwrap();
    auth.redeem_enrollment_issuing(&hash("a"), &redemption("box", "0a"), T + 3)
        .unwrap();
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&tenant());
    let row = auth.enrollment_by_hash(&hash("a")).unwrap().unwrap();
    assert_eq!(row.used_by_daemon, Some(wire("box")));
    assert_eq!(row.redeemed_at, Some(T + 3));
    let daemon = auth.enrolled_daemon(&wire("box")).unwrap().unwrap();
    assert_eq!(
        (
            daemon.token_id.as_str(),
            daemon.current_serial.as_str(),
            daemon.enrolled_at
        ),
        ("id-a", "0a", T + 3)
    );
    assert_eq!(daemon.current_expires_at, T + 500);
    assert_eq!(auth.enrolled_daemons().unwrap().len(), 1);
    assert_eq!(
        auth.redeem_enrollment_issuing(&hash("a"), &redemption("box2", "0b"), T + 4),
        Err(RedeemError::Refused(RedeemRefusal::Spent))
    );
    assert!(auth.enrolled_daemon(&wire("box2")).unwrap().is_none());
    assert!(!auth.is_revoked(&serial("0b")).unwrap());
}

fn unknown_expired_revoked_and_mismatched_redeems_are_refused_distinctly(
    backend: &mut impl FullBackend,
) {
    let auth = backend.auth(&tenant());
    auth.create_enrollment(&enrollment("old", T + 5)).unwrap();
    auth.create_enrollment(&enrollment("rev", T + 100)).unwrap();
    auth.revoke_enrollment("id-rev", T + 1).unwrap();
    let mut bound = enrollment("bound", T + 100);
    bound.bound_daemon_id = Some(wire("want"));
    auth.create_enrollment(&bound).unwrap();
    let attempt = |token: &str, daemon: &str, at: u64| {
        auth.redeem_enrollment_issuing(&hash(token), &redemption(daemon, "0a"), at)
    };
    let refused = |refusal| Err(RedeemError::Refused(refusal));
    assert_eq!(
        attempt("nope", "box", T + 1),
        refused(RedeemRefusal::Unknown)
    );
    assert_eq!(
        attempt("old", "box", T + 5),
        refused(RedeemRefusal::Expired)
    );
    assert_eq!(
        attempt("rev", "box", T + 2),
        refused(RedeemRefusal::Revoked)
    );
    assert_eq!(
        attempt("bound", "other", T + 2),
        refused(RedeemRefusal::IdMismatch)
    );
    assert!(auth.enrolled_daemons().unwrap().is_empty());
    let row = auth.enrollment_by_hash(&hash("bound")).unwrap().unwrap();
    assert_eq!(
        row.state(T + 2),
        EnrollmentState::Pending,
        "a refusal leaves the token unspent"
    );
    attempt("bound", "want", T + 3).unwrap();
}

fn revoking_a_token_is_idempotent_and_refused_once_redeemed(backend: &mut impl FullBackend) {
    let auth = backend.auth(&tenant());
    auth.create_enrollment(&enrollment("a", T + 100)).unwrap();
    auth.revoke_enrollment("id-a", T + 1).unwrap();
    auth.revoke_enrollment("id-a", T + 9).unwrap();
    assert_eq!(auth.enrollments().unwrap()[0].revoked_at, Some(T + 1));
    assert!(auth.revoke_enrollment("id-missing", T).is_err());
    auth.create_enrollment(&enrollment("b", T + 100)).unwrap();
    auth.redeem_enrollment_issuing(&hash("b"), &redemption("box", "0a"), T + 2)
        .unwrap();
    assert!(auth.revoke_enrollment("id-b", T + 3).is_err());
}

fn revoking_a_daemon_revokes_unexpired_serials_and_blocks_renewal(backend: &mut impl FullBackend) {
    let auth = backend.auth(&tenant());
    auth.create_enrollment(&enrollment("a", T + 100)).unwrap();
    auth.redeem_enrollment_issuing(&hash("a"), &redemption("box", "0a"), T + 1)
        .unwrap();
    // An older certificate that expired before the revocation.
    auth.record_serial(&serial("0b"), &wire("box"), T - 50, T + 10)
        .unwrap();
    auth.record_renewal(
        &wire("box"),
        RenewedFrom::Link(&serial("0a")),
        &serial("0c"),
        T + 100,
        T + 900,
    )
    .unwrap();
    let daemon = auth.enrolled_daemon(&wire("box")).unwrap().unwrap();
    assert_eq!(
        (daemon.current_serial.as_str(), daemon.current_expires_at),
        ("0c", T + 900)
    );
    let revoked = auth.revoke_daemon(&wire("box"), T + 200, "lost").unwrap();
    let names: Vec<_> = revoked.iter().map(CertSerial::as_str).collect();
    assert_eq!(names, vec!["0a", "0c"]);
    assert!(auth
        .revoke_daemon(&wire("box"), T + 300, "again")
        .unwrap()
        .is_empty());
    let daemon = auth.enrolled_daemon(&wire("box")).unwrap().unwrap();
    assert_eq!(
        (daemon.revoked_at, daemon.revoke_reason.as_deref()),
        (Some(T + 200), Some("lost"))
    );
    assert!(auth.is_revoked(&serial("0c")).unwrap());
    assert!(!auth.is_revoked(&serial("0b")).unwrap());
    assert!(auth
        .record_renewal(
            &wire("box"),
            RenewedFrom::Link(&serial("0c")),
            &serial("0d"),
            T + 400,
            T + 800
        )
        .is_err());
    assert!(auth.revoke_daemon(&wire("ghost"), T, "x").is_err());
    let polled = auth.revoked_since(T + 200).unwrap();
    assert_eq!(polled.len(), 2);
    assert_eq!(polled[0].daemon_id, Some(wire("box")));
    assert!(auth.revoked_since(T + 201).unwrap().is_empty());
}

/// #3064: which certificate a daemon may still hold is stored, so a restart does not forget it.
fn an_expired_certificate_is_followed_until_a_link_shows_the_newest(
    backend: &mut impl FullBackend,
) {
    let auth = backend.auth(&tenant());
    auth.create_enrollment(&enrollment("a", T + 100)).unwrap();
    auth.redeem_enrollment_issuing(&hash("a"), &redemption("box", "0a"), T + 1)
        .unwrap();
    let id = wire("box");
    let renew = |auth: &dyn AuthStore, from: RenewedFrom<'_>, to: &str| {
        auth.record_renewal(&id, from, &serial(to), T + 600, T + 900)
    };
    let state = |auth: &dyn AuthStore| {
        let row = auth.enrolled_daemon(&id).unwrap().unwrap();
        let previous = row.previous_serial.map(|s| s.as_str().to_owned());
        (
            row.current_serial.as_str().to_owned(),
            previous,
            row.returned_at,
        )
    };
    let is = |now: &str, before: Option<&str>, at| (now.to_owned(), before.map(str::to_owned), at);
    assert_eq!(state(&*auth), is("0a", None, None));
    renew(&*auth, RenewedFrom::Link(&serial("0a")), "0b").unwrap();
    assert_eq!(state(&*auth), is("0b", Some("0a"), None));
    renew(&*auth, RenewedFrom::Expired(&serial("0a")), "0c").unwrap();
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&tenant());
    assert_eq!(state(&*auth), is("0c", Some("0a"), Some(T + 600)));
    assert!(renew(&*auth, RenewedFrom::Expired(&serial("0b")), "0d").is_err());
    auth.record_shown(&id, &serial("0a")).unwrap();
    assert_eq!(state(&*auth), is("0c", Some("0a"), Some(T + 600)));
    auth.record_shown(&id, &serial("0c")).unwrap();
    assert_eq!(state(&*auth), is("0c", None, None));
    assert!(renew(&*auth, RenewedFrom::Expired(&serial("0a")), "0d").is_err());
    renew(&*auth, RenewedFrom::Expired(&serial("0c")), "0d").unwrap();
}

fn tenants_do_not_see_each_others_enrollments_or_daemons(backend: &mut impl FullBackend) {
    let (acme, beta) = (TenantId::new(Some("acme")), TenantId::new(Some("beta")));
    let (a, b) = (backend.auth(&acme), backend.auth(&beta));
    a.create_enrollment(&enrollment("a", T + 100)).unwrap();
    a.redeem_enrollment_issuing(&hash("a"), &redemption("box", "0a"), T + 1)
        .unwrap();
    assert!(b.enrollments().unwrap().is_empty());
    assert!(b.enrolled_daemon(&wire("box")).unwrap().is_none());
    assert_eq!(
        b.redeem_enrollment_issuing(&hash("a"), &redemption("box", "0a"), T + 2),
        Err(RedeemError::Refused(RedeemRefusal::Unknown))
    );
    // The same token id is a different token in another tenant.
    b.create_enrollment(&enrollment("a", T + 100)).unwrap();
}

macro_rules! cases {
    ($module:ident, $attr:tt, $make:expr) => {
        mod $module {
            use super::*;
            cases!(@each $attr, $make,
                enrollments_list_newest_first_with_label_state_and_no_hash,
                a_redeem_spends_records_the_daemon_and_serial_and_survives_reopen,
                unknown_expired_revoked_and_mismatched_redeems_are_refused_distinctly,
                revoking_a_token_is_idempotent_and_refused_once_redeemed,
                revoking_a_daemon_revokes_unexpired_serials_and_blocks_renewal,
                an_expired_certificate_is_followed_until_a_link_shows_the_newest,
                tenants_do_not_see_each_others_enrollments_or_daemons
            );
        }
    };
    (@each $attr:tt, $make:expr, $($case:ident),+) => {
        $(
            #[test]
            #$attr
            fn $case() {
                let Some(mut backend) = $make else { return };
                super::$case(&mut backend);
            }
        )+
    };
}

cases!(
    memory,
    [cfg_attr(any(), ignore)],
    Some(MemoryBackend::new())
);
cases!(
    sqlite,
    [cfg_attr(any(), ignore)],
    Some(SqliteBackend::new())
);
cases!(
    postgres,
    [cfg_attr(
        not(micold_postgres),
        ignore = "needs MICOLD_TEST_POSTGRES_URL"
    )],
    PostgresBackend::new()
);
