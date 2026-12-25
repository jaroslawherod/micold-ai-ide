//! #2460 M4 (T037; FR-022, FR-023, US6.1, US6.3, US6.5, US6.6): a dedicated coordinator's state
//! area is backed up to the orchestrator. The first test links a REAL daemon, whose commits send the
//! bundles, so it fails on a build whose daemon never sends or whose orchestrator never stores; the
//! others send chosen frames from a fake daemon, or drive the store's writer directly.
// unix-only: the real daemon's area runs `git`.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::coordination::coordinator_pod::Placement;
use micold_core::coordination::work_order::CAP_COORDINATOR_AREA_BACKUP;
use micold_core::fleet::announce::LinkAnnouncement;
use micold_core::fleet::record::TenantId;
use micold_core::platform::protocol::messages::ClientMsg;
use micold_daemon::coordination::state_area::StateArea;
use micold_daemon::fleet::orchestrator_link::area_parts::Received;
use micold_orchestrator::coordination::area_backups::{AreaBackups, BackupWriter};
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore, BACKUP_OVER_CAP,
};
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::support::{announcement, FakeDaemon};
use crate::ws_support::{fast, Api, Ws};

/// Longer than the area's 2 s settle plus the 5 s backup quiet, so a slow CI host still sees it.
const BACKUP_BOUND: Duration = Duration::from_secs(45);

fn runtime_store(data: &Path) -> SqlCoordinatorRuntimeStore {
    SqlCoordinatorRuntimeStore::new(StoreHandle::open_sqlite(data).unwrap(), TenantId::default())
}

/// Make `coordinator` dedicated, its current instance's daemon `daemon`, as a pod start leaves it.
async fn dedicated_on(api: &Api, coordinator: &str, daemon: &str) {
    let (data, coordinator, daemon) = (
        api.orchestrator.dir.path().to_path_buf(),
        coordinator.to_owned(),
        daemon.to_owned(),
    );
    tokio::task::spawn_blocking(move || {
        let store = runtime_store(&data);
        let row = store
            .get(&coordinator)
            .unwrap()
            .unwrap_or_else(|| RuntimeRow {
                coordinator: coordinator.clone(),
                placement: Placement::Dedicated,
                state: micold_core::coordination::coordinator_pod::PodState::Running,
                cause: None,
                cause_detail: None,
                instance: None,
                attempts: 0,
                series_started_at: 1,
                running_since: Some(1),
                session: None,
                last_briefing: None,
                unlinked_since: None,
                updated_at: 1,
            });
        store
            .put(&RuntimeRow {
                placement: Placement::Dedicated,
                instance: Some(daemon),
                ..row
            })
            .unwrap();
    })
    .await
    .unwrap();
}

async fn create(ws: &mut Ws, id: u64, name: &str) -> String {
    let made = ws
        .ask(json!({"id":id,"type":"create_coordinator","name":name,"projects":[]}))
        .await;
    assert_eq!(made["type"], "coordinator", "{made}");
    made["coordinator"]["id"].as_str().unwrap().to_owned()
}

async fn runtime(ws: &mut Ws, id: u64, coordinator: &str) -> Value {
    let got = ws
        .ask(json!({"id":id,"type":"get_coordinator_runtime","coordinator":coordinator}))
        .await;
    assert_eq!(got["type"], "coordinator_runtime", "{got}");
    got["runtime"].clone()
}

