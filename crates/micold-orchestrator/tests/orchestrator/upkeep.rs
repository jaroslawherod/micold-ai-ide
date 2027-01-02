//! #3074: what the orchestrator does by itself for the daemons, in a real orchestrator over fake
//! instances. It makes the user's daemon and starts it again (T012, story 1), and forgets a daemon
//! that nobody saw for 30 days (T017, T018, story 3).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use micold_core::access::audit::{AuditStore as _, MemoryAuditStore};
use micold_core::access::auth::{MemoryAuthStore, Role, UserId};
use micold_core::access::ca::{BuiltinCa, CertLifetime, CertificateAuthority as _};
use micold_core::access::enroll::{CreateToken, EnrollmentService};
use micold_core::fleet::announce::LinkVerdict;
use micold_core::fleet::provisioning::settings::KubernetesSettings;
use micold_core::fleet::provisioning::{
    FailureCause, FailureRecord, KindSettings, ProvisionFailure, ProvisionKind, ProvisionState,
    StateKind, Step,
};
use micold_core::fleet::record::{DaemonRecord, TenantId};
use micold_core::fleet::store::{RegistryStore as _, StoreError};
use micold_core::fleet::upkeep::{CAUSE_VOLUME_REPLACED, FIRST_TRY_SECS, SETTLE_SECS, STALE_SECS};
use micold_core::platform::client_api::messages::{ProvisionedCoordinator, RequestBody};
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_core::platform::protocol::version::PROTOCOL_VERSION;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::fleet::provisioned_store::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_orchestrator::fleet::provisioning::{
    Behavior, CoordinatorOwners, FakeMinter, FakeProvisioner, LinkOutcomeSink, ProvisioningService,
    TargetState,
};
use micold_orchestrator::fleet::registry_store::SqlRegistryStore;
use micold_orchestrator::platform::runtime::{returning, Clock as _};
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};
use tokio::sync::Semaphore;

use crate::coordinator_pods::{create, read};
use crate::history::{ai_session, catalog};
use crate::support::{
    announcement, offline_after_drop, record_when, within, FakeDaemon, TestClock,
};
use crate::ws_support::{fast, Api};

/// When the orchestrators of these tests start.
const START: u64 = 1_700_000_000;
/// How often they look.
const LOOK: Duration = Duration::from_millis(20);
const DAY: u64 = 24 * 3600;

fn settings(image: &str) -> KindSettings {
    KindSettings::Kubernetes(KubernetesSettings {
        image: image.to_owned(),
        storage_size: "10Gi".to_owned(),
        storage_class: None,
        cpu_milli: 2000,
        cpu_limit_milli: None,
        memory_bytes: 4 << 30,
        memory_limit_bytes: None,
        allowed_secrets: Vec::new(),
        project_repo: None,
    })
}

/// Daemon `id` as `by` added it.
fn added(id: &str, by: &str) -> ProvisionedRow {
    ProvisionedRow::added(id.to_owned(), format!("name {id}"), settings("one"), by, 1)
}

/// The record of daemon `id`, offline since `last_seen`.
fn offline(id: &str, last_seen: u64) -> DaemonRecord {
    let kind = micold_core::platform::daemon_config::Kind::Kubernetes;
    let id = WireDaemonId::new(id).unwrap();
    let name = format!("name {id}");
    let mut record = DaemonRecord::new(id, kind, &name, PROTOCOL_VERSION, BTreeSet::new(), None);
    record.last_seen = last_seen;
    record
}

/// What an orchestrator starts on.
struct Given {
    dir: Arc<tempfile::TempDir>,
    fake: Arc<FakeProvisioner>,
    audit: MemoryAuditStore,
    enrollment: Arc<EnrollmentService>,
    /// The settings it makes the user's daemon with; `None`: it makes none.
    user_daemon: Option<KindSettings>,
    rows: Vec<ProvisionedRow>,
    records: Vec<DaemonRecord>,
    /// When it starts.
    at: u64,
}

impl Default for Given {
    fn default() -> Self {
        let tenant = TenantId::default();
        let (ca, key) = BuiltinCa::generate(START).unwrap();
        let ca = BuiltinCa::load(ca.ca_certificate(), &BuiltinCa::key_pem(&key)).unwrap();
        Self {
            dir: Arc::new(tempfile::tempdir().unwrap()),
            fake: FakeProvisioner::new(ProvisionKind::Kubernetes),
            audit: MemoryAuditStore::new(tenant.clone()),
            enrollment: Arc::new(EnrollmentService::new(
                tenant.clone(),
                Arc::new(MemoryAuthStore::new(tenant.clone())),
                Arc::new(MemoryAuditStore::new(tenant)),
                Arc::new(ca),
                CertLifetime::default(),
            )),
            user_daemon: Some(settings("one")),
            rows: Vec::new(),
            records: Vec::new(),
            at: START,
        }
    }
}

