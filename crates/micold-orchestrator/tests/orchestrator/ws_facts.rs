//! #2452 (M17 of #2286): each daemon pushes its headroom over its link, and the orchestrator keeps
//! it per daemon with a freshness time and a `placeable` view. The first test links a REAL daemon
//! (its real link task and `DaemonState`), so it fails on a build whose daemon never sends; the
//! others use a fake daemon to send chosen figures, stay silent or drop.
//!
//! Each reads the daemons through `FactsProbe`, the in-process read M18 will use.

use std::time::Duration;

use micold_core::coordination::work_order::CAP_DAEMON_FACTS;
use micold_core::fleet::announce::LinkAnnouncement;
use micold_core::fleet::dial::LinkStatus;
use micold_core::fleet::facts::{DaemonFacts, MemoryFigures, FACTS_STALE};
use micold_core::fleet::record::Health;
use micold_core::platform::protocol::keepalive::{LIVENESS_DEADLINE, PING_INTERVAL};
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_daemon::fleet::orchestrator_link::facts::FactsTiming;
use micold_orchestrator::fleet::facts::{FactsProbe, FactsView};
use serde_json::json;

use crate::history::{ai_session, catalog};
use crate::support::{announcement, record_when, within, FakeDaemon, LinkedDaemon};
use crate::ws_support::Api;

/// A periodic report only every minute, a change at most every 50 ms: within a test the first
/// report can only come from the link's confirm, and a later one only from a structural change.
const TIMING: FactsTiming = FactsTiming {
    interval: Duration::from_secs(60),
    min_interval: Duration::from_millis(50),
};

fn figures(workers: u64, available_mib: u64) -> DaemonFacts {
    DaemonFacts {
        memory: Some(MemoryFigures {
            limit_mib: 6144,
            available_mib,
        }),
        live_workers: workers,
        live_coordinators: 0,
        worker_cap: Some(3),
        memory_floor_mib: Some(1536),
        load_limit: 4.0,
        load1: Some(0.5),
        cores: 4,
        git_author: false,
        measured: Default::default(),
        worker: Default::default(),
    }
}

/// What a fake daemon of this build announces: the facts capability on top of the test default.
fn facts_announcement(id: &str) -> LinkAnnouncement {
    let mut announced = announcement(id);
    announced.capabilities.insert(CAP_DAEMON_FACTS.to_owned());
    announced
}

