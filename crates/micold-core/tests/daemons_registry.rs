//! Feature 491 (FR-001, FR-015): the rules a daemon registry enforces on every change.

use micold_core::fleet::daemons::{DaemonId, DaemonRegistry, DaemonRuntime, RegistryError};
use micold_core::fleet::kube_settings::KubeSettings;
use micold_core::sessions::session::AiCli;

/// A pod daemon: the runtime the registry keeps (#2492), for the rules that hold for every runtime.
fn kube() -> DaemonRuntime {
    DaemonRuntime::Kubernetes(KubeSettings::new("kind-dev", "dev", &[AiCli::ClaudeCode]))
}

fn registry() -> DaemonRegistry {
    DaemonRegistry::new(Vec::new(), 1)
}

#[test]
fn a_name_is_trimmed_before_it_is_stored() {
    let mut r = registry();
    let id = r.add("  Untrusted  ", kube(), false).unwrap();
    assert_eq!(
        r.get(id).unwrap().name.as_str(),
        "Untrusted",
        "names are stored trimmed"
    );
}

#[test]
fn a_blank_name_is_refused() {
    let mut r = registry();
    assert_eq!(
        r.add("   ", kube(), true),
        Err(RegistryError::BlankName),
        "a name that is empty after trimming is refused"
    );
    assert!(r.entries().is_empty(), "a refused add changes nothing");
}

#[test]
fn a_name_equal_ignoring_case_is_refused() {
    let mut r = registry();
    r.add("Untrusted", kube(), false).unwrap();
    assert_eq!(
        r.add("untrusted ", kube(), false),
        Err(RegistryError::DuplicateName),
        "names are unique case-insensitively, after trimming"
    );
}

#[test]
fn ids_are_never_reused_after_removal() {
    let mut r = registry();
    let first = r.add("X", kube(), false).unwrap();
    r.remove(first).expect("present");
    let second = r.add("X", kube(), false).unwrap();
    assert_ne!(first, second, "a re-added name must not inherit the old id");
    assert_eq!(
        second,
        DaemonId(first.0 + 1),
        "ids count up from the counter"
    );
}

#[test]
fn renaming_keeps_the_id() {
    let mut r = registry();
    let id = r.add("Old", kube(), false).unwrap();
    r.edit(id, "New", kube(), true).unwrap();
    let e = r.get(id).unwrap();
    assert_eq!(
        (e.name.as_str(), e.auto_start),
        ("New", true),
        "edit applies"
    );
    assert_eq!(r.entries().len(), 1, "an edit never adds an entry");
}

#[test]
fn the_runtime_label_is_the_plain_value() {
    assert_eq!(kube().label(), "Kubernetes");
    let removed: DaemonRuntime = serde_json::from_str(r#"{"kind":"host"}"#).unwrap();
    assert_eq!(removed.label(), "Unsupported");
}

/// #3074 T004 (FR-017): a dial that is refused for its version is a sign of life. The other fields
/// of the record, and a daemon that is linked, are not touched.
#[test]
fn a_refused_dial_sets_the_last_seen_time_of_an_unlinked_daemon_only() {
    use micold_core::fleet::announce::LinkAnnouncement;
    use micold_core::fleet::registry::{Claim, Registry};
    use micold_core::platform::daemon_config::Kind;
    use micold_core::platform::protocol::routing::WireDaemonId;
    use micold_core::platform::protocol::version::PROTOCOL_VERSION;

    let announce = |id: &str, protocol_version| LinkAnnouncement {
        format: 1,
        id: WireDaemonId::new(id).unwrap(),
        kind: Kind::Kubernetes.into(),
        name: id.to_owned(),
        protocol_version,
        capabilities: Default::default(),
        tenant: None,
        streams: Vec::new(),
        boot_id: None,
        project_identities: Vec::new(),
    };
    let now = std::time::Instant::now();
    let mut registry = Registry::new();
    let refused = registry.claim(&announce("old", 1), now);
    assert!(matches!(refused, Claim::NeedsUpdate { .. }), "{refused:?}");
    let before = registry.list();
    assert_eq!(before[0].last_seen, 0);

    let snapshot = registry.seen(&before[0].id, 500).expect("it changed");

    let mut expected = before.clone();
    expected[0].last_seen = 500;
    assert_eq!(registry.list(), expected, "only the time changes");
    assert_eq!(snapshot.records, expected);

    let Claim::Reserved { link, .. } = registry.claim(&announce("new", PROTOCOL_VERSION), now)
    else {
        panic!("a current version is let in");
    };
    registry.confirm(link, now, 600).unwrap();
    let linked = WireDaemonId::new("new").unwrap();
    assert!(registry.seen(&linked, 700).is_none(), "its link says when");
    assert!(registry
        .seen(&WireDaemonId::new("nobody").unwrap(), 700)
        .is_none());
}