struct Rig {
    api: Api,
    service: Arc<ProvisioningService>,
    given: Given,
}

impl Rig {
    async fn start() -> Self {
        Self::with(Given::default()).await
    }

    async fn with(mut given: Given) -> Self {
        let made = Arc::new(OnceLock::new());
        let slot = Arc::clone(&made);
        let clock = TestClock::new(given.at);
        let wall = Arc::clone(&clock);
        let (rows, records) = (
            std::mem::take(&mut given.rows),
            std::mem::take(&mut given.records),
        );
        let (fake, audit) = (Arc::clone(&given.fake), Arc::new(given.audit.clone()));
        let enrollment = Arc::clone(&given.enrollment);
        let user_daemon = given.user_daemon.clone();
        let options = ApiOptions {
            upkeep_poll: LOOK,
            // A client that waits for the clock to go on reads nothing meanwhile.
            idle: Duration::from_secs(600),
            ..fast()
        };
        let dir = Arc::clone(&given.dir);
        let api = Api::start_provisioning_on(clock, dir, options, move |handle| {
            let store = SqlProvisionedStore::new(Arc::clone(handle), TenantId::default());
            // The stores block: off the runtime's thread.
            std::thread::scope(|s| {
                s.spawn(|| {
                    for row in &rows {
                        store.insert(row).unwrap();
                    }
                    if !records.is_empty() {
                        SqlRegistryStore::new(Arc::clone(handle))
                            .save(&records)
                            .unwrap();
                    }
                });
            });
            let service = Arc::new(ProvisioningService::new(
                Arc::new(store),
                vec![fake],
                FakeMinter::new(),
                Arc::new(LinkOutcomeSink::new()),
                audit,
                Arc::new(move || wall.wall_secs()),
            ));
            if let Some(settings) = user_daemon {
                service.set_user_daemon(settings);
            }
            let _ = slot.set(Arc::clone(&service));
            (service, Some(enrollment))
        })
        .await;
        let service = Arc::clone(made.get().expect("the orchestrator built its provisioning"));
        Self {
            api,
            service,
            given,
        }
    }

    /// Stopped as a process stops; what it leaves is what `edit` makes of what it started on.
    async fn restart(self, edit: impl FnOnce(&mut Given)) -> Self {
        self.api.stop().await;
        within("its starts end with it", self.service.supervisor().ended()).await;
        let mut given = self.given;
        edit(&mut given);
        Self::with(given).await
    }

    fn later(&self, seconds: u64) {
        self.api
            .orchestrator
            .clock
            .advance(Duration::from_secs(seconds));
    }

    async fn rows(&self) -> Vec<ProvisionedRow> {
        read(self.given.dir.path(), |db| {
            SqlProvisionedStore::new(db, TenantId::default())
                .list()
                .unwrap()
        })
        .await
    }

    /// The rows once `want` holds of them.
    async fn rows_when(&self, want: impl Fn(&[ProvisionedRow]) -> bool) -> Vec<ProvisionedRow> {
        within("the provisioned daemons", async {
            loop {
                let rows = self.rows().await;
                if want(&rows) {
                    return rows;
                }
                tokio::time::sleep(LOOK).await;
            }
        })
        .await
    }

    /// The only row, once it is in `state`.
    async fn only_in(&self, state: StateKind) -> ProvisionedRow {
        let rows = self
            .rows_when(|rows| rows.first().is_some_and(|row| row.state.kind() == state))
            .await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        rows.into_iter().next().unwrap()
    }

    /// What is audited so far, oldest first.
    fn trail(&self) -> Vec<(String, String, String, String)> {
        let mut entries = self.given.audit.recent(100, None).unwrap();
        entries.reverse();
        entries
            .into_iter()
            .map(|e| (e.actor, e.action, e.target, e.detail))
            .collect()
    }

    async fn listed(&self) -> BTreeSet<String> {
        let daemons = self.api.orchestrator.daemons().await;
        let ids = daemons.iter().map(|d| d["id"].as_str().unwrap().to_owned());
        ids.collect()
    }

