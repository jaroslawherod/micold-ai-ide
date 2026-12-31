//! Contract tests of the `DaemonTemplate`/`DaemonInstance` CRDs (#2689, contracts/daemon-crds.md):
//! the committed chart files are the generated manifests, the schema is structural and closed,
//! the fixtures are accepted, pruned or rejected as the contract says, and no reason or event text
//! can carry a token (FR-012).

use std::path::{Path, PathBuf};

use micold_core::fleet::daemon_instance::crd::{
    instance_manifest, settings_manifest, template_manifest, IMMUTABLE_RULE, KEEP_LAST_SIZE_RULE,
    PARENT_RULE, PROJECT_RULE, SETTINGS_REF_RULE,
};
use micold_core::fleet::daemon_instance::{DaemonInstanceSpec, Reason};
use serde_json::{json, Value};

fn chart_crd(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../deploy/helm/micold/crds")
        .join(file)
}

/// The committed CRDs equal the generated ones. Regenerate with
/// `MICOLD_UPDATE_CRD=1 cargo test -p micold-core --test daemon_instance_crd`.
#[test]
fn committed_crds_match_the_generated_ones() {
    for (file, manifest) in [
        ("daemontemplates.yaml", template_manifest()),
        ("daemoninstances.yaml", instance_manifest()),
        ("workersettings.yaml", settings_manifest()),
    ] {
        let path = chart_crd(file);
        let want = serde_json::to_string_pretty(&manifest).unwrap() + "\n";
        if std::env::var_os("MICOLD_UPDATE_CRD").is_some() {
            std::fs::write(&path, &want).unwrap();
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            have == want,
            "{file} is stale: rerun with MICOLD_UPDATE_CRD=1"
        );
    }
}

fn walk(node: &Value, path: &str, bad: &mut Vec<String>) {
    let Some(map) = node.as_object() else { return };
    for key in [
        "oneOf",
        "anyOf",
        "allOf",
        "$ref",
        "x-kubernetes-preserve-unknown-fields",
    ] {
        if map.contains_key(key) {
            bad.push(format!("{path}.{key}"));
        }
    }
    if map.get("additionalProperties").is_some() && map.contains_key("properties") {
        bad.push(format!("{path}: additionalProperties beside properties"));
    }
    if map.get("type") == Some(&json!("array"))
        && map.get("items").and_then(|i| i.get("type")).is_none()
    {
        bad.push(format!("{path}.items has no type"));
    }
    for (key, value) in map {
        walk(value, &format!("{path}.{key}"), bad);
    }
}

#[test]
fn both_schemas_are_structural() {
    for manifest in [template_manifest(), instance_manifest()] {
        let mut bad = Vec::new();
        walk(&manifest, "crd", &mut bad);
        assert!(bad.is_empty(), "not structural: {bad:?}");
        let version = &manifest["spec"]["versions"][0];
        assert_eq!(manifest["spec"]["scope"], "Namespaced");
        assert_eq!(version["name"], "v1alpha1");
        assert_eq!(version["subresources"]["status"], json!({}));
    }
}

#[test]
fn the_instance_lists_name_role_phase_reason_pod_and_age() {
    let manifest = instance_manifest();
    let columns: Vec<_> = manifest["spec"]["versions"][0]["additionalPrinterColumns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["jsonPath"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        columns,
        [
            ".spec.role",
            ".status.phase",
            ".status.reason",
            ".status.podName",
            ".metadata.creationTimestamp"
        ]
    );
    assert_eq!(manifest["spec"]["names"]["shortNames"], json!(["dinst"]));
}

