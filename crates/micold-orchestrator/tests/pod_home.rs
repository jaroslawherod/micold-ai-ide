//! `daemon.home` against the `HOME` of a provisioned pod (#1459, #2492). The pod is the
//! provisioner's own (`provisioning::pod::build`), not retyped here.

use std::path::{Path, PathBuf};

use micold_core::fleet::provisioning::pod::{build, PodInputs};
use micold_core::fleet::provisioning::settings::KubernetesSettings;
use micold_daemon::platform::state::home_fix;

/// The daemon container's `HOME`, as the provisioner builds it.
fn pod_home() -> PathBuf {
    let settings = KubernetesSettings {
        image: "example/daemon:1".into(),
        storage_size: "1Gi".into(),
        storage_class: None,
        cpu_milli: 100,
        cpu_limit_milli: None,
        memory_bytes: 1 << 28,
        memory_limit_bytes: None,
        allowed_secrets: vec![],
        project_repo: None,
    };
    let manifest = build(&PodInputs {
        daemon_id: "d-1",
        daemon_name: "d",
        namespace: "sessions",
        settings: &settings,
        advertise_url: "https://link:8443",
        enroll_url: "https://enroll:8444/v1/enroll",
        helper_image: "helper:1",
        enrollment: None,
        worker: None,
    });
    let container = &manifest.pod["spec"]["containers"][0];
    container["env"]
        .as_array()
        .expect("env")
        .iter()
        .find(|e| e["name"] == "HOME")
        .and_then(|e| e["value"].as_str())
        .expect("HOME")
        .into()
}

fn fix(daemon_home: Option<&Path>) -> Option<PathBuf> {
    home_fix(
        daemon_home.map(Path::as_os_str),
        Some(pod_home().as_os_str()),
    )
}

#[test]
fn a_pod_keeps_its_home_when_its_file_sets_none_or_the_same() {
    assert_eq!(fix(None), None);
    assert_eq!(fix(Some(&pod_home())), None);
}

/// `daemon.home` is `HOME` wherever the daemon runs (#2492 M6): a pod whose file sets another home
/// than its `HOME` runs with the file's.
#[test]
fn a_pod_runs_with_the_daemon_home_its_file_sets() {
    let home = Path::new("/elsewhere");
    assert_eq!(fix(Some(home)), Some(home.to_path_buf()));
}
