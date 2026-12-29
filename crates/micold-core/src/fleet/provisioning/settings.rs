//! Per-kind settings and their pure validation (data-model.md, *KindSettings*).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ProvisionKind;

/// One invalid field and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FieldError {
    /// The field's name.
    pub field: String,
    /// Why it is refused.
    pub reason: String,
}

/// A credential a Kubernetes daemon may receive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AllowedSecret {
    /// One AI CLI's sign-in.
    SignIn {
        /// The CLI's name.
        cli: String,
    },
    /// A registry pull secret in the sessions namespace.
    RegistryPull {
        /// The secret's name.
        name: String,
    },
}

/// The settings of a pod daemon; the namespace is the chart's, never a field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KubernetesSettings {
    /// The image.
    pub image: String,
    /// The volume size, a Kubernetes quantity.
    pub storage_size: String,
    /// The storage class; the cluster default when absent.
    #[serde(default)]
    pub storage_class: Option<String>,
    /// Processor request, millicpus.
    pub cpu_milli: u32,
    /// Processor limit, millicpus, where it is another one than the request (#3143). As
    /// `memory_limit_bytes`, only for a pod of a template.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub cpu_limit_milli: Option<u32>,
    /// Memory request, bytes.
    pub memory_bytes: u64,
    /// Memory limit, bytes, where it is another one than the request (#3110). It is only for a pod
    /// of a template: no client sends it, and its absence keeps the hash of every other pod.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub memory_limit_bytes: Option<u64>,
    /// The credentials the pod may receive.
    #[serde(default)]
    pub allowed_secrets: Vec<AllowedSecret>,
    /// The repository to clone into the pod.
    #[serde(default)]
    pub project_repo: Option<String>,
}

/// The settings of one provisioned daemon, tagged by kind. Never holds a secret value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KindSettings {
    /// A pod in the orchestrator's cluster.
    Kubernetes(KubernetesSettings),
}

impl KindSettings {
    /// The kind these settings are for.
    pub fn kind(&self) -> ProvisionKind {
        match self {
            Self::Kubernetes(_) => ProvisionKind::Kubernetes,
        }
    }
}

/// The longest name, in characters.
pub const NAME_MAX: usize = 80;

