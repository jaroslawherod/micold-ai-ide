//! Per-kind settings and their pure validation (data-model.md, *KindSettings*).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ProvisionKind;
use crate::sandbox::CredentialShare;

/// One invalid field and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FieldError {
    /// The field's name.
    pub field: String,
    /// Why it is refused.
    pub reason: String,
}

/// Which image a container daemon starts from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageSelection {
    /// The pinned basic image.
    Basic,
    /// A reference the runtime pulls.
    Reference {
        /// The reference.
        reference: String,
    },
    /// An archive uploaded to the orchestrator, named by its sha256.
    Archive {
        /// The sha256 the upload returned.
        sha256: String,
    },
}

/// A container's resource limits; `None` leaves the runtime's default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResourceLimits {
    /// Processor share, millicpus.
    #[serde(default)]
    pub cpu_milli: Option<u32>,
    /// Memory ceiling, bytes.
    #[serde(default)]
    pub memory_bytes: Option<u64>,
    /// Process-count ceiling.
    #[serde(default)]
    pub pids: Option<u32>,
    /// Writable-storage ceiling, bytes.
    #[serde(default)]
    pub storage_bytes: Option<u64>,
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

/// The settings of one provisioned daemon, one variant per kind. Never holds a secret value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KindSettings {
    /// A container on the orchestrator's host.
    Container {
        /// The image.
        image: ImageSelection,
        /// Resource limits.
        #[serde(default)]
        limits: ResourceLimits,
        /// The AI CLIs to install.
        #[serde(default)]
        ai_clis: Vec<String>,
        /// Host credentials shared with the container.
        #[serde(default)]
        credential_shares: Vec<CredentialShare>,
    },
    /// A host reached over SSH.
    Ssh {
        /// The host name or address.
        host: String,
        /// The SSH port, 1 to 65535.
        port: u32,
        /// The login user.
        user: String,
        /// The AI CLIs to install.
        #[serde(default)]
        ai_clis: Vec<String>,
    },
    /// A pod in the orchestrator's cluster; the namespace is the chart's, never a field.
    Kubernetes {
        /// The image.
        image: String,
        /// The volume size, a Kubernetes quantity.
        storage_size: String,
        /// The storage class; the cluster default when absent.
        #[serde(default)]
        storage_class: Option<String>,
        /// Processor request, millicpus.
        cpu_milli: u32,
        /// Memory request, bytes.
        memory_bytes: u64,
        /// The AI CLIs to install.
        #[serde(default)]
        ai_clis: Vec<String>,
        /// The credentials the pod may receive.
        #[serde(default)]
        allowed_secrets: Vec<AllowedSecret>,
        /// The repository to clone into the pod.
        #[serde(default)]
        project_repo: Option<String>,
    },
}