/// The runtime once its backup satisfies `ready`; panics after [`BACKUP_BOUND`].
async fn backup_when(ws: &mut Ws, coordinator: &str, ready: impl Fn(&Value) -> bool) -> Value {
    let start = tokio::time::Instant::now();
    let mut id = 1000;
    loop {
        id += 1;
        let got = runtime(ws, id, coordinator).await;
        if ready(&got["backup"]) {
            return got;
        }
        assert!(
            start.elapsed() < BACKUP_BOUND,
            "timed out waiting for the backup: {got}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// What a daemon of this build announces: the backup capability on top of the test default.
fn backup_announcement(id: &str) -> LinkAnnouncement {
    let mut announced = announcement(id);
    announced
        .capabilities
        .insert(CAP_COORDINATOR_AREA_BACKUP.to_owned());
    announced
}

fn bundle(coordinator: &str, head: &str, bytes: Option<Vec<u8>>) -> ClientMsg {
    ClientMsg::CoordinatorAreaBundle {
        coordinator: coordinator.to_owned(),
        head: head.to_owned(),
        size: bytes.as_ref().map_or(5 * 1024 * 1024, |b| b.len() as u64),
        offset: 0,
        bundle: bytes,
    }
}

fn state_head(area: &StateArea) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(area.repo())
        .args(["rev-parse", "refs/heads/state"])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// US6.1, FR-022, FR-023, SC-008 (backup half): a note committed in a real daemon's area of a
/// dedicated coordinator is in the orchestrator's backup, head for head, and the client sees its
/// head, size and time but never its bytes; the backup survives an orchestrator restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_daemons_commit_is_backed_up_and_survives_a_restart() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("daemon-data");
    std::fs::create_dir_all(&data).unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let at = data.clone();
    let _d1 = api
        .daemon_with("d1", catalog(dir.path(), vec![]), move |s| {
            s.set_pasted_data_dir(at)
        })
        .await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release").await;
    let started = ws
        .ask(json!({"id":2,"type":"start_coordinator_session","coordinator":c1,"daemon":"d1"}))
        .await;
    assert_eq!(started["type"], "coordinator_runtime", "{started}");
    dedicated_on(&api, &c1, "d1").await;

    let area = StateArea::at(&data, &c1).unwrap();
    std::fs::write(area.worktree().join("notes/old.md"), "kept").unwrap();
    let got = backup_when(&mut ws, &c1, |b| {
        let head = state_head(&area);
        b["head"] == head.as_str()
            && area.worktree().join("notes/old.md").exists()
            && Command::new("git")
                .arg("-C")
                .arg(area.repo())
                .args(["log", "-1", "--format=%s", "state"])
                .output()
                .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("notes/old.md"))
    })
    .await;
    let backup = &got["backup"];
    assert!(backup["size"].as_u64().unwrap() > 0, "{got}");
    assert!(backup["received_at"].as_i64().unwrap() > 0, "{got}");
    assert!(backup.get("cause").is_none(), "{got}");
    assert!(backup.get("bundle").is_none(), "never the bytes: {got}");
    let head = backup["head"].clone();

    drop(ws);
    let kept = api.stop().await;
    let api = Api::start_tokens_in(kept, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    assert_eq!(runtime(&mut ws, 3, &c1).await["backup"]["head"], head);
}

/// US6.5, FR-023: a bundle from a daemon that is not the coordinator's current instance's (an old
/// daemon, a hand-started one) is dropped; the current one's is kept.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_current_instances_daemon_is_backed_up() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let (c1, c2) = (
        create(&mut ws, 1, "api").await,
        create(&mut ws, 2, "web").await,
    );
    dedicated_on(&api, &c1, "d1").await;
    dedicated_on(&api, &c2, "d2").await;
    let mut d2 = FakeDaemon::link(&api.orchestrator, &backup_announcement("d2")).await;
    // One writer stores the frames in the order they came: c1's is dropped before c2's is kept.
    d2.send(bundle(&c1, "from-d2", Some(vec![1]))).await;
    d2.send(bundle(&c2, "c2-head", Some(vec![2]))).await;
    backup_when(&mut ws, &c2, |b| b["head"] == "c2-head").await;
    assert!(runtime(&mut ws, 3, &c1).await.get("backup").is_none());

    let mut d1 = FakeDaemon::link(&api.orchestrator, &backup_announcement("d1")).await;
    d1.send(bundle(&c1, "from-d1", Some(vec![3, 4]))).await;
    let got = backup_when(&mut ws, &c1, |b| b["head"] == "from-d1").await;
    assert_eq!(got["backup"]["size"], 2);
}

/// FR-022: a daemon that did not announce the capability is not backed up: its frame is ignored
/// like any unknown control frame, and the link stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_the_capability_is_not_backed_up() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let (c1, c2) = (
        create(&mut ws, 1, "api").await,
        create(&mut ws, 2, "web").await,
    );
    dedicated_on(&api, &c1, "d1").await;
    dedicated_on(&api, &c2, "d2").await;
    let mut d1 = FakeDaemon::link(&api.orchestrator, &announcement("d1")).await;
    d1.send(bundle(&c1, "ignored", Some(vec![1]))).await;
    let mut d2 = FakeDaemon::link(&api.orchestrator, &backup_announcement("d2")).await;
    d2.send(bundle(&c2, "kept", Some(vec![2]))).await;
    backup_when(&mut ws, &c2, |b| b["head"] == "kept").await;
    assert!(runtime(&mut ws, 3, &c1).await.get("backup").is_none());
}

/// US6.3, FR-023: an over-cap notice keeps the stored bytes and marks the backup out of date; a
/// later bundle clears the cause.
#[tokio::test(flavor = "multi_thread")]
async fn an_over_cap_notice_keeps_the_bytes_and_a_later_bundle_clears_it() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "api").await;
    dedicated_on(&api, &c1, "d1").await;
    let mut d1 = FakeDaemon::link(&api.orchestrator, &backup_announcement("d1")).await;
    d1.send(bundle(&c1, "h1", Some(vec![1, 2, 3]))).await;
    backup_when(&mut ws, &c1, |b| b["head"] == "h1").await;

    d1.send(bundle(&c1, "h2", None)).await;
    let got = backup_when(&mut ws, &c1, |b| b["cause"] == BACKUP_OVER_CAP).await;
    assert_eq!(got["backup"]["head"], "h1", "the old backup kept: {got}");
    assert_eq!(got["backup"]["size"], 3);
    let (data, id) = (api.orchestrator.dir.path().to_path_buf(), c1.clone());
    let kept = tokio::task::spawn_blocking(move || runtime_store(&data).backup(&id).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.bundle, vec![1, 2, 3]);

    d1.send(bundle(&c1, "h3", Some(vec![4]))).await;
    let got = backup_when(&mut ws, &c1, |b| b["head"] == "h3").await;
    assert!(got["backup"].get("cause").is_none(), "{got}");
}