fn instance_spec_schema() -> Value {
    instance_manifest()["spec"]["versions"][0]["schema"]["openAPIV3Schema"]["properties"]["spec"]
        .clone()
}

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/daemon_instance")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The API server prunes a field the structural schema does not name (default field
/// validation); `kubectl --validate=strict` rejects it. Either way the listener never sees it.
#[test]
fn pod_fields_are_not_in_the_schema_and_are_pruned() {
    let schema = instance_spec_schema();
    let properties = schema["properties"].as_object().unwrap();
    let mut names: Vec<_> = properties.keys().cloned().collect();
    names.sort();
    assert_eq!(
        names,
        [
            "daemonId",
            "displayName",
            "keepLastSize",
            "parent",
            "role",
            "suspended",
            "templateRef",
            "workerSettingsRef"
        ]
    );
    for field in [
        "image",
        "command",
        "env",
        "volumes",
        "hostPath",
        "privileged",
        "serviceAccountName",
    ] {
        let raw = fixture(&format!("pruned-{field}.yaml"));
        assert!(raw["spec"].get(field).is_some());
        let spec: DaemonInstanceSpec = serde_json::from_value(raw["spec"].clone()).unwrap();
        let back = serde_json::to_value(&spec).unwrap();
        assert!(back.get(field).is_none(), "{field} survived");
    }
}

#[test]
fn the_accepted_fixture_is_accepted() {
    let raw = fixture("accepted.yaml");
    let spec: DaemonInstanceSpec = serde_json::from_value(raw["spec"].clone()).unwrap();
    assert_eq!(spec.refusal(), None);
}