impl KindSettings {
    /// The kind these settings are for.
    pub fn kind(&self) -> ProvisionKind {
        match self {
            Self::Container { .. } => ProvisionKind::Container,
            Self::Ssh { .. } => ProvisionKind::Ssh,
            Self::Kubernetes { .. } => ProvisionKind::Kubernetes,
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

fn check_ai_clis(names: &[String], out: &mut Vec<FieldError>) {
    let known = |name: &String| {
        serde_json::from_value::<crate::session::AiCli>(serde_json::Value::String(name.clone()))
            .is_ok()
    };
    if !names.iter().all(known) {
        out.push(error("ai_clis", "names an AI CLI this build does not know"));
    }
}

fn check_positive<T: Copy + PartialEq + Default>(
    field: &str,
    value: Option<T>,
    out: &mut Vec<FieldError>,
) {
    if value == Some(T::default()) {
        out.push(error(field, "must be a positive number"));
    }
}

/// Every problem with `name` and `settings`; nothing is stored when any is returned.
pub fn validate(name: &str, settings: &KindSettings) -> Result<(), Vec<FieldError>> {
    let mut out = Vec::new();
    check_name(name, &mut out);
    match settings {
        KindSettings::Container {
            image,
            limits,
            ai_clis,
            ..
        } => {
            match image {
                ImageSelection::Basic => {}
                ImageSelection::Reference { reference } => {
                    if blank(reference) {
                        out.push(error("image", "must not be empty"));
                    } else if crate::sandbox::basic_image::is_released_image(reference.trim()) {
                        out.push(error(
                            "image",
                            crate::sandbox::image::RELEASED_IMAGE_REFUSED,
                        ));
                    }
                }
                ImageSelection::Archive { sha256 } => {
                    if blank(sha256) {
                        out.push(error("image", "names no uploaded archive"));
                    }
                }
            }
            check_positive("limits.cpu_milli", limits.cpu_milli, &mut out);
            check_positive("limits.memory_bytes", limits.memory_bytes, &mut out);
            check_positive("limits.pids", limits.pids, &mut out);
            check_positive("limits.storage_bytes", limits.storage_bytes, &mut out);
            check_ai_clis(ai_clis, &mut out);
        }
        KindSettings::Ssh {
            host,
            port,
            user,
            ai_clis,
        } => {
            if blank(host) {
                out.push(error("host", "must not be empty"));
            }
            if !(1..=65535).contains(port) {
                out.push(error("port", "must be 1 to 65535"));
            }
            if blank(user) {
                out.push(error("user", "must not be empty"));
            }
            check_ai_clis(ai_clis, &mut out);
        }
        KindSettings::Kubernetes {
            image,
            storage_size,
            cpu_milli,
            memory_bytes,
            ai_clis,
            ..
        } => {
            if blank(image) {
                out.push(error("image", "must not be empty"));
            } else if crate::sandbox::basic_image::is_released_image(image.trim()) {
                out.push(error(
                    "image",
                    crate::sandbox::image::RELEASED_IMAGE_REFUSED,
                ));
            }
            if crate::kube::settings::Quantity::parse_k8s(storage_size).is_none_or(|q| q.0 == 0) {
                out.push(error(
                    "storage_size",
                    "must be a Kubernetes quantity like 10Gi",
                ));
            }
            check_positive("cpu_milli", Some(*cpu_milli), &mut out);
            check_positive("memory_bytes", Some(*memory_bytes), &mut out);
            check_ai_clis(ai_clis, &mut out);
        }
    }
    if out.is_empty() {
        Ok(())
    } else {
        Err(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestrator::provisioning::ProvisionKind;

    fn container() -> KindSettings {
        KindSettings::Container {
            image: ImageSelection::Basic,
            limits: ResourceLimits::default(),
            ai_clis: vec!["claude_code".into()],
            credential_shares: vec![],
        }
    }

    fn ssh(host: &str, port: u32) -> KindSettings {
        KindSettings::Ssh {
            host: host.into(),
            port,
            user: "dev".into(),
            ai_clis: vec![],
        }
    }

    fn kube() -> KindSettings {
        KindSettings::Kubernetes {
            image: "ghcr.io/x/y:1".into(),
            storage_size: "10Gi".into(),
            storage_class: None,
            cpu_milli: 2000,
            memory_bytes: 4 << 30,
            ai_clis: vec![],
            allowed_secrets: vec![],
            project_repo: None,
        }
    }

    fn fields(result: Result<(), Vec<FieldError>>) -> Vec<String> {
        result.unwrap_err().into_iter().map(|e| e.field).collect()
    }

    #[test]
    fn kinds_round_trip_their_strings() {
        for kind in ProvisionKind::ALL {
            assert_eq!(ProvisionKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ProvisionKind::parse("host"), None);
        assert_eq!(ProvisionKind::Kubernetes.as_str(), "kubernetes");
    }

    #[test]
    fn each_variant_reports_its_kind() {
        assert_eq!(container().kind(), ProvisionKind::Container);
        assert_eq!(ssh("h", 22).kind(), ProvisionKind::Ssh);
        assert_eq!(kube().kind(), ProvisionKind::Kubernetes);
    }

    #[test]
    fn valid_settings_pass() {
        assert_eq!(validate("box", &container()), Ok(()));
        assert_eq!(validate("box", &ssh("h.example", 22)), Ok(()));
        assert_eq!(validate("box", &kube()), Ok(()));
    }

    #[test]
    fn a_name_is_one_to_eighty_characters_without_control_characters() {
        assert_eq!(fields(validate("", &container())), ["name"]);
        assert_eq!(fields(validate(&"a".repeat(81), &container())), ["name"]);
        assert_eq!(validate(&"a".repeat(80), &container()), Ok(()));
        assert_eq!(fields(validate("a\nb", &container())), ["name"]);
        assert_eq!(fields(validate("a\u{7f}b", &container())), ["name"]);
    }

    #[test]
    fn every_error_is_returned_not_only_the_first() {
        let bad = KindSettings::Ssh {
            host: " ".into(),
            port: 0,
            user: "".into(),
            ai_clis: vec!["nope".into()],
        };
        assert_eq!(
            fields(validate("", &bad)),
            ["name", "host", "port", "user", "ai_clis"]
        );
    }

    #[test]
    fn ports_are_one_to_65535() {
        assert_eq!(fields(validate("a", &ssh("h", 0))), ["port"]);
        assert_eq!(fields(validate("a", &ssh("h", 65536))), ["port"]);
        assert_eq!(validate("a", &ssh("h", 65535)), Ok(()));
        assert_eq!(validate("a", &ssh("h", 1)), Ok(()));
    }

    #[test]
    fn container_image_and_limits_are_checked() {
        let mut bad = container();
        if let KindSettings::Container { image, limits, .. } = &mut bad {
            *image = ImageSelection::Reference {
                reference: " ".into(),
            };
            limits.cpu_milli = Some(0);
            limits.memory_bytes = Some(0);
            limits.pids = Some(0);
            limits.storage_bytes = Some(0);
        }
        assert_eq!(
            fields(validate("a", &bad)),
            [
                "image",
                "limits.cpu_milli",
                "limits.memory_bytes",
                "limits.pids",
                "limits.storage_bytes"
            ]
        );
    }

    #[test]
    fn the_released_daemon_image_is_refused() {
        let released = crate::sandbox::basic_image::RELEASED_IMAGE_REPOSITORIES[0];
        let settings = KindSettings::Container {
            image: ImageSelection::Reference {
                reference: format!("{released}:1"),
            },
            limits: ResourceLimits::default(),
            ai_clis: vec![],
            credential_shares: vec![],
        };
        assert_eq!(fields(validate("a", &settings)), ["image"]);
    }

    #[test]
    fn a_kubernetes_storage_size_is_a_quantity_and_resources_are_positive() {
        let mut bad = kube();
        if let KindSettings::Kubernetes {
            storage_size,
            cpu_milli,
            memory_bytes,
            image,
            ..
        } = &mut bad
        {
            *storage_size = "lots".into();
            *cpu_milli = 0;
            *memory_bytes = 0;
            *image = String::new();
        }
        assert_eq!(
            fields(validate("a", &bad)),
            ["image", "storage_size", "cpu_milli", "memory_bytes"]
        );
    }

    #[test]
    fn unknown_ai_cli_names_are_refused() {
        let settings = KindSettings::Ssh {
            host: "h".into(),
            port: 22,
            user: "u".into(),
            ai_clis: vec!["claude_code".into(), "emacs".into()],
        };
        assert_eq!(fields(validate("a", &settings)), ["ai_clis"]);
    }

    #[test]
    fn settings_carry_no_namespace_field() {
        let json = serde_json::to_string(&kube()).unwrap();
        assert!(!json.contains("namespace"), "{json}");
    }

    #[test]
    fn settings_round_trip_through_json_tagged_by_kind() {
        let json = serde_json::to_value(ssh("h", 22)).unwrap();
        assert_eq!(json["kind"], "ssh");
        let back: KindSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back, ssh("h", 22));
    }
}
