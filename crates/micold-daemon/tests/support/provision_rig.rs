//! An enrollment service with endpoints and a provisioner over a temporary directory (#1731).

#![allow(dead_code)] // each test file uses part of it

use std::sync::Arc;

use micold_core::orchestrator::audit::MemoryAuditStore;
use micold_core::orchestrator::ca::{BuiltinCa, CertLifetime};
use micold_core::orchestrator::enroll::{Endpoints, EnrollmentService};
use micold_core::orchestrator::{MemoryAuthStore, TenantId};
use micold_daemon::orchestrator::provision_api::Provisioner;

pub const URL: &str = "https://orch.example:8443";
pub const ENROLL_URL: &str = "https://orch.example:8443/v1/enroll";

pub struct ProvisionRig {
    pub service: Arc<EnrollmentService>,
    pub audit: MemoryAuditStore,
    pub provisioner: Provisioner,
    pub dir: tempfile::TempDir,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// A service with a fresh CA; `endpoints` false leaves it without an enrollment address.
pub fn provision_rig(endpoints: bool) -> ProvisionRig {
    let tenant = TenantId::default();
    let audit = MemoryAuditStore::new(tenant.clone());
    let (ca, _key) = BuiltinCa::generate(now()).unwrap();
    let mut service = EnrollmentService::new(
        tenant.clone(),
        Arc::new(MemoryAuthStore::new(tenant)),
        Arc::new(audit.clone()),
        Arc::new(ca),
        CertLifetime::default(),
    );
    if endpoints {
        service = service.with_endpoints(Endpoints {
            url: URL.into(),
            enroll_url: ENROLL_URL.into(),
        });
    }
    let dir = tempfile::tempdir().unwrap();
    ProvisionRig {
        service: Arc::new(service),
        audit,
        provisioner: Provisioner::new(dir.path().join("managed")),
        dir,
    }
}