#[test]
fn the_rejected_fixtures_are_rejected_by_the_schema_or_cel() {
    let schema = instance_spec_schema();
    let required: Vec<_> = schema["required"].as_array().unwrap().iter().collect();
    assert!(required.contains(&&json!("templateRef")));
    assert!(serde_json::from_value::<DaemonInstanceSpec>(
        fixture("rejected-no-template-ref.yaml")["spec"].clone()
    )
    .is_err());
    assert_eq!(
        schema["properties"]["daemonId"]["pattern"],
        "^[A-Za-z0-9_.-]{1,64}$"
    );
    let rules: Vec<_> = schema["x-kubernetes-validations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["rule"].as_str().unwrap())
        .collect();
    assert_eq!(
        rules,
        [
            PARENT_RULE,
            SETTINGS_REF_RULE,
            KEEP_LAST_SIZE_RULE,
            IMMUTABLE_RULE
        ]
    );
    for name in [
        "rejected-worker-without-parent.yaml",
        "rejected-coordinator-with-parent.yaml",
        "rejected-daemon-id-space.yaml",
    ] {
        let spec: DaemonInstanceSpec =
            serde_json::from_value(fixture(name)["spec"].clone()).unwrap();
        assert!(spec.refusal().is_some(), "{name} accepted");
    }
}

/// Only `suspended` and `keepLastSize` (#3079) may change: the transition rule compares every
/// other spec field.
#[test]
fn the_immutability_rule_covers_every_field_but_the_two_that_change() {
    let schema = instance_spec_schema();
    for field in schema["properties"].as_object().unwrap().keys() {
        let named = IMMUTABLE_RULE.contains(&format!("oldSelf.{field}"))
            || IMMUTABLE_RULE.contains(&format!("has(oldSelf.{field})"));
        assert_eq!(
            named,
            field != "suspended" && field != "keepLastSize",
            "{field}"
        );
    }
}

/// #3079: a boolean, off unless set, and for a worker only.
#[test]
fn keep_last_size_is_a_boolean_that_is_off_unless_set() {
    let schema = instance_spec_schema();
    let field = &schema["properties"]["keepLastSize"];
    assert_eq!(field["type"], "boolean");
    assert_eq!(field["default"], false);
    assert!(!schema["required"]
        .as_array()
        .unwrap()
        .contains(&json!("keepLastSize")));
}

/// FR-012: no reason message looks like a token or names one.
#[test]
fn no_reason_message_carries_a_token() {
    for reason in Reason::ALL {
        let text = reason.message();
        let long_word = text
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .any(|w| w.len() >= 24);
        assert!(!long_word, "{reason:?}: {text}");
        assert!(
            !text.contains("mct_") && !text.contains("Bearer"),
            "{reason:?}"
        );
    }
}

#[test]
fn the_template_defaults_and_bounds_are_in_the_schema() {
    let spec = &template_manifest()["spec"]["versions"][0]["schema"]["openAPIV3Schema"]
        ["properties"]["spec"];
    assert_eq!(spec["properties"]["maxInstances"]["default"], 10);
    assert_eq!(spec["properties"]["maxInstances"]["minimum"], 1);
    let coordinator = &spec["properties"]["roles"]["properties"]["coordinator"]["properties"];
    assert_eq!(
        coordinator["cpu"]["properties"]["requests"]["type"],
        "string"
    );
    assert_eq!(
        coordinator["memory"]["properties"]["limits"]["type"],
        "string"
    );
    assert_eq!(
        spec["properties"]["storage"]["properties"]["retention"]["enum"],
        json!(["delete", "keep"])
    );
}

/// #2996: a worker made before the upgrade gets the reference once; after that it stays.
#[test]
fn the_reference_to_the_projects_values_may_be_set_once() {
    assert!(IMMUTABLE_RULE.contains(
        "(!has(oldSelf.workerSettingsRef) || (has(self.workerSettingsRef) && \
         oldSelf.workerSettingsRef == self.workerSettingsRef))"
    ));
    let schema = instance_spec_schema();
    let required = schema["required"].as_array().unwrap();
    assert!(!required.contains(&json!("workerSettingsRef")));
    assert_eq!(
        schema["properties"]["workerSettingsRef"]["required"],
        json!(["name"])
    );
}

/// #2996, data-model.md: one object per project, whose lists merge by their key.
#[test]
fn worker_settings_keep_their_project_and_their_lists_have_unique_keys() {
    let manifest = settings_manifest();
    let mut bad = Vec::new();
    walk(&manifest, "crd", &mut bad);
    assert!(bad.is_empty(), "not structural: {bad:?}");
    assert_eq!(manifest["metadata"]["name"], "workersettings.micold.dev");
    assert_eq!(manifest["spec"]["scope"], "Namespaced");
    let version = &manifest["spec"]["versions"][0];
    assert_eq!(version["name"], "v1alpha1");
    let spec = &version["schema"]["openAPIV3Schema"]["properties"]["spec"];
    assert_eq!(spec["required"], json!(["project"]));
    assert_eq!(spec["x-kubernetes-validations"][0]["rule"], PROJECT_RULE);
    for (list, key) in [
        ("changes", "setting"),
        ("env", "name"),
        ("skills", "name"),
        ("hooks", "name"),
        ("mcpServers", "name"),
    ] {
        let field = &spec["properties"][list];
        assert_eq!(field["type"], "array", "{list}");
        assert_eq!(field["x-kubernetes-list-type"], "map", "{list}");
        assert_eq!(field["x-kubernetes-list-map-keys"], json!([key]), "{list}");
        let required = field["items"]["required"].as_array().unwrap();
        assert!(required.contains(&json!(key)), "{list}");
    }
}

#[test]
fn worker_settings_texts_are_at_most_64_kib() {
    let manifest = settings_manifest();
    let fields = &manifest["spec"]["versions"][0]["schema"]["openAPIV3Schema"]["properties"]
        ["spec"]["properties"];
    for text in ["startupScript", "instructions"] {
        assert_eq!(
            fields[text]["properties"]["value"]["maxLength"], 65536,
            "{text}"
        );
    }
    for list in ["skills", "hooks", "mcpServers"] {
        let content = &fields[list]["items"]["properties"]["content"];
        assert_eq!(content["maxLength"], 65536, "{list}");
    }
}

/// #2996 FR-017: the limits are optional, with the defaults in the schema.
#[test]
fn the_template_has_worker_limits_with_defaults() {
    let spec = &template_manifest()["spec"]["versions"][0]["schema"]["openAPIV3Schema"]
        ["properties"]["spec"];
    assert!(!spec["required"]
        .as_array()
        .unwrap()
        .contains(&json!("workerLimits")));
    let limits = &spec["properties"]["workerLimits"]["properties"];
    assert_eq!(
        limits["memory"]["default"],
        json!({"min": "1Gi", "max": "12Gi"})
    );
    assert_eq!(limits["cpu"]["default"], json!({"min": "500m", "max": "8"}));
}