/// The view of `id` once `ready` holds for it; panics after the harness's real-time limit.
async fn view_when(probe: &FactsProbe, id: &str, ready: impl Fn(&FactsView) -> bool) -> FactsView {
    within("the view is ready", async {
        loop {
            if let Some(view) = probe
                .views()
                .into_iter()
                .find(|v| v.daemon.as_str() == id)
                .filter(|v| ready(v))
            {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

/// A fake daemon `id` that announced the capability and reported `facts`, stored once the
/// orchestrator holds them.
async fn reporting(api: &Api, probe: &FactsProbe, id: &str, facts: DaemonFacts) -> LinkedDaemon {
    let mut daemon = FakeDaemon::link(&api.orchestrator, &facts_announcement(id)).await;
    let sent = facts.clone();
    daemon.send(ClientMsg::DaemonFacts { facts: sent }).await;
    view_when(probe, id, |v| v.facts.as_ref() == Some(&facts)).await;
    daemon
}

/// Answer the orchestrator's next `LinkPing`: the link stays up while the clock runs on.
async fn pong(daemon: &mut LinkedDaemon) {
    loop {
        if let DaemonMsg::LinkPing { nonce } = daemon.next().await {
            daemon.send(ClientMsg::LinkPong { nonce }).await;
            return;
        }
    }
}

/// US1.3, US1.6, FR-003: a real daemon's facts arrive right after it links, and a session that
/// starts on it raises its stored live-worker count with no other trigger.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_daemons_facts_arrive_at_link_and_follow_a_session_start() {
    let dir = tempfile::tempdir().unwrap();
    let session = ai_session();
    let id = session.id;
    let (api, probe) = Api::start_with_facts().await;
    let (_daemon, state) = api
        .daemon_timed("real", catalog(dir.path(), vec![session]), TIMING)
        .await;

    let first = view_when(&probe, "real", |v| v.facts.is_some()).await;
    let facts = first.facts.clone().unwrap();
    assert_eq!((facts.live_workers, facts.live_coordinators), (0, 0));
    assert!(first.placeable, "a fresh report on a live link: {first:?}");
    #[cfg(target_os = "linux")]
    assert!(
        facts.load1.is_some(),
        "/proc/loadavg is read on Linux: {facts:?}"
    );

    // A live session of the daemon, as a start leaves it: a `cat` in a pty registered as the
    // session's primary process. No AI CLI stand-in goes on `PATH`, which would disturb the other
    // tests of this binary.
    let mut cmd = portable_pty::CommandBuilder::new("cat");
    cmd.cwd(std::env::temp_dir());
    let pty =
        micold_daemon::sessions::supervisor::PtySession::spawn(id, cmd, 1_000, Some((80, 24)))
            .expect("a process starts");
    let _held = state.register_session(pty);
    let raised = view_when(&probe, "real", |v| {
        v.facts.as_ref().is_some_and(|f| f.live_workers == 1)
    })
    .await;
    assert!(raised.placeable);
}

/// US1.1, US1.2: two daemons keep their own figures, and a later report replaces them.
#[tokio::test(flavor = "multi_thread")]
async fn each_daemon_keeps_its_own_facts_and_a_later_report_replaces_them() {
    let (api, probe) = Api::start_with_facts().await;
    let mut a = reporting(&api, &probe, "a", figures(1, 4000)).await;
    let _b = reporting(&api, &probe, "b", figures(3, 900)).await;
    let (a_view, b_view) = (
        view_when(&probe, "a", |_| true).await,
        view_when(&probe, "b", |_| true).await,
    );
    assert_eq!(a_view.facts, Some(figures(1, 4000)));
    assert_eq!(b_view.facts, Some(figures(3, 900)));
    assert!(a_view.age.is_some() && b_view.age.is_some());

    a.send(ClientMsg::DaemonFacts {
        facts: figures(2, 3000),
    })
    .await;
    view_when(&probe, "a", |v| v.facts == Some(figures(2, 3000))).await;
    assert_eq!(
        view_when(&probe, "b", |_| true).await.facts,
        Some(figures(3, 900)),
        "the other daemon is untouched"
    );
}

/// US2.1: a transport that ends is not placeable at once, though its record stays `Online` until
/// the heartbeat deadline; the other daemon stays placeable.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_transport_is_not_placeable_at_once_and_goes_offline_at_the_deadline() {
    let (api, probe) = Api::start_with_facts().await;
    let a = reporting(&api, &probe, "a", figures(1, 4000)).await;
    let _b = reporting(&api, &probe, "b", figures(1, 4000)).await;
    drop(a);

    let gone = view_when(&probe, "a", |v| !v.placeable).await;
    assert_eq!(gone.health, Health::Online, "silence has not run out yet");
    assert_eq!(
        gone.facts,
        Some(figures(1, 4000)),
        "its last facts stay readable"
    );
    assert!(gone.age.is_some());
    assert!(view_when(&probe, "b", |_| true).await.placeable);

    api.orchestrator
        .clock
        .advance(LIVENESS_DEADLINE + Duration::from_secs(1));
    view_when(&probe, "a", |v| v.health == Health::Offline).await;
}

/// US2.2: a daemon whose link is up but that stopped reporting reads stale and is not placeable.
/// The clock moves in steps and the fake daemon answers each ping, so its link never goes silent.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_reporter_on_a_live_link_turns_stale() {
    let (api, probe) = Api::start_with_facts().await;
    let mut a = reporting(&api, &probe, "a", figures(1, 4000)).await;
    let mut elapsed = Duration::ZERO;
    while elapsed <= FACTS_STALE {
        api.orchestrator.clock.advance(PING_INTERVAL);
        elapsed += PING_INTERVAL;
        pong(&mut a).await;
    }
    let stale = view_when(&probe, "a", |v| v.age.is_some_and(|age| age > FACTS_STALE)).await;
    assert_eq!(stale.health, Health::Online);
    assert!(!stale.placeable, "{stale:?}");
    assert!(stale.facts.is_some(), "stale facts stay readable");
}

/// US2.3: a REAL daemon that does not announce the capability reads unknown and its link stays; a
/// frame from a daemon that did not announce it is ignored and does not end the link.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_the_capability_reads_unknown_and_stays_linked() {
    let (api, probe) = Api::start_with_facts().await;
    let dir = tempfile::tempdir().unwrap();
    let old = api
        .older_daemon_with("old", catalog(dir.path(), vec![]), |_| {})
        .await;
    // A real daemon announcing no capability sends nothing, even given time to.
    tokio::time::sleep(Duration::from_millis(400)).await;
    let seen = view_when(&probe, "old", |_| true).await;
    assert_eq!((seen.facts, seen.age, seen.placeable), (None, None, false));
    assert_eq!(old.link.status(), LinkStatus::Linked);

    // A fake that announces no capability but sends the frame anyway: ignored, the link stays.
    let mut fake = FakeDaemon::link(&api.orchestrator, &announcement("fake")).await;
    fake.send(ClientMsg::DaemonFacts {
        facts: figures(1, 4000),
    })
    .await;
    fake.send(ClientMsg::LinkPong { nonce: 1 }).await;
    record_when(&api.orchestrator, "fake", |r| r["health"] == "online").await;
    let ignored = view_when(&probe, "fake", |_| true).await;
    assert_eq!(ignored.facts, None);
    assert!(!ignored.placeable);
    assert!(!probe.held().contains(&"fake".to_owned()));
}

/// US2.4: a forgotten daemon's facts are gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_daemon_holds_no_facts() {
    let (api, probe) = Api::start_with_facts().await;
    let a = reporting(&api, &probe, "a", figures(1, 4000)).await;
    assert!(probe.held().contains(&"a".to_owned()));
    drop(a);
    api.orchestrator
        .clock
        .advance(LIVENESS_DEADLINE + Duration::from_secs(1));
    record_when(&api.orchestrator, "a", |r| r["health"] == "offline").await;

    let mut ws = api.client().await;
    let forgotten = ws
        .ask(json!({"id":1,"type":"forget_daemon","daemon":"a"}))
        .await;
    assert_eq!(forgotten["type"], "ok", "{forgotten}");
    assert!(
        !probe.held().contains(&"a".to_owned()),
        "{:?}",
        probe.held()
    );
    assert!(probe.views().iter().all(|v| v.daemon.as_str() != "a"));
}

/// US2.5: a relink clears what the daemon reported before it, and its first report on the new link
/// makes it placeable again with fresh facts.
#[tokio::test(flavor = "multi_thread")]
async fn a_relink_clears_the_old_facts_until_the_first_report_of_the_new_link() {
    let (api, probe) = Api::start_with_facts().await;
    let a = reporting(&api, &probe, "a", figures(1, 4000)).await;
    drop(a);
    view_when(&probe, "a", |v| !v.placeable).await;

    let mut again = FakeDaemon::link(&api.orchestrator, &facts_announcement("a")).await;
    let cleared = view_when(&probe, "a", |v| v.facts.is_none()).await;
    assert!(!cleared.placeable, "{cleared:?}");
    assert!(!probe.held().contains(&"a".to_owned()));

    again
        .send(ClientMsg::DaemonFacts {
            facts: figures(2, 3500),
        })
        .await;
    let fresh = view_when(&probe, "a", |v| v.facts == Some(figures(2, 3500))).await;
    assert!(fresh.placeable, "{fresh:?}");
}
