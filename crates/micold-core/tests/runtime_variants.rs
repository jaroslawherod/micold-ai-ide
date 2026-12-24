//! Kubernetes is the only runtime (#2492, FR-003, US2): the daemon kinds `daemon.toml` accepts and
//! the runtime variants the registry holds are listed through one function each, and the list is
//! `[Kubernetes]` (plus `Unsupported` for a saved entry of a removed kind).

use micold_core::fleet::daemons::DaemonRuntime;
use micold_core::platform::daemon_config::Kind;

/// The kinds and runtime labels this build knows, in one place.
fn variants() -> (Vec<&'static str>, Vec<&'static str>) {
    (
        Kind::ALL.iter().map(|k| k.as_str()).collect(),
        DaemonRuntime::LABELS.to_vec(),
    )
}

#[test]
#[ignore = "until M6 reduces Kind and DaemonRuntime"]
fn kubernetes_is_the_only_kind_and_runtime() {
    let (kinds, runtimes) = variants();
    assert_eq!(kinds, ["kubernetes"]);
    assert_eq!(runtimes, ["Kubernetes", "Unsupported"]);
}

/// The control the ignored test needs now: the lists cover every variant (a new variant fails to
/// compile here until it is listed), and each listed name is one the code reports.
#[test]
fn the_lists_cover_every_variant_today() {
    for kind in Kind::ALL {
        match kind {
            Kind::Host | Kind::Ssh | Kind::Container | Kind::Kubernetes => {}
        }
    }
    let (kinds, runtimes) = variants();
    assert_eq!(kinds, ["host", "ssh", "container", "kubernetes"]);
    assert!(kinds.contains(&"kubernetes") && runtimes.contains(&"Kubernetes"));
    for runtime in [
        DaemonRuntime::Host,
        DaemonRuntime::Unsupported {
            kind: "x".into(),
            raw: serde_json::Value::Null,
        },
    ] {
        assert!(runtimes.contains(&runtime.label()));
    }
}
