//! The `Edge` custom resource (`micold.dev/v1`, data-model.md, contracts/edge-crd.md): the types
//! and the CRD manifest generated from them. `micold-core` has no Kubernetes client, so the CRD
//! is assembled here from the schemars schemas of [`EdgeSpec`] and [`EdgeStatus`].

use schemars::generate::SchemaSettings;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::ServerName;

/// The CRD's API group.
pub const GROUP: &str = "micold.dev";
/// The CRD's version.
pub const VERSION: &str = "v1";
/// The CRD's kind.
pub const KIND: &str = "Edge";
/// The CRD's plural, and with the group its name.
pub const PLURAL: &str = "edges";
/// The longest `spec.customer`, in characters.
pub const MAX_CUSTOMER_CHARS: usize = 80;

fn both_servers() -> Vec<ServerName> {
    ServerName::ALL.to_vec()
}

/// A reference to a certificate Secret; reserved, refused by validation in M1 (FR-012).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CertificateRef {
    /// The Secret's name.
    pub secret_name: String,
}

/// The desired state of an edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EdgeSpec {
    /// The customer, shown in the UI (1 to 80 characters).
    #[schemars(length(min = 1, max = 80))]
    pub customer: String,
    /// The MCP servers the edge exposes; both when absent.
    #[serde(default = "both_servers")]
    pub servers: Vec<ServerName>,
    /// Reserved: M1 refuses a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate_ref: Option<CertificateRef>,
}

impl EdgeSpec {
    /// Why the spec is not acceptable, as the CRD's validation says it.
    pub fn refusal(&self) -> Option<&'static str> {
        let chars = self.customer.chars().count();
        if !(1..=MAX_CUSTOMER_CHARS).contains(&chars) {
            Some("spec.customer must be 1 to 80 characters")
        } else if self.certificate_ref.is_some() {
            Some("spec.certificateRef is not supported yet")
        } else {
            None
        }
    }
}

/// Whether an edge's link is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Phase {
    /// A valid link is up.
    Online,
    /// No link; see the reason.
    Offline,
}

/// Why an edge is `Offline` (or a refusal recorded on it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Reason {
    /// It never connected.
    NeverConnected,
    /// Its link closed.
    LinkClosed,
    /// Its certificate expired.
    CertificateExpired,
    /// A certificate matched no `Edge`.
    CertificateNotEnrolled,
    /// A second enrollment or link claimed a bound name.
    DuplicateName,
}

/// The observed state of an edge, written only by the controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EdgeStatus {
    /// Online or offline.
    pub phase: Phase,
    /// Last time the link was seen alive, RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
    /// Why offline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    /// The spec generation this status answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_generation: Option<i64>,
}

pub(crate) fn schema_of<T: JsonSchema>() -> Value {
    let settings = SchemaSettings::openapi3().with(|s| s.inline_subschemas = true);
    let mut schema = serde_json::to_value(settings.into_generator().into_root_schema_for::<T>())
        .expect("a schema is JSON");
    if let Some(object) = schema.as_object_mut() {
        for key in ["$schema", "title", "description"] {
            object.remove(key);
        }
    }
    make_structural(&mut schema);
    schema
}

/// Rewrites what schemars emits for documented enums and `Option`s into the structural form a
/// CRD requires (the API server refuses `type` and `description` inside `oneOf`/`anyOf`):
/// `oneOf` of single-value string enums becomes one `{"type": "string", "enum": [...]}`, and
/// `anyOf: [X, null]` becomes `X` with `nullable: true`.
fn make_structural(node: &mut Value) {
    match node {
        Value::Array(items) => items.iter_mut().for_each(make_structural),
        Value::Object(map) => {
            map.values_mut().for_each(make_structural);
            if let Some(values) = string_enum_values(map.get("oneOf")) {
                map.remove("oneOf");
                map.insert("type".into(), json!("string"));
                map.insert("enum".into(), Value::Array(values));
            }
            if let Some(inner) = nullable_inner(map.get("anyOf")) {
                map.remove("anyOf");
                map.insert("nullable".into(), json!(true));
                for (key, value) in inner {
                    map.entry(key).or_insert(value);
                }
            }
        }
        _ => {}
    }
}

/// The values of a `oneOf` whose branches are all string enums, in order.
fn string_enum_values(one_of: Option<&Value>) -> Option<Vec<Value>> {
    let branches = one_of?.as_array()?;
    let mut values = Vec::new();
    for branch in branches {
        if branch.get("type") != Some(&json!("string")) {
            return None;
        }
        values.extend(branch.get("enum")?.as_array()?.iter().cloned());
    }
    Some(values)
}

/// `X`'s keys out of `anyOf: [X, {"enum": [null], "nullable": true}]`.
fn nullable_inner(any_of: Option<&Value>) -> Option<serde_json::Map<String, Value>> {
    let [inner, null] = any_of?.as_array()?.as_slice() else {
        return None;
    };
    (null.get("enum") == Some(&json!([null])))
        .then(|| inner.as_object().cloned())
        .flatten()
}

