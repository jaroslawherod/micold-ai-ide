//! Which kinds of daemon the orchestrator can provision.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A kind of provisioned daemon; the string is the wire and stored one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProvisionKind {
    /// A Kubernetes pod.
    Kubernetes,
}

impl ProvisionKind {
    /// Every kind.
    pub const ALL: [ProvisionKind; 1] = [Self::Kubernetes];

    /// The stored and wire string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kubernetes => "kubernetes",
        }
    }

    /// The kind `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}