fn error(field: &str, reason: &str) -> FieldError {
    FieldError {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn check_name(name: &str, out: &mut Vec<FieldError>) {
    let length = name.chars().count();
    if length == 0 || length > NAME_MAX {
        out.push(error("name", "must be 1 to 80 characters"));
    } else if name.chars().any(char::is_control) {
        out.push(error("name", "must not contain control characters"));
    }
}

fn check_positive(field: &str, positive: bool, out: &mut Vec<FieldError>) {
    if !positive {
        out.push(error(field, "must be a positive number"));
    }
}

/// Whether `text` is a non-zero Kubernetes quantity: digits, an optional fraction and an
/// optional binary (`Ki`..`Ei`) or decimal (`m`, `k`..`E`) suffix.
pub(crate) fn is_quantity(text: &str) -> bool {
    let digits_end = text
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(text.len());
    let (number, suffix) = text.split_at(digits_end);
    let mut parts = number.splitn(2, '.');
    let whole = parts.next().unwrap_or("");
    let fraction = parts.next();
    let well_formed = !whole.is_empty()
        && fraction.is_none_or(|f| !f.is_empty() && !f.contains('.'))
        && matches!(
            suffix,
            "" | "m" | "k" | "M" | "G" | "T" | "P" | "E" | "Ki" | "Mi" | "Gi" | "Ti" | "Pi" | "Ei"
        );
    well_formed && number.chars().any(|c| c.is_ascii_digit() && c != '0')
}

/// Every problem with `name` and `settings`; nothing is stored when any is returned.
pub fn validate(name: &str, settings: &KindSettings) -> Result<(), Vec<FieldError>> {
    let mut out = Vec::new();
    check_name(name, &mut out);
    let KindSettings::Kubernetes(pod) = settings;
    if blank(&pod.image) {
        out.push(error("image", "must not be empty"));
    }
    if !is_quantity(pod.storage_size.trim()) {
        out.push(error(
            "storage_size",
            "must be a Kubernetes quantity like 10Gi",
        ));
    }
    check_positive("cpu_milli", pod.cpu_milli > 0, &mut out);
    check_positive("memory_bytes", pod.memory_bytes > 0, &mut out);
    if out.is_empty() {
        Ok(())
    } else {
        Err(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pod() -> KubernetesSettings {
        KubernetesSettings {
            image: "registry.example/daemon:1".into(),
            storage_size: "10Gi".into(),
            storage_class: None,
            cpu_milli: 2000,
            cpu_limit_milli: None,
            memory_bytes: 4 << 30,
            memory_limit_bytes: None,
            allowed_secrets: vec![],
            project_repo: None,
        }
    }

    fn kube() -> KindSettings {
        KindSettings::Kubernetes(pod())
    }

    fn fields(result: Result<(), Vec<FieldError>>) -> Vec<String> {
        result.unwrap_err().into_iter().map(|e| e.field).collect()
    }

    #[test]
    fn the_only_kind_round_trips_its_string() {
        assert_eq!(ProvisionKind::ALL, [ProvisionKind::Kubernetes]);
        for kind in ProvisionKind::ALL {
            assert_eq!(ProvisionKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ProvisionKind::parse("ssh"), None);
        assert_eq!(ProvisionKind::parse("container"), None);
        assert_eq!(kube().kind(), ProvisionKind::Kubernetes);
    }

    #[test]
    fn valid_settings_pass() {
        assert_eq!(validate("box", &kube()), Ok(()));
    }

    #[test]
    fn a_name_is_one_to_eighty_characters_without_control_characters() {
        assert_eq!(fields(validate("", &kube())), ["name"]);
        assert_eq!(fields(validate(&"a".repeat(81), &kube())), ["name"]);
        assert_eq!(validate(&"a".repeat(80), &kube()), Ok(()));
        assert_eq!(fields(validate("a\nb", &kube())), ["name"]);
        assert_eq!(fields(validate("a\u{7f}b", &kube())), ["name"]);
    }

    #[test]
    fn every_error_is_returned_not_only_the_first() {
        let bad = KindSettings::Kubernetes(KubernetesSettings {
            image: " ".into(),
            storage_size: "lots".into(),
            cpu_milli: 0,
            memory_bytes: 0,
            ..pod()
        });
        assert_eq!(
            fields(validate("", &bad)),
            ["name", "image", "storage_size", "cpu_milli", "memory_bytes"]
        );
    }

    #[test]
    fn a_storage_size_is_a_non_zero_quantity() {
        for good in ["10Gi", "500Mi", "1", "1.5Gi", "100m", "2T"] {
            assert!(is_quantity(good), "{good}");
        }
        for bad in [
            "", "lots", "0", "0Gi", "Gi", "1.", ".5Gi", "1.2.3", "10GB", "1 Gi",
        ] {
            assert!(!is_quantity(bad), "{bad}");
        }
    }

    #[test]
    fn settings_carry_no_namespace_field() {
        let json = serde_json::to_string(&kube()).unwrap();
        assert!(!json.contains("namespace"), "{json}");
    }

    #[test]
    fn settings_round_trip_through_json_tagged_by_kind() {
        let json = serde_json::to_value(kube()).unwrap();
        assert_eq!(json["kind"], "kubernetes");
        assert_eq!(json["image"], "registry.example/daemon:1");
        let back: KindSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back, kube());
    }

    /// #3110 R2.
    #[test]
    fn a_memory_limit_is_written_only_when_it_is_there_and_never_read() {
        let absent = serde_json::to_value(pod()).unwrap();
        assert!(absent.get("memory_limit_bytes").is_none(), "{absent}");
        let apart = KubernetesSettings {
            memory_limit_bytes: Some(6 << 30),
            ..pod()
        };
        let json = serde_json::to_value(&apart).unwrap();
        assert_eq!(json["memory_limit_bytes"], 6_u64 << 30);
        let back: KubernetesSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back, pod());
        let schema = serde_json::to_string(&schemars::schema_for!(KubernetesSettings)).unwrap();
        assert!(!schema.contains("memory_limit_bytes"), "{schema}");
    }

    #[test]
    fn other_kinds_do_not_parse() {
        let ssh = serde_json::json!({"kind": "ssh", "host": "h", "port": 22, "user": "u"});
        assert!(serde_json::from_value::<KindSettings>(ssh).is_err());
    }
}