    async fn listed_when(&self, want: &[&str]) {
        let want: BTreeSet<String> = want.iter().map(|id| (*id).to_owned()).collect();
        within("the listed daemons", async {
            while self.listed().await != want {
                tokio::time::sleep(LOOK).await;
            }
        })
        .await;
    }

    /// Still exactly `want` after a few looks.
    async fn stays_listed(&self, want: &[&str]) {
        some_looks().await;
        let want: BTreeSet<String> = want.iter().map(|id| (*id).to_owned()).collect();
        assert_eq!(self.listed().await, want);
    }

    async fn snapshot(&self) -> Value {
        let mut ws = self.api.client().await;
        let answer = ws.ask(json!({"id": 1, "type": "subscribe"})).await;
        answer["snapshot"].clone()
    }

    /// The snapshot once it lists one project and one session: a daemon's list is read as it links.
    async fn furnished(&self) -> Value {
        within("its project and its session", async {
            loop {
                let shown = self.snapshot().await;
                if [count(&shown, "projects"), count(&shown, "sessions")] == [1, 1] {
                    return shown;
                }
                tokio::time::sleep(LOOK * 10).await;
            }
        })
        .await
    }

    /// `daemon` has a certificate, and with `revoked` lost its access.
    async fn enrolled(&self, daemon: &str, revoked: bool) {
        let service = Arc::clone(&self.given.enrollment);
        let id = WireDaemonId::new(daemon).unwrap();
        tokio::task::spawn_blocking(move || {
            let owner = UserId::new("owner").unwrap();
            let bound = CreateToken {
                bound_daemon_id: Some(id.clone()),
                ..CreateToken::default()
            };
            let token = service.create(&owner, &bound, START).unwrap().token;
            let key = rcgen::KeyPair::generate().unwrap();
            let csr = rcgen::CertificateParams::default()
                .serialize_request(&key)
                .unwrap();
            let csr = csr.pem().unwrap();
            service.enroll(&token, csr.as_bytes(), START).unwrap();
            if revoked {
                service.revoke_daemon(&owner, &id, "lost", START).unwrap();
            }
        })
        .await
        .unwrap();
    }
}

/// How many of `of` the snapshot lists.
fn count(snapshot: &Value, of: &str) -> usize {
    snapshot[of].as_array().map_or(0, Vec::len)
}

/// A few of the loop's looks.
async fn some_looks() {
    tokio::time::sleep(LOOK * 15).await;
}

async fn run_sql(dir: &Path, sql: &'static str) {
    read(dir, move |db| {
        let done = db.block_on(async { sqlx::query(sql).execute(db.pool()).await });
        done.unwrap().unwrap();
    })
    .await;
}

fn never_links() -> Behavior {
    let failure = ProvisionFailure::new(Step::AwaitLink, FailureCause::LinkTimeout);
    Behavior::Fail(failure)
}

/// FR-007, FR-011, FR-014: a fresh install gets one daemon, made with the install's settings under
/// a name of its own, and started, with nobody asking.
#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_install_gets_one_running_daemon() {
    let rig = Rig::start().await;

    let row = rig.only_in(StateKind::Running).await;
    let digits = &row.id.strip_prefix("prov-").unwrap()[..4];
    assert_eq!(row.name, format!("daemon-{digits}"));
    assert_eq!(row.created_by, "orchestrator");
    assert_eq!(row.made_for, MadeFor::Owner);
    assert_eq!((row.settings, row.attempt), (settings("one"), 1));
    let entry = |action: &str, detail: &str| {
        let words = ["orchestrator", action, &row.id, detail];
        let [actor, action, target, detail] = words.map(str::to_owned);
        (actor, action, target, detail)
    };
    let trail = [
        entry("provision.add", "by itself: no user's daemon exists"),
        entry("provision.start", "by itself"),
    ];
    assert_eq!(rig.trail(), trail);

    some_looks().await;
    assert_eq!(rig.rows().await.len(), 1);
    assert_eq!(rig.given.fake.start_count(), 1);
    assert_eq!(rig.trail(), trail);
}

