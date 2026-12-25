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
