//! The pure rules of the container kind (#1957, contracts/provisioner.md *Per kind*): which image a
//! choice names, how the daemon's SSH port is published and reached, where the container finds the
//! orchestrator, and what the settings turn into on every start (limits, AI CLIs, credential
//! shares). No I/O: `micold-daemon` runs the runtime with what these return.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::settings::{ImageSelection, ResourceLimits};
use crate::sandbox::argv::CONTAINER_SSH_PORT;
use crate::sandbox::basic_image::is_released_image;
use crate::sandbox::image::{ImageChoice, OwnImage};
use crate::sandbox::runtime::RuntimeKind;
use crate::sandbox::{
    AiCliSelection, Bytes, CredentialLayout, CredentialShare, HomeMount, MilliCpus, MountSet,
    NetworkPosture, ResourceBudget, SandboxProfile, SecretMount, SANDBOX_HOME_DIR,
    STATE_CONTAINER_DIR,
};

/// The address the container's SSH port is published on, and reached at: loopback only.
pub const SSH_HOST: &str = "127.0.0.1";

/// Why an image selection is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageRefusal {
    /// The released daemon image runs its own daemon: it is not offered here (806).
    ReleasedImage,
    /// A reference with nothing in it.
    EmptyReference,
}

/// The image `selection` names. `archive` is where the uploaded archive of this daemon is.
pub fn image_choice(
    selection: &ImageSelection,
    archive: &Path,
) -> Result<ImageChoice, ImageRefusal> {
    match selection {
        ImageSelection::Basic => Ok(ImageChoice::Basic),
        ImageSelection::Reference { reference } if reference.trim().is_empty() => {
            Err(ImageRefusal::EmptyReference)
        }
        ImageSelection::Reference { reference } if is_released_image(reference.trim()) => {
            Err(ImageRefusal::ReleasedImage)
        }
        ImageSelection::Reference { reference } => Ok(ImageChoice::Own(OwnImage::Reference(
            reference.trim().to_owned(),
        ))),
        ImageSelection::Archive { .. } => {
            Ok(ImageChoice::Own(OwnImage::Archive(archive.to_path_buf())))
        }
    }
}

/// The `-p` value publishing the container's SSH server on loopback port `port`.
pub fn ssh_publish(port: u16) -> String {
    format!("{SSH_HOST}:{port}:{CONTAINER_SSH_PORT}")
}

/// The name a container reaches its host by under `runtime`.
pub fn host_alias(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::Docker => "host.docker.internal",
        RuntimeKind::Podman => "host.containers.internal",
    }
}

/// The URL a container dials the orchestrator on: the configured advertise URL, else `url` with a
/// loopback host replaced by the runtime's host alias.
pub fn advertise_url(configured: Option<&str>, url: &str, runtime: RuntimeKind) -> String {
    if let Some(configured) = configured.filter(|c| !c.trim().is_empty()) {
        return configured.trim().to_owned();
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (authority, path) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => (host, Some(port)),
        _ => (authority, None),
    };
    if !matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
        return url.to_owned();
    }
    let port = port.map_or_else(String::new, |p| format!(":{p}"));
    format!("{scheme}://{}{port}{path}", host_alias(runtime))
}

/// The limits `limits` sets; a limit left out stays unset (the runtime's default).
pub fn budget_of(limits: &ResourceLimits) -> ResourceBudget {
    ResourceBudget {
        cpus_milli: limits.cpu_milli.map(MilliCpus),
        memory_bytes: limits.memory_bytes.map(Bytes),
        pids: limits.pids,
        storage_bytes: limits.storage_bytes.map(Bytes),
    }
}

/// The AI CLIs `names` select; a name this build does not know selects nothing.
pub fn ai_clis_of(names: &[String]) -> AiCliSelection {
    AiCliSelection(
        names
            .iter()
            .filter_map(|name| serde_json::from_value(serde_json::Value::String(name.clone())).ok())
            .collect::<BTreeSet<crate::session::AiCli>>(),
    )
}

/// What a container is started with, from its settings: the same on every start (FR-012).
pub fn profile_of(
    runtime: RuntimeKind,
    image: ImageChoice,
    limits: &ResourceLimits,
    ai_clis: &[String],
    shares: &[CredentialShare],
) -> SandboxProfile {
    SandboxProfile {
        runtime,
        image,
        budget: budget_of(limits),
        // The daemon dials the orchestrator and downloads its AI CLIs.
        network: NetworkPosture::Outbound,
        credentials: shares.iter().copied().collect(),
        survive_logout: false,
        ai_clis: ai_clis_of(ai_clis),
        ..SandboxProfile::default()
    }
}

