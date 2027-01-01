//! #2383 (US5, FR-012, FR-014, SC-004): the memory sampler logs the `memory.events` deltas, serves
//! a snapshot for `MemoryRequest`, pushes a changed sample and reports "unavailable" once.

#[path = "support/conn.rs"]
mod conn;
#[path = "../../micold-core/tests/support/log_capture.rs"]
mod log_capture;

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use conn::{connect_as, Client};
use futures_util::{SinkExt, StreamExt};
use micold_core::platform::memory::{CgroupSource, NoSource};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::platform::unix_time::unix_secs;
use micold_daemon::fleet::facts_readings::facts;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::memory::{count_start, read_last, Sampler};
use micold_daemon::platform::state::DaemonState;
use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl io::Write for Buf {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl<'a> MakeWriter<'a> for Buf {
    type Writer = Buf;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// The log lines of the `micold_daemon::platform::memory` target that `run` produces.
fn memory_log(run: impl FnOnce()) -> Vec<String> {
    let buf = Buf::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buf.clone())
        .with_ansi(false)
        .with_target(true)
        .finish();
    crate::log_capture::with_default(subscriber, run);
    let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    text.lines()
        .filter(|l| l.contains("micold_daemon::memory"))
        .map(str::to_owned)
        .collect()
}

/// A 6 GiB cgroup with 2 GiB used and the given `memory.events`.
fn cgroup(events: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "memory.max", "6442450944\n");
    write(dir.path(), "memory.current", "2147483648\n");
    write(dir.path(), "memory.stat", "inactive_file 0\n");
    write(dir.path(), "memory.events", events);
    dir
}

fn write(dir: &Path, name: &str, content: &str) {
    std::fs::write(dir.join(name), content).unwrap();
}

fn state() -> Arc<DaemonState> {
    Arc::new(DaemonState::new(Catalog::ephemeral()))
}

fn sampler(root: &Path, state: &Arc<DaemonState>, data: Option<&Path>) -> Sampler {
    Sampler::new(
        Box::new(CgroupSource::new(root)),
        Arc::clone(state),
        data.map(Path::to_path_buf),
    )
}

const QUIET: &str = "low 0\nhigh 0\nmax 0\noom 0\noom_kill 0\n";
const ONE_KILL: &str = "low 0\nhigh 0\nmax 0\noom 1\noom_kill 1\n";