/// FR-010, story 1 scenario 9: a restart in the middle gives one daemon, and that one is started.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_while_it_is_made_gives_the_same_one() {
    let rig = Rig::start().await;
    rig.given
        .fake
        .default_behavior(Behavior::Gate(Arc::new(Semaphore::new(0))));
    let rig = rig
        .restart(|given| given.dir = Arc::new(tempfile::tempdir().unwrap()))
        .await;
    let starting = rig.only_in(StateKind::Starting).await;

    let rig = rig
        .restart(|given| given.fake.default_behavior(Behavior::Succeed))
        .await;
    let cut_off = rig.only_in(StateKind::Failed).await;
    assert_eq!(cut_off.id, starting.id);
    some_looks().await;
    let still = rig.only_in(StateKind::Failed).await;
    assert_eq!(still.attempt, 1, "not in the first minute");
    rig.later(FIRST_TRY_SECS + 1);
    let runs = rig.only_in(StateKind::Running).await;
    assert_eq!(runs.id, starting.id);
}

/// FR-010: a restart between the row and its start.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_was_made_and_not_started_is_started() {
    let rig = Rig::with(Given {
        rows: vec![added("prov-a", "orchestrator")],
        ..Given::default()
    })
    .await;
    assert_eq!(rig.only_in(StateKind::Running).await.id, "prov-a");
}

/// FR-009, FR-012: a daemon that a person added and did not start is left alone, and counts.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_a_person_added_and_did_not_start_is_left_alone() {
    let rig = Rig::with(Given {
        rows: vec![added("prov-a", "owner")],
        ..Given::default()
    })
    .await;
    some_looks().await;
    assert_eq!(rig.only_in(StateKind::Stopped).await.attempt, 0);
}

/// FR-011, FR-012, FR-014, story 1 scenario 4: a failed start is tried again, with the image the
/// install has by then, and the same failure is audited once.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_start_is_tried_again_with_what_is_configured_then() {
    let given = Given::default();
    given.fake.default_behavior(never_links());
    let rig = Rig::with(given).await;
    let row = rig.only_in(StateKind::Failed).await;
    rig.later(FIRST_TRY_SECS);
    for tries in 2..=4 {
        within("the next try", async {
            while rig.given.fake.start_count() < tries {
                tokio::time::sleep(LOOK).await;
                rig.later(60);
            }
        })
        .await;
    }
    let starts = |trail: Vec<(String, String, String, String)>| {
        let starts = trail.into_iter().filter(|e| e.1 == "provision.start");
        starts.map(|e| e.3).collect::<Vec<_>>()
    };
    let once = ["by itself", "by itself: failed: link_timeout"];
    assert_eq!(starts(rig.trail()), once);

    let rig = rig
        .restart(|given| {
            given.at = START + DAY;
            given.user_daemon = Some(settings("two"));
            given.fake.default_behavior(Behavior::Succeed);
        })
        .await;
    rig.later(FIRST_TRY_SECS + 1);
    let runs = rig.only_in(StateKind::Running).await;
    assert_eq!((runs.id, runs.settings), (row.id, settings("two")));
}

