//! What the sandbox must not cost (feature 027, US2 — FR-011, FR-014, Principle III).
//!
//! Isolation is only adoptable if it is free of regressions: a sandbox that costs the product's
//! existing guarantees is not a feature anyone keeps switched on. So the guarantees are asserted
//! here as properties of the mount set and of the daemon's code, where they can be checked without a
//! runtime.

use std::path::{Path, PathBuf};

use micold_core::fleet::sandbox::{CredentialLayout, MountSet, SandboxProfile, SecretMount};

const PROJECT: &str = "/home/u/projects/micold";
const STATE_DIR: &str = "/home/u/.local/share/micold-ai-ide";

fn mounts(profile: &SandboxProfile) -> MountSet {
    MountSet::build(
        &[PathBuf::from(PROJECT)],
        profile,
        &CredentialLayout::conventional(Path::new("/home/u"), None),
        PathBuf::from(STATE_DIR),
        Path::new("/home/u"),
        SecretMount {
            host: PathBuf::from("/run/user/1000/micold/sandbox.token"),
            container: PathBuf::from("/run/micold/token"),
        },
    )
}

/// Principle III: worktrees live under `<project>/.claude/worktrees/`, which is **inside** the
/// mounted project — so a worktree created in the sandbox is on the host, at the same path, with no
/// extra mount and no translation.
///
/// This is the payoff of research R2's identical-path decision, and it is worth asserting rather
/// than assuming: if the project were mounted anywhere else, git's worktree metadata would name a
/// path the host cannot resolve, and every worktree made in the sandbox would be broken outside it.
#[test]
fn worktrees_land_inside_the_mounted_project_at_the_same_path() {
    let profile = SandboxProfile::default();
    let set = mounts(&profile);
    let project = &set.projects[0];

    let worktrees_root = micold_core::workspaces::worktree::worktrees_root(Path::new(PROJECT));
    assert!(
        worktrees_root.starts_with(&project.host),
        "{worktrees_root:?} must be inside the mounted project"
    );

    {
        // The same absolute path on both sides, which is what makes the metadata agree.
        assert_eq!(project.host, project.container);
        assert!(worktrees_root.starts_with(&project.container));
    }

    // And the project is writable, or a worktree could not be created at all.
    assert!(project.writable);
}

/// The repository root, for the two assertions below that are about *where the code is* rather than
/// about what a function returns.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("canonicalize repository root")
}

/// T049, FR-018, lifecycle contract 5.16: the idle rule is the *same code* on both placements.
///
/// Stated as the absence of a branch rather than as two measurements, because that is the claim.
/// Two placements that each pass their own timing test still fail 5.16 if they got there down
/// different paths — the guarantee is that there is only one path, and the only way to check that
/// is to look at whether the code that decides ever asks where it is running.
///
/// The daemon's idle module holds `Presence` (the count), `IdleWindow` (the window read against a
/// clock) and `StopReason` (what the ordered shutdown reports). If none of them branches on the
/// placement, all four of the things 5.16 names are shared by construction.
#[test]
fn the_idle_rule_never_asks_which_placement_it_is_running_in() {
    let idle =
        std::fs::read_to_string(repo_root().join("crates/micold-daemon/src/platform/idle.rs"))
            .expect("read the daemon's idle module");

    // Comments stripped first, and the distinction is the point rather than an implementation
    // convenience: this module *should* talk about the sandbox in its prose — the exception at
    // 5.18 is exactly the kind of thing a reader needs told. What it may not do is act on it. A
    // guard that could not tell an explanation from a branch would push the explanation out of the
    // code to stay green, which is the opposite of what it is for.
    let code: String = idle
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");

    // A placement is visible to this code in exactly four ways, and none of them may be consulted:
    // the target it was compiled for, a conditional on any of it, whether it was given a TCP
    // address (the sandbox's control port) instead of a socket path, and the sandbox module.
    for tell in ["cfg!(", "target_os", "tcp_listen_addr", "sandbox"] {
        assert!(
            !code.contains(tell),
            "the idle rule's code mentions `{tell}`: it has learned where it is running, and \
             the two placements have stopped being the same rule (FR-018)"
        );
    }
}
