//! The credentials a stored Kubernetes daemon entry may name (feature 686, FR-008).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::sessions::session::AiCli;

/// One credential the user allowed a Kubernetes daemon to receive.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KubeCredential {
    /// One AI CLI's sign-in.
    SignIn {
        /// Which CLI.
        cli: AiCli,
    },
    /// A registry `auths` file for pulling a private image.
    RegistryPull {
        /// The docker-config JSON on this machine.
        auths: PathBuf,
    },
}

/// A credential a stored `allowed` list may name: one of today's, or one #1002 removed (the git
/// credential store and an SSH key, FR-002). Read, never written.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum RawKubeCredential {
    Kept(KubeCredential),
    // Read only to recognise the removed names; what it held is dropped.
    Removed(#[allow(dead_code)] RemovedKubeCredential),
    Retired(#[allow(dead_code)] RetiredKubeCredential),
}

/// The items #1002 removed: they carried the user's whole git identity into the cluster.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum RemovedKubeCredential {
    GitCredentials,
    GitSshKey {},
}

/// The item #1530 retired: the git configuration is delivered as `[git] config_file`, so nothing
/// is lost and the stored item is dropped without a notice.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum RetiredKubeCredential {
    GitConfig {},
}
