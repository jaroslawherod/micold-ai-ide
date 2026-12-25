//! Which of a container's mounts are projects (feature 027, BUG-574).

use micold_core::fleet::sandbox::pathmap;
use micold_core::fleet::sandbox::{
    CredentialLayout, CredentialShare, MountSet, SandboxProfile, SecretMount,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// U52, FR-036c (BUG-574): which projects a container shares. One this bring-up created shares its
/// mount set's projects; an adopted one shares its destinations less this set's own non-project
/// mounts, including a project this client never registered.
#[test]
fn a_containers_projects_are_its_project_mounts() {
    let mounts = MountSet::build_for(
        &[PathBuf::from("/proj/P")],
        &SandboxProfile {
            credentials: BTreeSet::from([CredentialShare::AiCliAuth]),
            ..SandboxProfile::default()
        },
        &CredentialLayout::conventional(Path::new("/home/u"), None),
        PathBuf::from("/home/u/.local/share/micold-ai-ide"),
        Path::new("/home/u"),
        SecretMount {
            host: PathBuf::from("/home/u/.local/share/micold-ai-ide/sandbox.token"),
            container: PathBuf::from("/run/micold/token"),
        },
        false,
    );
    assert_eq!(
        mounts.container_projects(
            None,
            &CredentialLayout::conventional(Path::new("/home/u"), None)
        ),
        vec!["/proj/P".to_string()]
    );

    let mut destinations: Vec<String> = [
        &mounts.state.container,
        &mounts.home.container,
        &mounts.secret.container,
    ]
    .iter()
    .map(|p| p.to_string_lossy().into_owned())
    .collect();
    destinations.extend(
        mounts
            .credentials
            .iter()
            .map(|c| c.container.to_string_lossy().into_owned()),
    );
    destinations.push("/proj/Q".into());
    destinations.push("/proj/P".into());
    assert_eq!(
        mounts.container_projects(
            Some(&destinations),
            &CredentialLayout::conventional(Path::new("/home/u"), None)
        ),
        vec!["/proj/Q".to_string(), "/proj/P".to_string()],
        "an adopted container's projects are what it mounts besides state, home, token and \
         credentials, whoever registered them"
    );
}

/// U52, FR-036c (BUG-574, review A): a credential an adopted container mounts is not a project,
/// even when this client's profile does not share it. Another window may have created the
/// container with the AI CLI sign-in shared, or the share was turned off after bring-up.
#[test]
fn an_adopted_containers_credential_mounts_are_not_projects() {
    let home = Path::new("/home/u");
    let layout = CredentialLayout::conventional(home, None);
    let credential =
        |host: &Path| -> String { pathmap::map_for(host, false).to_string_lossy().into_owned() };
    let mounts = MountSet::build_for(
        &[PathBuf::from("/proj/P")],
        &SandboxProfile::default(),
        &layout,
        PathBuf::from("/home/u/.local/share/micold-ai-ide"),
        Path::new("/home/u"),
        SecretMount {
            host: PathBuf::from("/home/u/.local/share/micold-ai-ide/sandbox.token"),
            container: PathBuf::from("/run/micold/token"),
        },
        false,
    );
    let destinations: Vec<String> = [
        mounts.state.container.to_string_lossy().into_owned(),
        mounts.home.container.to_string_lossy().into_owned(),
        mounts.secret.container.to_string_lossy().into_owned(),
        // Mapped as the bring-up maps a credential on this platform: under the Windows mount root
        // on a Windows host, so the test holds on every CI runner.
        credential(&home.join(".claude").join(".credentials.json")),
        credential(&home.join(".gitconfig")),
        "/proj/P".into(),
    ]
    .into();
    assert_eq!(
        mounts.container_projects(Some(&destinations), &layout),
        vec!["/proj/P".to_string()],
        "a credential this profile does not share is still a credential, not a project"
    );
}
