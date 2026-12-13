//! Hiding the daemon's identity directory (key and enrollment token) from the sessions it spawns
//! (#1731, FR-004, research R3).
//!
//! In a container or pod the daemon and its sessions share one uid, so file mode cannot hide a
//! file. A session child is instead restricted with Landlock (ABI v1, kernel 5.13+, no capability
//! needed): every path stays reachable except the one identity directory. Landlock is an
//! allow-list, so the guard allows each *sibling* along the path from `/` down to the directory
//! and grants the ancestors listing only; nothing is granted for the directory itself.
//!
//! Residual: the ancestors' listing right covers names under the identity directory (not their
//! content), and entries created next to the path after the guard was built are not allowed.

use std::io;
use std::path::{Path, PathBuf};

use landlock::{
    Access, AccessFs, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
    ABI,
};

/// What to allow, resolved in the parent so the child's `pre_exec` only builds and enforces.
#[derive(Debug, Clone)]
pub struct IdentityGuard {
    /// Siblings off the path to the identity directory, fully allowed.
    allow_all: Vec<PathBuf>,
    /// The directories on the path itself, listing only.
    allow_list: Vec<PathBuf>,
}

fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

impl IdentityGuard {
    /// Resolve the allow-list for denying `dir` (an existing directory).
    pub fn new(dir: &Path) -> io::Result<Self> {
        let dir = dir.canonicalize()?;
        let mut allow_all = Vec::new();
        let mut allow_list = Vec::new();
        let mut ancestor = PathBuf::from("/");
        let mut components = dir.components().skip(1).peekable();
        loop {
            allow_list.push(ancestor.clone());
            let Some(next) = components.next() else { break };
            let on_path = ancestor.join(next);
            for entry in std::fs::read_dir(&ancestor)? {
                let path = entry?.path();
                if path == on_path {
                    continue;
                }
                // A symlink into the identity directory would reopen it.
                match path.canonicalize() {
                    Ok(real) if real.starts_with(&dir) => continue,
                    Ok(_) => allow_all.push(path),
                    Err(_) => continue,
                }
            }
            ancestor = on_path;
        }
        // The directory itself is the last ancestor pushed: it gets no right.
        allow_list.pop();
        Ok(Self {
            allow_all,
            allow_list,
        })
    }

    /// Enforce the restriction on the calling thread, irrevocably. Call it from `pre_exec` of the
    /// session child. Fails when the kernel does not enforce Landlock (the caller refuses the
    /// session start rather than run it unprotected).
    pub fn apply(&self) -> io::Result<()> {
        let abi = ABI::V1;
        let mut created = Ruleset::default()
            .handle_access(AccessFs::from_all(abi))
            .map_err(other)?
            .create()
            .map_err(other)?;
        for path in &self.allow_all {
            if let Ok(fd) = PathFd::new(path) {
                // The directory-only rights are invalid on anything that is not a directory.
                let access = if path.is_dir() {
                    AccessFs::from_all(abi)
                } else {
                    AccessFs::ReadFile | AccessFs::WriteFile | AccessFs::Execute
                };
                created = created
                    .add_rule(PathBeneath::new(fd, access))
                    .map_err(other)?;
            }
        }
        for path in &self.allow_list {
            let fd = PathFd::new(path).map_err(other)?;
            created = created
                .add_rule(PathBeneath::new(fd, AccessFs::ReadDir))
                .map_err(other)?;
        }
        let status = created.restrict_self().map_err(other)?;
        if status.ruleset == RulesetStatus::FullyEnforced {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Landlock is not enforced by this kernel",
            ))
        }
    }
}

/// Deny `path` (a directory) to this thread and everything it spawns: [`IdentityGuard::new`] then
/// [`IdentityGuard::apply`].
pub fn restrict_identity_dir(path: &Path) -> io::Result<()> {
    IdentityGuard::new(path)?.apply()
}