/// The CRD manifest, as `deploy/helm/micold/crds/edge.yaml` holds it (as JSON).
pub fn crd() -> Value {
    let mut spec = schema_of::<EdgeSpec>();
    spec["x-kubernetes-validations"] = json!([
        {"rule": "!has(self.certificateRef)", "message": "spec.certificateRef is not supported yet"}
    ]);
    let mut status = schema_of::<EdgeStatus>();
    status["required"] = json!(["phase"]);
    json!({
        "apiVersion": "apiextensions.k8s.io/v1",
        "kind": "CustomResourceDefinition",
        "metadata": {"name": format!("{PLURAL}.{GROUP}")},
        "spec": {
            "group": GROUP,
            "scope": "Namespaced",
            "names": {"kind": KIND, "plural": PLURAL, "singular": "edge", "listKind": "EdgeList"},
            "versions": [{
                "name": VERSION,
                "served": true,
                "storage": true,
                "subresources": {"status": {}},
                "additionalPrinterColumns": [
                    {"name": "Customer", "type": "string", "jsonPath": ".spec.customer"},
                    {"name": "Phase", "type": "string", "jsonPath": ".status.phase"},
                    {"name": "Last seen", "type": "string", "jsonPath": ".status.lastSeen"},
                    {"name": "Reason", "type": "string", "jsonPath": ".status.reason"}
                ],
                "schema": {"openAPIV3Schema": {
                    "type": "object",
                    "required": ["spec"],
                    "properties": {"spec": spec, "status": status}
                }}
            }]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed chart CRD is `crd()` as pretty JSON (valid YAML). Regenerate with
    /// `MICOLD_UPDATE_CRD=1 cargo test -p micold-core committed_crd`.
    #[test]
    fn committed_crd_matches_the_generated_one() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../deploy/helm/micold/crds/edge.yaml"
        );
        let want = serde_json::to_string_pretty(&crd()).unwrap() + "\n";
        if std::env::var_os("MICOLD_UPDATE_CRD").is_some() {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, &want).unwrap();
        }
        let have = std::fs::read_to_string(path).expect("deploy/helm/micold/crds/edge.yaml");
        assert!(
            have == want,
            "edge.yaml is stale: rerun with MICOLD_UPDATE_CRD=1"
        );
    }

    /// The API server rejects a CRD schema that is not structural: no `type`/`description`
    /// inside `oneOf`/`anyOf`, and `type` on every array's `items`.
    #[test]
    fn the_generated_schema_is_structural() {
        fn walk(node: &Value, path: &str, bad: &mut Vec<String>) {
            let Some(map) = node.as_object() else { return };
            for key in ["oneOf", "anyOf", "allOf"] {
                if map.contains_key(key) {
                    bad.push(format!("{path}.{key}"));
                }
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
        let mut bad = Vec::new();
        walk(&crd(), "crd", &mut bad);
        assert!(bad.is_empty(), "not structural: {bad:?}");
    }

    #[test]
    fn the_spec_defaults_to_both_servers_and_camel_case() {
        let spec: EdgeSpec = serde_json::from_value(json!({"customer": "Acme"})).unwrap();
        assert_eq!(spec.servers, ServerName::ALL);
        assert!(spec.certificate_ref.is_none());
        let with_ref: EdgeSpec =
            serde_json::from_value(json!({"customer": "A", "certificateRef": {"secretName": "s"}}))
                .unwrap();
        assert_eq!(
            with_ref.refusal(),
            Some("spec.certificateRef is not supported yet")
        );
    }

    #[test]
    fn the_customer_is_one_to_eighty_characters() {
        let spec = |customer: String| EdgeSpec {
            customer,
            servers: both_servers(),
            certificate_ref: None,
        };
        assert!(spec(String::new()).refusal().is_some());
        assert!(spec("x".repeat(81)).refusal().is_some());
        assert!(spec("x".repeat(80)).refusal().is_none());
    }

    #[test]
    fn the_status_uses_the_documented_words() {
        let status = EdgeStatus {
            phase: Phase::Offline,
            last_seen: None,
            reason: Some(Reason::NeverConnected),
            observed_generation: Some(2),
        };
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            json!({"phase": "Offline", "reason": "NeverConnected", "observedGeneration": 2})
        );
    }

    #[test]
    fn the_crd_is_namespaced_with_a_status_subresource_and_the_four_columns() {
        let crd = crd();
        assert_eq!(crd["metadata"]["name"], "edges.micold.dev");
        assert_eq!(crd["spec"]["scope"], "Namespaced");
        let version = &crd["spec"]["versions"][0];
        assert_eq!(version["subresources"]["status"], json!({}));
        let columns: Vec<_> = version["additionalPrinterColumns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        assert_eq!(columns, ["Customer", "Phase", "Last seen", "Reason"]);
        let spec = &version["schema"]["openAPIV3Schema"]["properties"]["spec"];
        assert_eq!(
            spec["x-kubernetes-validations"][0]["rule"],
            "!has(self.certificateRef)"
        );
        assert_eq!(spec["properties"]["customer"]["maxLength"], 80);
    }

    #[test]
    fn the_crd_schema_is_structural() {
        // A structural schema has no `$ref`, no type arrays and no `anyOf` at the top of a field.
        let text = serde_json::to_string(&crd()).unwrap();
        assert!(!text.contains("$ref"), "{text}");
        assert!(!text.contains(r#""type":["#), "{text}");
    }
}
