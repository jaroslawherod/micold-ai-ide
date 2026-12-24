//! The orchestrator's pure rules (#1724): the daemon registry, the link announcement and what a
//! listing carries. No socket, no clock and no runtime here: every time is passed in, so the rules
//! are tested exactly. The daemon crate (`micold-daemon::orchestrator`) wires them to a socket.

pub mod access;
pub mod announce;
pub mod audit;
pub mod auth;
pub mod backend;
pub mod board;
pub mod briefing;
pub mod ca;
pub mod cert_identity;
pub mod child_state;
pub mod coordinator;
pub mod coordinator_pod;
pub mod dial;
pub mod enroll;
pub mod facts;
pub mod flow;
pub mod kanban;
pub mod limits;
pub mod list_merge;
pub mod liveness;
pub mod message;
pub mod metrics;
pub mod placement;
pub mod places;
pub mod pr_monitor;
pub mod provisioning;
pub mod queue;
pub mod ratelimit;
pub mod record;
pub mod redact;
pub mod registry;
pub mod repository;
pub mod resume;
pub mod revocation;
pub mod role_prompt;
pub mod route;
pub mod signin;
pub mod store;
pub mod token;
pub mod unit;
pub mod unit_ladder;
pub mod unsaved;
pub mod users;
pub mod worker_pod;
pub mod workspace;

pub use announce::{
    decode_first_frame, encode_announcement, refusal_message, FirstFrame, LinkAnnouncement,
    LinkQuery, LinkVerdict, RefuseReason, MAX_PREAMBLE_FRAME,
};
pub use audit::{AuditEntry, AuditStore, MemoryAuditStore, NewAuditEntry, MAX_DETAIL_BYTES};
pub use auth::{
    AuthStore, Bootstrap, CertSerial, ClaimError, EnrolledDaemon, EnrollmentRow, EnrollmentState,
    GuardError, Identity, Invite, LocalLink, MemoryAuthStore, NewEnrollment, NewInvite, NewUser,
    Provider, RedeemError, RedeemRefusal, Redemption, RefreshToken, ResetError, Revocation,
    RevokedCert, Role, TokenHash, UnlinkError, User, UserId,
};
pub use backend::{choose_store, BindScope, MissingDatabase, StoreChoice};
pub use briefing::{ledger_mirror, AreaFate, Briefing};
pub use cert_identity::{
    check_link_certificate, identity_of, CertIdentity, CertificateRefusal, IdentityError,
};
pub use coordinator::{
    unix_now, validate_projects, validate_set, CoordinatorError, CoordinatorRecord, NewCoordinator,
    ProjectChange, MAX_NAME_BYTES, MAX_PROJECTS,
};
pub use dial::{jittered, LinkStatus, RetryPolicy, TlsFailure};
pub use liveness::Heartbeat;
pub use record::{DaemonRecord, Health, OwnerId, TenantId, UNOWNED};
pub use registry::{
    Claim, ClaimFailure, ConfirmRefused, Confirmed, Forgotten, LinkAction, LinkToken, Registry,
    Snapshot,
};
pub use resume::{
    Accept, Backlog, BacklogBound, ConnPosition, ConnResume, Gap, Receiver, Replay, ACK_EVERY,
    ACK_INTERVAL, RESUME_WINDOW,
};
pub use revocation::{NoRevocations, RevocationSource};
pub use store::{
    CoordinatorStore, JsonRegistryStore, MemoryCoordinatorStore, MemoryRegistryStore,
    MemoryUnitStore, RegistrySaver, RegistryStore, SchemaError, StoreError, UnitStore,
};
pub use unit::{
    CoordinatorId, NewUnit, Parking, StoredUnit, UnitError, UnitId, UnitRecord, UnitState,
    UnitWorkspace, IMPLICIT_COORDINATOR,
};

/// The tenant a daemon that announces none belongs to.
pub const DEFAULT_TENANT: &str = "default";