/// US6.6, FR-023: removing the coordinator deletes its backup.
#[tokio::test(flavor = "multi_thread")]
async fn removing_the_coordinator_deletes_its_backup() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "api").await;
    dedicated_on(&api, &c1, "d1").await;
    let mut d1 = FakeDaemon::link(&api.orchestrator, &backup_announcement("d1")).await;
    d1.send(bundle(&c1, "h1", Some(vec![1]))).await;
    backup_when(&mut ws, &c1, |b| b["head"] == "h1").await;

    let removed = ws
        .ask(json!({"id":2,"type":"remove_coordinator","coordinator":c1}))
        .await;
    assert_eq!(removed["runtime"]["state"], "removed", "{removed}");
    let (data, id) = (api.orchestrator.dir.path().to_path_buf(), c1.clone());
    let left = tokio::task::spawn_blocking(move || runtime_store(&data).backup(&id).unwrap())
        .await
        .unwrap();
    assert_eq!(left, None);
    assert!(runtime(&mut ws, 3, &c1).await.get("backup").is_none());
}

/// A writer that records what it is given and holds the first write until released.
struct HeldWriter {
    written: Mutex<Vec<String>>,
    release: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    entered: Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

impl BackupWriter for HeldWriter {
    fn write(&self, received: Received) {
        if let Some(entered) = self.entered.lock().unwrap().take() {
            entered.send(()).unwrap();
            let release = self.release.lock().unwrap().take().unwrap();
            release.recv().unwrap();
        }
        self.written.lock().unwrap().push(received.head);
    }
}

fn received(coordinator: &str, head: &str) -> Received {
    Received {
        daemon: "d1".into(),
        coordinator: coordinator.into(),
        head: head.into(),
        size: 1,
        bundle: Some(vec![1]),
        received_at: 1,
    }
}

/// Plan *Design* 8 (*storing*), FR-023 "the latest": two frames of one coordinator that arrive
/// while the writer is held leave the second stored, never the first, and memory holds one.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_frame_replaces_the_pending_one_and_is_never_overwritten_by_it() {
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let writer = Arc::new(HeldWriter {
        written: Mutex::new(Vec::new()),
        release: Mutex::new(Some(release_rx)),
        entered: Mutex::new(Some(entered_tx)),
    });
    let held: Arc<dyn BackupWriter> = writer.clone();
    let backups = AreaBackups::default();
    backups.offer(&held, received("c0", "c0-head"));
    tokio::task::spawn_blocking(move || entered_rx.recv().unwrap())
        .await
        .unwrap();
    backups.offer(&held, received("c1", "first"));
    backups.offer(&held, received("c1", "second"));
    assert_eq!(backups.pending(), 1, "one slot per coordinator");
    release_tx.send(()).unwrap();
    crate::support::within("both are written", async {
        while writer.written.lock().unwrap().len() < 2 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        *writer.written.lock().unwrap(),
        vec!["c0-head".to_string(), "second".to_string()]
    );
}

/// Review A M4 F2: the pending backups hold at most their budget of bundle bytes, however many
/// daemons send at once; a frame that would pass it is dropped, one that fits is kept.
#[tokio::test(flavor = "multi_thread")]
async fn pending_backups_never_hold_more_than_their_budget() {
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let writer = Arc::new(HeldWriter {
        written: Mutex::new(Vec::new()),
        release: Mutex::new(Some(release_rx)),
        entered: Mutex::new(Some(entered_tx)),
    });
    let held: Arc<dyn BackupWriter> = writer.clone();
    let backups = AreaBackups::with_budget(2);
    assert!(backups.offer(&held, received("c0", "c0-head")));
    tokio::task::spawn_blocking(move || entered_rx.recv().unwrap())
        .await
        .unwrap();
    assert!(backups.offer(&held, received("c1", "c1-head")));
    assert!(backups.offer(&held, received("c2", "c2-head")));
    assert!(
        !backups.offer(&held, received("c3", "c3-head")),
        "over the budget"
    );
    assert!(
        backups.offer(&held, received("c1", "c1-newer")),
        "replaces its own slot"
    );
    assert_eq!(backups.pending(), 2);
    release_tx.send(()).unwrap();
    crate::support::within("the kept ones are written", async {
        while writer.written.lock().unwrap().len() < 3 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(
        backups.offer(&held, received("c3", "c3-later")),
        "room again once written"
    );
}
