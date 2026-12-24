//! The `DaemonTemplate` and `DaemonInstance` CRD manifests (contracts/daemon-crds.md), assembled
//! from the schemars schemas of the spec and status types as `edge::crd` does. The chart's
//! `crds/daemontemplates.yaml` and `crds/daemoninstances.yaml` are these, as pretty JSON.

use serde_json::{json, Value};

use super::spec::{
    DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, DaemonTemplateStatus,
};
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

/// The CEL rule tying `parent` to the role.
pub const PARENT_RULE: &str = "self.role == 'worker' ? has(self.parent) : !has(self.parent)";
/// The CEL rule keeping every spec field but `suspended` as created.
pub const IMMUTABLE_RULE: &str = "oldSelf.templateRef == self.templateRef && oldSelf.role == self.role && oldSelf.daemonId == self.daemonId && oldSelf.displayName == self.displayName && has(oldSelf.parent) == has(self.parent) && (!has(self.parent) || oldSelf.parent == self.parent)";

fn manifest(
    kind: &str,
    plural: &str,
    short: &str,
    spec: Value,
    status: Value,
    columns: Value,
) -> Value {
    json!({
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
                "subresources": {"status": {}},
                "additionalPrinterColumns": columns,
                "schema": {"openAPIV3Schema": {
                    "type": "object",
                    "required": ["spec"],
                    "properties": {"spec": spec, "status": status}
                }}
            }]
        }
    })
}

/// The `daemontemplates.micold.dev` CRD.
pub fn template_manifest() -> Value {
    manifest(
        TEMPLATE_KIND,
        TEMPLATE_PLURAL,
        "dtpl",
        schema_of::<DaemonTemplateSpec>(),
        schema_of::<DaemonTemplateStatus>(),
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
    spec["x-kubernetes-validations"] = json!([
        {"rule": PARENT_RULE, "message": "parent is required for a worker and forbidden for a coordinator"},
        {"rule": IMMUTABLE_RULE, "message": "only spec.suspended may change"}
    ]);
    let mut status = schema_of::<DaemonInstanceStatus>();
    status["required"] = json!(["phase"]);
    manifest(
        INSTANCE_KIND,
        INSTANCE_PLURAL,
        "dinst",
        spec,
        status,
        json!([
            {"name": "Role", "type": "string", "jsonPath": ".spec.role"},
            {"name": "Phase", "type": "string", "jsonPath": ".status.phase"},
            {"name": "Reason", "type": "string", "jsonPath": ".status.reason"},
            {"name": "Pod", "type": "string", "jsonPath": ".status.podName"},
            {"name": "Age", "type": "date", "jsonPath": ".metadata.creationTimestamp"}
        ]),
    )
}