#[test]
fn a_rising_oom_kill_logs_one_line_with_the_deltas() {
    let root = cgroup(QUIET);
    let mut s = sampler(root.path(), &state(), None);
    let lines = memory_log(|| {
        s.tick();
        write(root.path(), "memory.events", ONE_KILL);
        s.tick();
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("oom=1 oom_kill=1 max=0"), "{}", lines[0]);
}

#[test]
fn all_zero_deltas_log_nothing() {
    let root = cgroup(ONE_KILL);
    let mut s = sampler(root.path(), &state(), None);
    let lines = memory_log(|| {
        s.tick();
        s.tick();
        s.tick();
    });
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn no_cgroup_logs_unavailable_once_per_process_lifetime() {
    let s = state();
    let mut sampler = Sampler::new(Box::new(NoSource), Arc::clone(&s), None);
    let lines = memory_log(|| {
        sampler.tick();
        sampler.tick();
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("unavailable"), "{}", lines[0]);
    assert!(
        !lines[0].contains("ERROR") && !lines[0].contains("WARN"),
        "{}",
        lines[0]
    );
}

async fn next_memory(client: &mut Client) -> DaemonMsg {
    loop {
        match client.next().await.unwrap().unwrap() {
            Frame::Control(msg @ DaemonMsg::Memory { .. }) => return msg,
            _ => continue,
        }
    }
}

#[tokio::test]
async fn a_memory_request_returns_the_snapshot_or_unavailable_before_any_sample() {
    let state = state();
    let mut client = connect_as(&state, "window").await;
    client
        .send(Frame::Control(ClientMsg::MemoryRequest))
        .await
        .unwrap();
    assert_eq!(
        next_memory(&mut client).await,
        DaemonMsg::Memory { snapshot: None }
    );

    let root = cgroup(ONE_KILL);
    let mut s = sampler(root.path(), &state, None);
    s.tick();
    let _pushed = next_memory(&mut client).await;
    client
        .send(Frame::Control(ClientMsg::MemoryRequest))
        .await
        .unwrap();
    let DaemonMsg::Memory {
        snapshot: Some(snapshot),
    } = next_memory(&mut client).await
    else {
        panic!("expected a snapshot");
    };
    assert_eq!(snapshot.limit_mib, 6144);
    assert_eq!(snapshot.current_mib, 2048);
    assert_eq!(snapshot.available_mib, 4096);
    assert_eq!(snapshot.percent_used, 33);
    assert_eq!(snapshot.events.oom_kill, 1);
}

#[tokio::test]
async fn a_changed_sample_is_pushed_and_an_unchanged_one_is_not() {
    let state = state();
    let root = cgroup(QUIET);
    let mut s = sampler(root.path(), &state, None);
    s.tick();
    // A client that connects after the first sample is told it on connect.
    let mut client = connect_as(&state, "window").await;
    let DaemonMsg::Memory {
        snapshot: Some(first),
    } = next_memory(&mut client).await
    else {
        panic!("expected a snapshot on connect");
    };
    assert_eq!(first.events.oom_kill, 0);

    s.tick();
    let quiet = tokio::time::timeout(Duration::from_millis(200), next_memory(&mut client)).await;
    assert!(quiet.is_err(), "an unchanged sample must not be pushed");

    write(root.path(), "memory.events", ONE_KILL);
    s.tick();
    let DaemonMsg::Memory {
        snapshot: Some(second),
    } = next_memory(&mut client).await
    else {
        panic!("expected a pushed snapshot");
    };
    assert_eq!(second.events.oom_kill, 1);
}

#[test]
fn the_last_oom_kill_counter_is_kept_and_a_restart_logs_what_rose_meanwhile() {
    let root = cgroup(QUIET);
    let data = tempfile::tempdir().unwrap();
    let mut first = sampler(root.path(), &state(), Some(data.path()));
    first.tick();
    assert_eq!(read_last(data.path()), Some(0));

    // The daemon was down while the counter rose by two.
    write(
        root.path(),
        "memory.events",
        "low 0\nhigh 0\nmax 0\noom 2\noom_kill 2\n",
    );
    let mut second = sampler(root.path(), &state(), Some(data.path()));
    let lines = memory_log(|| second.tick());
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("oom_kill=2"), "{}", lines[0]);
    assert_eq!(read_last(data.path()), Some(2));
}

/// #2996 FR-001, FR-003: the report to the orchestrator has what the last sample measured.
#[test]
fn the_facts_carry_what_the_sampler_measured() {
    let began = unix_secs();
    let state = state();
    let data = tempfile::tempdir().unwrap();
    assert_eq!(
        facts(&state).measured.memory_peak_mib,
        None,
        "no sample yet"
    );
    let root = cgroup(QUIET);
    write(root.path(), "memory.stat", "inactive_file 1073741824\n");
    write(root.path(), "cpu.stat", "usage_usec 0\n");
    write(root.path(), "cpu.max", "200000 100000\n");
    let mut s = sampler(root.path(), &state, Some(data.path()));
    let ten = Duration::from_secs(10);
    s.tick_at(Duration::ZERO, began);
    write(root.path(), "memory.current", "1073741824\n");
    write(root.path(), "memory.events", ONE_KILL);
    write(root.path(), "cpu.stat", "usage_usec 19000000\n");
    s.tick_at(ten, began + 10);

    let got = facts(&state).measured;
    assert_eq!(
        (got.memory_peak_mib, got.memory_peak_at),
        (Some(1024), Some(began))
    );
    assert_eq!(got.oom_kills, Some(1));
    assert_eq!(
        (got.cpu_use_milli, got.cpu_limit_milli),
        (Some(1900), Some(2000))
    );
    assert_eq!(got.cpu_high_since, Some(began));
    assert!(got.disk_free_mib.is_some());
    let started = got.process_started_at.unwrap();
    assert!((began..=unix_secs()).contains(&started), "{started}");
    assert_eq!(got.pod_starts, None, "this daemon runs in no pod");
    state.memory().started_in_pod(Some(2));
    assert_eq!(facts(&state).measured.pod_starts, Some(2));
}

/// FR-003: a sample every 15 s and a report every 10 s at the latest are within 30 s.
#[test]
fn a_reported_value_is_at_most_thirty_seconds_old() {
    let sample = micold_core::platform::memory::sample_interval(None);
    let report = micold_core::fleet::facts::FACTS_INTERVAL;
    assert!(sample + report <= Duration::from_secs(30));
}

#[test]
fn the_starts_of_a_daemon_are_counted_in_its_pod() {
    let pod = tempfile::tempdir().unwrap();
    assert_eq!(
        (count_start(pod.path()), count_start(pod.path())),
        (Some(1), Some(2))
    );
    let next = tempfile::tempdir().unwrap();
    assert_eq!(
        count_start(next.path()),
        Some(1),
        "another pod has another volume"
    );
    std::fs::write(next.path().join("micold-daemon-starts"), "odd").unwrap();
    assert_eq!(
        count_start(next.path()),
        Some(2),
        "there was one, whatever it says"
    );
    assert_eq!(count_start(&next.path().join("gone")), None);
}
