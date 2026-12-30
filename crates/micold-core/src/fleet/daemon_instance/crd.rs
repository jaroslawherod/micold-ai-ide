//! The `DaemonTemplate` and `DaemonInstance` CRD manifests (contracts/daemon-crds.md), assembled
//! from the schemars schemas of the spec and status types as `edge::crd` does. The chart's
//! `crds/daemontemplates.yaml` and `crds/daemoninstances.yaml` are these, as pretty JSON.

use serde_json::{json, Value};

use super::spec::{
    DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, DaemonTemplateStatus,
};
use super::worker_settings::WorkerSettingsSpec;
use crate::fleet::edge::crd::schema_of;

/// The API group.
pub const GROUP: &str = "micold.dev";
/// The version.
pub const VERSION: &str = "v1alpha1";
/// The template's kind.
pub const TEMPLATE_KIND: &str = "DaemonTemplate";
/// The template's plural.
pub const TEMPLATE_PLURAL: &str = "daemontemplates";
/// The instance's kind.
pub const INSTANCE_KIND: &str = "DaemonInstance";
/// The instance's plural.
pub const INSTANCE_PLURAL: &str = "daemoninstances";
/// The kind of a project's values for its workers (#2996).
pub const SETTINGS_KIND: &str = "WorkerSettings";
/// Its plural.
pub const SETTINGS_PLURAL: &str = "workersettings";

/// The CEL rule tying `parent` to the role.
pub const PARENT_RULE: &str = "self.role == 'worker' ? has(self.parent) : !has(self.parent)";
/// The CEL rule keeping the project's values to workers.
pub const SETTINGS_REF_RULE: &str = "self.role == 'worker' || !has(self.workerSettingsRef)";
/// The CEL rule keeping the last size to workers (#3079).
pub const KEEP_LAST_SIZE_RULE: &str =
    "self.role == 'worker' || !has(self.keepLastSize) || !self.keepLastSize";
/// The CEL rule keeping every spec field but `suspended` and `keepLastSize` as created; `workerSettingsRef` may be
/// set once, for the workers there were before it (#2996).
pub const IMMUTABLE_RULE: &str = "oldSelf.templateRef == self.templateRef && oldSelf.role == self.role && oldSelf.daemonId == self.daemonId && oldSelf.displayName == self.displayName && has(oldSelf.parent) == has(self.parent) && (!has(self.parent) || oldSelf.parent == self.parent) && (!has(oldSelf.workerSettingsRef) || (has(self.workerSettingsRef) && oldSelf.workerSettingsRef == self.workerSettingsRef))";
/// The CEL rule keeping a `WorkerSettings` with its project.
pub const PROJECT_RULE: &str = "oldSelf.project == self.project";

fn manifest(
    kind: &str,
    plural: &str,
    short: &str,
    spec: Value,
    status: Option<Value>,
    columns: Value,
) -> Value {
    let mut manifest = json!({
        "apiVersion": "apiextensions.k8s.io/v1",
        "kind": "CustomResourceDefinition",
        "metadata": {"name": format!("{plural}.{GROUP}")},
        "spec": {
            "group": GROUP,
            "scope": "Namespaced",
            "names": {
                "kind": kind,
                "plural": plural,
                "singular": kind.to_ascii_lowercase(),
                "listKind": format!("{kind}List"),
                "shortNames": [short]
            },
            "versions": [{
                "name": VERSION,
                "served": true,
                "storage": true,
                "additionalPrinterColumns": columns,
                "schema": {"openAPIV3Schema": {
                    "type": "object",
                    "required": ["spec"],
                    "properties": {"spec": spec}
                }}
            }]
        }
    });
    if let Some(status) = status {
        let version = &mut manifest["spec"]["versions"][0];
        version["subresources"] = json!({"status": {}});
        version["schema"]["openAPIV3Schema"]["properties"]["status"] = status;
    }
    manifest
}

/// The `daemontemplates.micold.dev` CRD.
pub fn template_manifest() -> Value {
    manifest(
        TEMPLATE_KIND,
        TEMPLATE_PLURAL,
        "dtpl",
        schema_of::<DaemonTemplateSpec>(),
        Some(schema_of::<DaemonTemplateStatus>()),
        json!([
            {"name": "Image", "type": "string", "jsonPath": ".spec.image"},
            {"name": "Max", "type": "integer", "jsonPath": ".spec.maxInstances"},
            {"name": "Instances", "type": "integer", "jsonPath": ".status.instances"},
            {"name": "Age", "type": "date", "jsonPath": ".metadata.creationTimestamp"}
        ]),
    )
}

/// The `daemoninstances.micold.dev` CRD.
pub fn instance_manifest() -> Value {
    let mut spec = schema_of::<DaemonInstanceSpec>();
    // Left out of an object when false, so the derived schema names no default (#3079).
    spec["properties"]["keepLastSize"]["default"] = json!(false);
    spec["x-kubernetes-validations"] = json!([
        {"rule": PARENT_RULE, "message": "parent is required for a worker and forbidden for a coordinator"},
        {"rule": SETTINGS_REF_RULE, "message": "workerSettingsRef is for a worker only"},
        {"rule": KEEP_LAST_SIZE_RULE, "message": "keepLastSize is for a worker only"},
        {"rule": IMMUTABLE_RULE, "message": "only spec.suspended and spec.keepLastSize may change, and spec.workerSettingsRef be set once"}
    ]);
    let mut status = schema_of::<DaemonInstanceStatus>();
    status["required"] = json!(["phase"]);
    manifest(
        INSTANCE_KIND,
        INSTANCE_PLURAL,
        "dinst",
        spec,
        Some(status),
        json!([
            {"name": "Role", "type": "string", "jsonPath": ".spec.role"},
            {"name": "Phase", "type": "string", "jsonPath": ".status.phase"},
            {"name": "Reason", "type": "string", "jsonPath": ".status.reason"},
            {"name": "Pod", "type": "string", "jsonPath": ".status.podName"},
            {"name": "Age", "type": "date", "jsonPath": ".metadata.creationTimestamp"}
        ]),
    )
}

/// The `workersettings.micold.dev` CRD (#2996).
pub fn settings_manifest() -> Value {
    let mut spec = schema_of::<WorkerSettingsSpec>();
    spec["x-kubernetes-validations"] =
        json!([{"rule": PROJECT_RULE, "message": "spec.project never changes"}]);
    for (list, key) in [
        ("env", "name"),
        ("skills", "name"),
        ("hooks", "name"),
        ("mcpServers", "name"),
        ("changes", "setting"),
    ] {
        let list = &mut spec["properties"][list];
        list["x-kubernetes-list-type"] = json!("map");
        list["x-kubernetes-list-map-keys"] = json!([key]);
    }
    manifest(
        SETTINGS_KIND,
        SETTINGS_PLURAL,
        "wset",
        spec,
        None,
        json!([
            {"name": "Project", "type": "string", "jsonPath": ".spec.project"},
            {"name": "Memory", "type": "string", "jsonPath": ".spec.memory.value"},
            {"name": "CPU", "type": "string", "jsonPath": ".spec.cpu.value"},
            {"name": "Model", "type": "string", "jsonPath": ".spec.model.value"},
            {"name": "Age", "type": "date", "jsonPath": ".metadata.creationTimestamp"}
        ]),
    )
}