/// What the container sees: its state directory and home, and a credential only for a share the
/// profile holds (FR-016: none allowed, none created or mounted). No project is shared.
pub fn mounts_of(
    profile: &SandboxProfile,
    state_dir: &Path,
    host_home: &Path,
    token: PathBuf,
) -> MountSet {
    let layout = if profile.credentials.is_empty() {
        CredentialLayout::default()
    } else {
        CredentialLayout::conventional(host_home, None)
    };
    let mut mounts = MountSet::build(
        &[],
        profile,
        &layout,
        state_dir,
        host_home,
        SecretMount {
            host: token,
            container: PathBuf::from("/run/micold/token"),
        },
    );
    mounts.state.container = PathBuf::from(STATE_CONTAINER_DIR);
    mounts.home = HomeMount {
        host: state_dir.join(SANDBOX_HOME_DIR),
        container: host_home.to_path_buf(),
    };
    mounts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive() -> PathBuf {
        PathBuf::from("/data/provisioning/d1/image.tar")
    }

    #[test]
    fn the_basic_image_a_reference_and_an_archive_are_the_choices() {
        assert_eq!(
            image_choice(&ImageSelection::Basic, &archive()),
            Ok(ImageChoice::Basic)
        );
        assert_eq!(
            image_choice(
                &ImageSelection::Reference {
                    reference: " registry.example/mine:1 ".into()
                },
                &archive()
            ),
            Ok(ImageChoice::Own(OwnImage::Reference(
                "registry.example/mine:1".into()
            )))
        );
        assert_eq!(
            image_choice(
                &ImageSelection::Archive {
                    sha256: "ab".repeat(32)
                },
                &archive()
            ),
            Ok(ImageChoice::Own(OwnImage::Archive(archive())))
        );
    }

    #[test]
    fn the_released_daemon_image_and_an_empty_reference_are_refused() {
        for reference in [
            "ghcr.io/jaroslawherod/micold-daemon:1.2.3",
            "ghcr.io/jaroslawherod/micold-daemon",
        ] {
            assert_eq!(
                image_choice(
                    &ImageSelection::Reference {
                        reference: reference.into()
                    },
                    &archive()
                ),
                Err(ImageRefusal::ReleasedImage),
                "{reference}"
            );
        }
        assert_eq!(
            image_choice(
                &ImageSelection::Reference {
                    reference: "  ".into()
                },
                &archive()
            ),
            Err(ImageRefusal::EmptyReference)
        );
    }

    #[test]
    fn the_ssh_port_is_published_on_loopback_only() {
        assert_eq!(ssh_publish(40022), "127.0.0.1:40022:2222");
    }

    #[test]
    fn the_advertise_url_is_the_configured_one_or_the_runtimes_host_alias() {
        let url = "https://127.0.0.1:7443/base";
        assert_eq!(
            advertise_url(Some("https://o.example"), url, RuntimeKind::Docker),
            "https://o.example"
        );
        assert_eq!(
            advertise_url(None, url, RuntimeKind::Docker),
            "https://host.docker.internal:7443/base"
        );
        assert_eq!(
            advertise_url(None, "http://localhost", RuntimeKind::Podman),
            "http://host.containers.internal"
        );
        assert_eq!(
            advertise_url(None, "https://o.example:7443", RuntimeKind::Docker),
            "https://o.example:7443"
        );
    }

    fn container(
        limits: ResourceLimits,
        ai: &[&str],
        shares: &[CredentialShare],
    ) -> SandboxProfile {
        let ai: Vec<String> = ai.iter().map(|s| (*s).to_owned()).collect();
        profile_of(
            RuntimeKind::Docker,
            ImageChoice::Basic,
            &limits,
            &ai,
            shares,
        )
    }

    #[test]
    fn the_ai_cli_selection_is_what_the_settings_name() {
        let profile = container(ResourceLimits::default(), &["ClaudeCode"], &[]);
        assert_eq!(profile.ai_clis, AiCliSelection::new_daemon());
        let none = container(ResourceLimits::default(), &[], &[]);
        assert!(none.ai_clis.0.is_empty());
    }

    #[test]
    fn every_limit_the_settings_set_is_applied_and_the_others_stay_unset() {
        let limits = ResourceLimits {
            cpu_milli: Some(1500),
            memory_bytes: Some(2 << 30),
            pids: Some(256),
            storage_bytes: None,
        };
        let budget = container(limits.clone(), &[], &[]).budget;
        assert_eq!(budget.cpus_milli, Some(MilliCpus(1500)));
        assert_eq!(budget.memory_bytes, Some(Bytes(2 << 30)));
        assert_eq!(budget.pids, Some(256));
        assert_eq!(budget.storage_bytes, None);
        // The same on the next start.
        assert_eq!(container(limits, &[], &[]).budget, budget);
    }

    #[test]
    fn no_allowed_share_means_no_credential_mount() {
        let profile = container(ResourceLimits::default(), &[], &[]);
        let mounts = mounts_of(
            &profile,
            Path::new("/d/state"),
            Path::new("/home/u"),
            "/d/state/token".into(),
        );
        assert!(mounts.credentials.is_empty());
        assert!(mounts.projects.is_empty());
    }

    #[test]
    fn an_allowed_share_mounts_its_credential_and_nothing_else() {
        let profile = container(
            ResourceLimits::default(),
            &[],
            &[CredentialShare::AiCliAuth],
        );
        let mounts = mounts_of(
            &profile,
            Path::new("/d/state"),
            Path::new("/home/u"),
            "/d/state/token".into(),
        );
        assert!(!mounts.credentials.is_empty());
        assert!(mounts
            .credentials
            .iter()
            .all(|c| c.share == CredentialShare::AiCliAuth));
    }
}
