//! #2492 FR-014 (research R5): what only a container daemon does is unreachable in a provisioned
//! pod, so removing it later changes nothing there. The pod's data directory and `HOME` come from
//! the provisioner's own pod (`provisioning::pod::build`), not retyped here.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::fleet::provisioning::pod::{build, PodInputs};
use micold_core::fleet::provisioning::settings::KubernetesSettings;
use micold_core::fleet::sandbox::STATE_CONTAINER_DIR;
use micold_daemon::platform::server::in_app_owned_container;
use micold_daemon::platform::state::{container_home_fix, DaemonState};

/// The daemon container's data directory and `HOME`, as the provisioner builds them.
struct PodEnv {
    data_dir: PathBuf,
    home: PathBuf,
}

fn built() -> PodEnv {
    let settings = KubernetesSettings {
        image: "example/daemon:1".into(),
        storage_size: "1Gi".into(),
        storage_class: None,
        cpu_milli: 100,
        memory_bytes: 1 << 28,
        allowed_secrets: vec![],
        project_repo: None,
    };
    let manifest = build(&PodInputs {
        daemon_id: "d-1",
        daemon_name: "d",
        namespace: "sessions",
        settings: &settings,
        advertise_url: "https://link:8443",
        helper_image: "helper:1",
        enrollment: None,
        worker: false,
    });
    let container = &manifest.pod["spec"]["containers"][0];
    let command = container["command"].as_array().expect("command");
    let config = command
        .iter()
        .skip_while(|a| *a != "--config")
        .nth(1)
        .and_then(|a| a.as_str())
        .expect("--config");
    let home = container["env"]
        .as_array()
        .expect("env")
        .iter()
        .find(|e| e["name"] == "HOME")
        .and_then(|e| e["value"].as_str())
        .expect("HOME");
    PodEnv {
        data_dir: Path::new(config).parent().expect("data dir").into(),
        home: home.into(),
    }
}

fn state_in(root: &Path) -> Arc<DaemonState> {
    Arc::new(DaemonState::new(
        micold_daemon::platform::catalog::Catalog::load(
            Box::new(micold_core::workspaces::store::JsonFileStore::at(
                root.join("projects.json"),
            )),
            Box::new(micold_core::platform::settings::JsonFileSettingsStore::at(
                root.join("settings.json"),
            )),
        ),
    ))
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
fn the_provisioned_pod_reaches_no_container_only_path() {
    assert_unreachable(&built(), "", None);
}

#[test]
fn a_pod_with_an_image_and_a_daemon_home_reaches_none_either() {
    let pod = built();
    assert_unreachable(&pod, "example/daemon:1", Some(&pod.home));
}

/// What a pod still reaches today, pinned so M6 changes it on purpose: `main` calls
/// `align_container_home` for every kind, so an `image` with a `daemon.home` that differs from the
/// pod's `HOME` does rewrite `HOME`. The provisioner sets neither, so a provisioned pod never gets here;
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
}
