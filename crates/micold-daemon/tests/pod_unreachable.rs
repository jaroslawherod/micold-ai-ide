//! #2492 FR-014 (research R5): what only a container daemon does is unreachable in the pod the
//! chart renders, so removing it later changes nothing there. The pod's data directory and `HOME`
//! come from `scripts/chart-daemon-env.sh` (the chart rendered with helm), not retyped here.
//! Without helm on PATH the rendered cases print a skip; `MICOLD_CHART_REQUIRED=1` makes that a failure.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use micold_core::sandbox::STATE_CONTAINER_DIR;
use micold_daemon::server::in_app_owned_container;
use micold_daemon::state::{container_home_fix, DaemonState};

/// The daemon container's data directory and `HOME`, as the chart renders them.
struct PodEnv {
    data_dir: PathBuf,
    home: PathBuf,
}

fn parse(output: &str) -> Option<PodEnv> {
    let value = |key: &str| {
        output
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .map(PathBuf::from)
    };
    Some(PodEnv {
        data_dir: value("DATA_DIR=")?,
        home: value("ENV_HOME=")?,
    })
}

fn rendered() -> Option<PodEnv> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let out = Command::new(root.join("scripts/chart-daemon-env.sh"))
        .output()
        .unwrap();
    match out.status.code() {
        Some(0) => {
            Some(parse(&String::from_utf8_lossy(&out.stdout)).expect("the chart's daemon env"))
        }
        Some(3) if std::env::var_os("MICOLD_CHART_REQUIRED").is_none() => {
            eprintln!("SKIP: helm is not on PATH (scripts/install-kube-tools.sh installs it)");
            None
        }
        _ => panic!(
            "chart-daemon-env.sh: {:?}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

fn state_in(root: &Path) -> Arc<DaemonState> {
    Arc::new(DaemonState::new(micold_daemon::catalog::Catalog::load(
        Box::new(micold_core::store::JsonFileStore::at(
            root.join("projects.json"),
        )),
        Box::new(micold_core::settings::JsonFileSettingsStore::at(
            root.join("settings.json"),
        )),
    )))
}

/// What a container-only code path would see, wired as `server::run` wires it for `data_dir`.
struct Probe {
    in_container: bool,
    offered: bool,
    setup_turn: bool,
}

fn probe(root: &Path, data_dir: &Path, offered: bool) -> Probe {
    let state = state_in(root);
    let clis = root.join("ai-clis");
    if offered {
        std::fs::create_dir_all(&clis).unwrap();
        std::fs::write(clis.join("offered.json"), r#"{"version":1,"clis":[]}"#).unwrap();
    }
    state.set_ai_clis_dir(clis);
    let in_container = in_app_owned_container(data_dir);
    state.set_in_sandbox(in_container);
    Probe {
        in_container,
        offered: state.offered_clis().is_some(),
        setup_turn: state.setup_turn().is_some(),
    }
}

/// (a) to (e) for one pod, with `image` and `daemon.home` as given (f).
fn assert_unreachable(pod: &PodEnv, image: &str, daemon_home: Option<&Path>) {
    let root = tempfile::tempdir().unwrap();
    let p = probe(root.path(), &pod.data_dir, false);
    assert!(!p.in_container, "(a) set_in_sandbox stays false");
    assert!(
        !p.offered,
        "(b) offered_clis() is None without an offered.json"
    );
    assert!(!p.setup_turn, "(d) no setup turn runs");
    assert_ne!(
        pod.data_dir,
        Path::new(STATE_CONTAINER_DIR),
        "(e) the pod's data dir is not STATE_CONTAINER_DIR"
    );
    assert_eq!(
        container_home_fix(
            image,
            daemon_home.map(Path::as_os_str),
            Some(pod.home.as_os_str())
        ),
        None,
        "(c) align_container_home changes nothing: HOME already is the pod's"
    );
}

#[test]
fn the_pod_the_chart_renders_reaches_no_container_only_path() {
    let Some(pod) = rendered() else { return };
    assert_unreachable(&pod, "", None);
}

#[test]
fn a_pod_with_an_image_and_a_daemon_home_reaches_none_either() {
    let Some(pod) = rendered() else { return };
    assert_unreachable(&pod, "example/daemon:1", Some(&pod.home));
}

/// What a pod still reaches today, pinned so M6 changes it on purpose: `main` calls
/// `align_container_home` for every kind, so an `image` with a `daemon.home` that differs from the
/// chart's `HOME` does rewrite `HOME`. The chart sets neither, so a rendered pod never gets here;
/// M6 ignores `image` on a pod and this assertion goes with it.
#[test]
fn an_image_with_a_foreign_daemon_home_is_still_reachable_until_m6() {
    let home = Path::new("/elsewhere");
    assert_eq!(
        container_home_fix(
            "example/daemon:1",
            Some(home.as_os_str()),
            Some(Path::new("/var/lib/micold-daemon/home").as_os_str())
        ),
        Some(home.to_path_buf())
    );
}

/// The probes can say yes: a container daemon's data directory, offer and home are seen.
#[test]
fn the_same_probes_see_a_container_daemon() {
    let root = tempfile::tempdir().unwrap();
    let p = probe(root.path(), Path::new(STATE_CONTAINER_DIR), true);
    assert!(p.in_container && p.offered && p.setup_turn);
    let home = Path::new("/home/box");
    assert_eq!(
        container_home_fix(
            "img",
            Some(home.as_os_str()),
            Some(Path::new("/root").as_os_str())
        ),
        Some(home.to_path_buf())
    );
    let parsed = parse("DATA_DIR=/d\nENV_HOME=/d/home\n").unwrap();
    assert_eq!(
        (parsed.data_dir, parsed.home),
        ("/d".into(), "/d/home".into())
    );
}
