//! Which kinds of daemon the orchestrator can provision.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A kind of provisioned daemon; the strings are those of `daemon_config::Kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProvisionKind {
    /// A container.
    Container,
    /// A host over SSH.
    Ssh,
    /// A Kubernetes pod.
    Kubernetes,
}

impl ProvisionKind {
    /// Every kind.
    pub const ALL: [ProvisionKind; 3] = [Self::Container, Self::Ssh, Self::Kubernetes];

    /// The stored and wire string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Container => "container",
            Self::Ssh => "ssh",
            Self::Kubernetes => "kubernetes",
        }
    }

    /// The kind `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}
