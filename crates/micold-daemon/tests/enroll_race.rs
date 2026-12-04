//! SC-004 (#1729, FR-007): 100 concurrent presentations of one enrollment token enroll exactly one
//! daemon, on SQLite and on PostgreSQL, through the real SQL store.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::sync::{Arc, Barrier};

use micold_core::orchestrator::ca::{BuiltinCa, CertLifetime};
use micold_core::orchestrator::enroll::{
    CreateToken, EnrollError, EnrollRefusal, EnrollmentService,
};
use micold_core::orchestrator::{TenantId, UserId};
use rcgen::{CertificateParams, KeyPair, PKCS_ECDSA_P256_SHA256};
use store_support::{FullBackend, PostgresBackend, SqliteBackend};

const NOW: u64 = 1_800_000_000;
const RACERS: usize = 100;

fn csr() -> String {
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
    CertificateParams::new(Vec::<String>::new())
        .unwrap()
        .serialize_request(&key)
        .unwrap()
        .pem()
        .unwrap()
}

fn race(backend: &impl FullBackend) {
    let tenant = TenantId::new(None);
    let service = Arc::new(EnrollmentService::new(
        tenant.clone(),
        backend.auth(&tenant).into(),
        backend.audit(&tenant).into(),
        Arc::new(BuiltinCa::generate(NOW).unwrap().0),
        CertLifetime::default(),
    ));
    let owner = UserId::new("owner").unwrap();
    let created = service
        .create(&owner, &CreateToken::default(), NOW)
        .unwrap();
    let barrier = Arc::new(Barrier::new(RACERS));
    let threads: Vec<_> = (0..RACERS)
        .map(|_| {
            let (service, barrier, token, csr) = (
                Arc::clone(&service),
                Arc::clone(&barrier),
                created.token.clone(),
                csr(),
            );
            std::thread::spawn(move || {
                barrier.wait();
                service.enroll(&token, csr.as_bytes(), NOW + 1)
            })
        })
        .collect();
    let outcomes: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    let wins = outcomes.iter().filter(|o| o.is_ok()).count();
    assert_eq!(wins, 1, "exactly one enrolls");
    for outcome in outcomes.iter().filter(|o| o.is_err()) {
        assert_eq!(
            outcome.as_ref().unwrap_err(),
            &EnrollError::Refused(EnrollRefusal::TokenSpent)
        );
    }
    assert_eq!(backend.auth(&tenant).enrolled_daemons().unwrap().len(), 1);
}

#[test]
fn a_hundred_concurrent_redeems_of_one_token_on_sqlite_enroll_exactly_one() {
    race(&SqliteBackend::new());
}

#[test]
#[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
fn a_hundred_concurrent_redeems_of_one_token_on_postgres_enroll_exactly_one() {
    let Some(backend) = PostgresBackend::new() else {
        return;
    };
    race(&backend);
}