/// FR-008, FR-015, story 1 scenario 14: a daemon that can never link again is said to be lost, and
/// another one is made; its own row and volume stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_and_an_emptied_daemon_are_lost_and_another_is_made() {
    let mut running = added("prov-revoked", "owner");
    running.state = ProvisionState::Running;
    let mut emptied = running.clone();
    (emptied.id, emptied.name) = ("prov-emptied".into(), "emptied".into());
    let given = Given {
        rows: vec![running, emptied],
        ..Given::default()
    };
    let rig = Rig::with(given).await;
    some_looks().await;
    assert_eq!(rig.rows().await.len(), 2, "both may link again");
    let lost = |snapshot: &Value| -> Vec<String> {
        let rows = snapshot["provisioned"].as_array().unwrap().iter();
        let lost = rows.filter(|row| row["lost"] == true);
        lost.map(|row| row["id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(lost(&rig.snapshot().await).is_empty());

    rig.given
        .fake
        .target_of("prov-emptied", TargetState::Emptied);
    rig.enrolled("prov-revoked", true).await;
    let rows = rig.rows_when(|rows| rows.len() == 3).await;
    let made: Vec<_> = rows
        .iter()
        .filter(|row| row.created_by == "orchestrator")
        .collect();
    assert_eq!(made.len(), 1, "{rows:?}");
    // The feed takes the rows a moment after they are written.
    within("both are said to be lost", async {
        loop {
            let mut gone = lost(&rig.snapshot().await);
            gone.sort();
            if gone == ["prov-emptied", "prov-revoked"] {
                return;
            }
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    let calls = rig.given.fake.calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("remove")),
        "{calls:?}"
    );
}

/// #3156: what an upgrade finds: a daemon that runs an unsupported version, on a volume that holds no
/// certificate. It is replaced, its pod goes and its volume stays.
#[tokio::test(flavor = "multi_thread")]
async fn an_upgrade_over_a_mismatched_daemon_on_an_empty_volume_replaces_it() {
    let given = Given::default();
    given
        .fake
        .target_of("prov-mismatched", TargetState::Emptied);
    let rig = Rig::with(Given {
        rows: vec![mismatched("prov-mismatched")],
        ..given
    })
    .await;
    let rows = rig
        .rows_when(|rows| {
            rows.len() == 2 && rows.iter().any(|row| row.state.kind() == StateKind::Failed)
        })
        .await;
    let old = rows.iter().find(|row| row.id == "prov-mismatched").unwrap();
    assert!(
        matches!(&old.state, ProvisionState::Failed { failure } if failure.cause == CAUSE_VOLUME_REPLACED),
        "{old:?}"
    );
    within("its pod is stopped", async {
        while !rig
            .given
            .fake
            .calls()
            .iter()
            .any(|c| c == "stop prov-mismatched")
        {
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    let calls = rig.given.fake.calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("remove")),
        "{calls:?}"
    );
}

/// #3156: one that holds its certificate keeps its volume and is not replaced.
#[tokio::test(flavor = "multi_thread")]
async fn a_mismatched_daemon_with_its_certificate_is_not_replaced() {
    let given = Given {
        rows: vec![mismatched("prov-mismatched")],
        ..Given::default()
    };
    let rig = Rig::with(given).await;
    some_looks().await;
    let row = rig.only_in(StateKind::VersionMismatch).await;
    assert_eq!(row.id, "prov-mismatched");
    let calls = rig.given.fake.calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("stop")),
        "{calls:?}"
    );
}

/// #3156: the row says why before the pod goes: with a refused write the pod stays, so that a later look does both.
#[tokio::test(flavor = "multi_thread")]
async fn an_emptied_daemon_whose_row_cannot_be_written_keeps_its_pod_until_it_can() {
    let given = Given {
        rows: vec![mismatched("prov-mismatched")],
        ..Given::default()
    };
    let rig = Rig::with(given).await;
    let dir = rig.given.dir.path();
    let refuse = "CREATE TRIGGER refuse BEFORE UPDATE ON provisioned_daemons \
                  WHEN OLD.id = 'prov-mismatched' BEGIN SELECT RAISE(ABORT, 'refused'); END";
    run_sql(dir, refuse).await;
    rig.given
        .fake
        .target_of("prov-mismatched", TargetState::Emptied);
    some_looks().await;
    let calls = rig.given.fake.calls();
    assert!(
        !calls.iter().any(|call| call == "stop prov-mismatched"),
        "{calls:?}"
    );
    run_sql(dir, "DROP TRIGGER refuse").await;
    within("the row is written and the pod stopped", async {
        loop {
            let rows = rig.rows().await;
            let failed = rows
                .iter()
                .any(|r| r.id == "prov-mismatched" && r.state.kind() == StateKind::Failed);
            let calls = rig.given.fake.calls();
            if failed && calls.iter().any(|call| call == "stop prov-mismatched") {
                return;
            }
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
}

/// #3156: what a look saw may be over by the time the daemon is given up: the target is asked again.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_is_no_longer_emptied_is_not_given_up() {
    let given = Given {
        rows: vec![mismatched("prov-mismatched")],
        ..Given::default()
    };
    let rig = Rig::with(given).await;
    rig.service
        .supervisor()
        .give_up_emptied("prov-mismatched")
        .await;
    let row = rig.only_in(StateKind::VersionMismatch).await;
    assert_eq!(row.desired, Desired::Running);
    let calls = rig.given.fake.calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("stop")),
        "{calls:?}"
    );
}

/// Daemon `id`, made by the orchestrator, that linked running an unsupported version.
fn mismatched(id: &str) -> ProvisionedRow {
    let mut row = added(id, "orchestrator");
    row.state = ProvisionState::VersionMismatch {
        daemon_version: "0.1".to_owned(),
        supported: Vec::new(),
    };
    row.desired = Desired::Running;
    row
}

/// Nothing is made or started on a guess: the cluster does not say whether the volume is there.
#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_that_does_not_answer_changes_nothing() {
    let given = Given::default();
    given.fake.default_behavior(never_links());
    let rig = Rig::with(given).await;
    rig.only_in(StateKind::Failed).await;
    rig.given.fake.target_is(TargetState::Unknown);
    some_looks().await;
    rig.later(DAY);
    some_looks().await;
    assert_eq!(rig.given.fake.start_count(), 1);
    rig.given.fake.target_is(TargetState::Absent);
    within("it is tried again", async {
        while rig.given.fake.start_count() < 2 {
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_store_that_does_not_answer_changes_nothing() {
    let rig = Rig::with(Given {
        records: vec![offline("prov-old", START - STALE_SECS)],
        ..Given::default()
    })
    .await;
    rig.only_in(StateKind::Running).await;
    let dir = rig.given.dir.path();
    run_sql(dir, "ALTER TABLE provisioned_daemons RENAME TO away").await;
    some_looks().await;
    rig.later(DAY);
    rig.stays_listed(&["prov-old"]).await;
    run_sql(dir, "ALTER TABLE away RENAME TO provisioned_daemons").await;
    rig.listed_when(&[]).await;
    assert_eq!(rig.rows().await.len(), 1);
}

/// The coordinators' store, which answers from when it is told to: no daemon is a coordinator's.
struct Owners(AtomicBool);

impl CoordinatorOwners for Owners {
    fn owner_of(&self, _: &str) -> Result<Option<ProvisionedCoordinator>, StoreError> {
        match self.0.load(Ordering::SeqCst) {
            true => Ok(None),
            false => Err(StoreError::Unavailable {
                target: "coordinators".into(),
                reason: "it is away".into(),
            }),
        }
    }

    fn coordinator(&self, _: &str) -> Option<ProvisionedCoordinator> {
        None
    }
}

/// A coordinator's daemon of before #2915 says nowhere in its row whose it is: while that cannot be
/// read, it is not taken for a user's.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_whose_owner_cannot_be_read_is_not_started() {
    let rig = Rig::with(Given {
        rows: vec![added("prov-a", "owner")],
        ..Given::default()
    })
    .await;
    let dir = rig.given.dir.path();
    let owners = Arc::new(Owners(AtomicBool::new(false)));
    rig.service.set_owners(owners.clone());
    read(dir, move |db| {
        let failure = FailureRecord {
            step: Step::AwaitLink,
            cause: "link_timeout".into(),
            reason: String::new(),
            elapsed_ms: 0,
        };
        let failed = ProvisionState::Failed { failure };
        let store = SqlProvisionedStore::new(db, TenantId::default());
        store.set_state("prov-a", &failed, None, START).unwrap();
    })
    .await;
    rig.later(DAY);
    some_looks().await;
    assert_eq!(rig.only_in(StateKind::Failed).await.attempt, 0);
    owners.0.store(true, Ordering::SeqCst);
    rig.only_in(StateKind::Running).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_orchestrator_that_is_not_told_to_makes_none() {
    let mut failed = added("prov-a", "owner");
    let failure = micold_core::fleet::provisioning::FailureRecord {
        step: Step::AwaitLink,
        cause: "link_timeout".into(),
        reason: "it did not link".into(),
        elapsed_ms: 1,
    };
    failed.state = micold_core::fleet::provisioning::ProvisionState::Failed { failure };
    let rig = Rig::with(Given {
        user_daemon: None,
        rows: vec![failed],
        ..Given::default()
    })
    .await;
    rig.later(DAY);
    some_looks().await;
    assert_eq!(rig.only_in(StateKind::Failed).await.attempt, 0);
    assert_eq!(rig.given.fake.start_count(), 0);
}

/// Edge Cases: a person's add at the same moment is neither refused nor renamed, and at most one is
/// made beside it.
#[tokio::test(flavor = "multi_thread")]
async fn a_persons_add_at_the_same_time_is_kept() {
    let rig = Rig::start().await;
    let add = RequestBody::AddProvisionedDaemon {
        name: "build box".into(),
        settings: settings("mine"),
    };
    let answer = rig.service.handle(Role::Owner, "owner", add).await.unwrap();
    let answer = serde_json::to_value(&answer).unwrap();
    assert_eq!(answer["type"], "provisioned_daemon", "{answer}");
    some_looks().await;
    let rows = rig.rows().await;
    let (own, theirs): (Vec<_>, Vec<_>) = rows
        .iter()
        .partition(|row| row.created_by == "orchestrator");
    assert!(own.len() <= 1, "{rows:?}");
    assert_eq!(theirs.len(), 1);
    assert_eq!(theirs[0].name, "build box");
}

/// FR-016, story 3 scenarios 1 and 2: the daemon, its projects and its sessions are on no client
/// any more after 30 days, and they were after 29.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_unseen_for_30_days_is_forgotten() {
    let home = tempfile::tempdir().unwrap();
    let rig = Rig::with(Given {
        user_daemon: None,
        ..Given::default()
    })
    .await;
    let catalog = catalog(home.path(), vec![ai_session()]);
    let daemon = rig.api.daemon("d1", catalog).await;
    rig.furnished().await;
    daemon.drop_link();
    offline_after_drop(&rig.api.orchestrator, "d1").await;

    rig.later(29 * DAY);
    rig.stays_listed(&["d1"]).await;
    rig.later(DAY);
    rig.listed_when(&[]).await;
    let shown = rig.snapshot().await;
    for of in ["daemons", "projects", "sessions"] {
        assert_eq!(count(&shown, of), 0, "{shown}");
    }
}

/// FR-022: each forgotten daemon is one line of the log.
#[tokio::test]
async fn a_forgotten_daemon_is_logged() {
    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let sink = Sink::default();
    let writer = sink.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = crate::history::log_capture::set_default(subscriber);
    let last_seen = START - STALE_SECS;
    let rig = Rig::with(Given {
        records: vec![offline("old", last_seen)],
        ..Given::default()
    })
    .await;
    rig.later(SETTLE_SECS);
    rig.listed_when(&[]).await;
    let line = within("the line of the log", async {
        loop {
            let text = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
            if let Some(line) = text.lines().find(|l| l.contains("forgotten")) {
                return line.to_owned();
            }
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    for part in ["INFO", "old", "name old", &last_seen.to_string()] {
        assert!(line.contains(part), "{part}: {line}");
    }
}

/// FR-018, story 3 scenario 5: an orchestrator that was off lets the daemons link first.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_forgotten_in_the_first_hour() {
    let rig = Rig::with(Given {
        records: vec![offline("old", START - 2 * STALE_SECS)],
        ..Given::default()
    })
    .await;
    rig.later(SETTLE_SECS - 1);
    rig.stays_listed(&["old"]).await;
    rig.later(1);
    rig.listed_when(&[]).await;
}

/// FR-017, story 3 scenario 10: a record of before the upgrade has no last-seen time. Its 30 days
/// begin at the first start after it, also over later restarts.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_a_last_seen_time_gets_that_of_the_first_start() {
    let rig = Rig::with(Given {
        records: vec![offline("old", 0)],
        ..Given::default()
    })
    .await;
    let record = record_when(&rig.api.orchestrator, "old", |_| true).await;
    assert_eq!(record["last_seen"], START);
    let rig = rig.restart(|given| given.at = START + 29 * DAY).await;
    let record = record_when(&rig.api.orchestrator, "old", |_| true).await;
    assert_eq!(record["last_seen"], START);
    rig.later(SETTLE_SECS);
    rig.stays_listed(&["old"]).await;
    rig.later(DAY);
    rig.listed_when(&[]).await;
}

/// FR-017: a dial that is refused for its certificate proves no identity, so it is not seen.
#[tokio::test(flavor = "multi_thread")]
async fn a_dial_without_a_valid_certificate_is_not_seen() {
    let rig = Rig::with(Given {
        records: vec![
            offline("lapsed", START - DAY),
            offline("revoked", START - DAY),
        ],
        ..Given::default()
    })
    .await;
    rig.enrolled("lapsed", false).await;
    rig.enrolled("revoked", true).await;
    for id in ["lapsed", "revoked"] {
        let mut daemon = FakeDaemon::dial(&rig.api.orchestrator).await;
        let verdict = daemon.announce(&announcement(id)).await;
        assert!(
            matches!(verdict, LinkVerdict::Refused { .. }),
            "{verdict:?}"
        );
        let record = record_when(&rig.api.orchestrator, id, |_| true).await;
        assert_eq!(record["last_seen"], START - DAY, "{id}");
    }
}

/// FR-019, story 3 scenario 6: a coordinator's daemon and its worker's stay while the coordinator
/// exists, also when that cannot be read, and go after it. An edge is never forgotten.
#[tokio::test(flavor = "multi_thread")]
async fn the_daemons_of_a_coordinator_stay_while_it_exists() {
    let mut own = added("prov-c", "owner");
    own.made_for = MadeFor::Coordinator;
    let long_ago = START - STALE_SECS;
    let mut edge = offline("edge", long_ago);
    edge.capabilities.insert("edge-mcp".into());
    let given = Given {
        user_daemon: None,
        rows: vec![own],
        records: vec![
            edge,
            offline("prov-c", long_ago),
            offline("prov-w", long_ago),
            offline("mine", long_ago),
        ],
        ..Given::default()
    };
    let rig = Rig::with(given).await;
    let dir = rig.given.dir.path().to_owned();
    let coordinator = create(&mut rig.api.client().await, 1, "release", &[]).await;
    let mut worker = added("prov-w", "owner");
    worker.made_for = MadeFor::Worker {
        coordinator: coordinator.clone(),
    };
    rig.service.insert(worker).await.unwrap();
    let owned = RuntimeRow {
        state: micold_core::coordination::coordinator_pod::PodState::Failed,
        instance: Some("prov-c".into()),
        ..RuntimeRow::dedicated(&coordinator, START as i64)
    };
    read(&dir, move |db| {
        let store = SqlCoordinatorRuntimeStore::new(db, TenantId::default());
        store.put(&owned).unwrap();
    })
    .await;
    let away = "ALTER TABLE coordinator_runtime RENAME TO away";
    run_sql(&dir, away).await;
    // A rename moves no count, so rows read since the last write would still answer (#3513).
    let moved = "UPDATE table_versions SET version = version + 1 \
                 WHERE table_name = 'coordinator_runtime'";
    run_sql(&dir, moved).await;
    rig.later(SETTLE_SECS);
    let all = ["edge", "mine", "prov-c", "prov-w"];
    rig.stays_listed(&all).await;
    run_sql(&dir, "ALTER TABLE away RENAME TO coordinator_runtime").await;
    rig.listed_when(&["edge", "prov-c", "prov-w"]).await;
    rig.stays_listed(&["edge", "prov-c", "prov-w"]).await;

    run_sql(&dir, "UPDATE coordinator_runtime SET state = 'removed'").await;
    rig.listed_when(&["edge"]).await;
    rig.stays_listed(&["edge"]).await;
}

/// FR-020, FR-021, story 3 scenarios 3 and 4: forgetting touches neither the row nor the
/// certificate, so the daemon may come back, and is then listed with what it has.
#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_daemon_that_links_again_is_listed_with_what_it_has() {
    let home = tempfile::tempdir().unwrap();
    let mut row = added("prov-a", "orchestrator");
    row.attempt = 1;
    row.state = ProvisionState::Running;
    row.desired = micold_orchestrator::fleet::provisioned_store::Desired::Running;
    let rig = Rig::with(Given {
        rows: vec![row],
        records: vec![offline("prov-a", START - STALE_SECS)],
        ..Given::default()
    })
    .await;
    rig.enrolled("prov-a", false).await;
    let before = rig.rows().await;
    rig.later(SETTLE_SECS);
    rig.listed_when(&[]).await;
    assert_eq!(rig.rows().await, before);
    let enrollment = Arc::clone(&rig.given.enrollment);
    let id = WireDaemonId::new("prov-a").unwrap();
    let certificate = tokio::task::spawn_blocking(move || enrollment.enrolled(&id)).await;
    let certificate = certificate.unwrap().unwrap().expect("it is still enrolled");
    assert_eq!(certificate.revoked_at, None);
    // What an enrollment asks about a daemon whose certificate expired; this one's has not.
    let may_return = read(rig.given.dir.path(), |db| {
        let rows = Arc::new(SqlProvisionedStore::new(db, TenantId::default()));
        returning(&rows)("prov-a")
    })
    .await;
    assert!(may_return, "its row lets it back in (#3064)");

    // A person stops it and starts it again: the same daemon on its volume.
    let supervisor = rig.service.supervisor();
    supervisor.stop("prov-a").await.unwrap();
    rig.only_in(StateKind::Stopped).await;
    supervisor.start("prov-a").await.unwrap();
    let again = rig
        .restart(|given| {
            // Its link needs its certificate, which this rig's daemons do not hold.
            given.enrollment = Given::default().enrollment;
            given.at = START + 2 * SETTLE_SECS;
        })
        .await;
    let catalog = catalog(home.path(), vec![ai_session()]);
    let _daemon = again.api.daemon("prov-a", catalog).await;
    again.furnished().await;
    let record = record_when(&again.api.orchestrator, "prov-a", |_| true).await;
    assert!(record["last_seen"].as_u64().unwrap() >= START + SETTLE_SECS);
}
