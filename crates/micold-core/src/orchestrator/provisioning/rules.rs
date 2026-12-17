//! Pure rules the orchestrator applies before it acts: the version rule (FR-007a).

use super::state::{ProvisionState, StateKind};

/// Whether a linked daemon's version is one this orchestrator supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionVerdict {
    /// Supported.
    Compatible,
    /// Not supported: the daemon is `VersionMismatch`.
    Mismatch,
}

/// Why a replace is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceRefusal {
    /// Only a `VersionMismatch` daemon is replaced.
    NotMismatched,
    /// A replace would end the daemon's sessions.
    HasSessions,
}

/// `Compatible` when `supported` lists `daemon_version`.
pub fn check_version(daemon_version: &str, supported: &[String]) -> VersionVerdict {
    if supported.iter().any(|v| v == daemon_version) {
        VersionVerdict::Compatible
    } else {
        VersionVerdict::Mismatch
    }
}

/// Whether `Replace` is allowed for a daemon in `state` with `sessions` sessions.
pub fn may_replace(state: &ProvisionState, sessions: usize) -> Result<(), ReplaceRefusal> {
    if state.kind() != StateKind::VersionMismatch {
        Err(ReplaceRefusal::NotMismatched)
    } else if sessions > 0 {
        Err(ReplaceRefusal::HasSessions)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mismatch() -> ProvisionState {
        ProvisionState::VersionMismatch {
            daemon_version: "1.0".into(),
            supported: vec!["2.0".into()],
        }
    }

    #[test]
    fn a_version_the_orchestrator_supports_is_compatible() {
        let supported = vec!["2.0".to_owned(), "2.1".to_owned()];
        assert_eq!(check_version("2.1", &supported), VersionVerdict::Compatible);
        assert_eq!(check_version("1.0", &supported), VersionVerdict::Mismatch);
        assert_eq!(check_version("2.0", &[]), VersionVerdict::Mismatch);
    }

    #[test]
    fn replace_is_allowed_only_for_a_mismatch_with_no_sessions() {
        assert_eq!(may_replace(&mismatch(), 0), Ok(()));
        assert_eq!(
            may_replace(&mismatch(), 2),
            Err(ReplaceRefusal::HasSessions)
        );
        assert_eq!(
            may_replace(&ProvisionState::Running, 0),
            Err(ReplaceRefusal::NotMismatched)
        );
        assert_eq!(
            may_replace(&ProvisionState::Stopped, 3),
            Err(ReplaceRefusal::NotMismatched)
        );
        assert_eq!(mismatch().kind(), StateKind::VersionMismatch);
    }
}
