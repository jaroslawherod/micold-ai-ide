//! Who may do what from `/api/ws` (#2061, #1734): the one role decision.
//!
//! [`decide`] maps the signed-in user's [`Role`] and the request's
//! [`Access`](micold_core::client_api::classify::Access) class to an [`Outcome`]: a viewer may
//! `Read` only; an operator may also `Write` (subject to [`may_drive`], the daemon visibility
//! check); an owner may do everything, and only the owner reaches `SettingsWrite`, which also
//! holds enrollment, user management and the audit read. `ws.rs` asks it first for every request,
//! before anything is routed. The per-area guards below stay as defence in depth and are
//! expressed through it. Revising a role's rights changes `decide` and its tests only.

use micold_core::client_api::classify::Access;
use micold_core::client_api::messages::Daemon;
use micold_core::orchestrator::Role;

/// The `reason` of a refusal this check makes.
pub const NOT_PERMITTED: &str = "not_permitted";

/// The `reason` of a refusal of an owner-only request.
pub const FORBIDDEN: &str = "forbidden";

/// What the role check says about one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The role may issue the request.
    Allow,
    /// It may not; `reason` is [`NOT_PERMITTED`] for a `Write` and [`FORBIDDEN`] for an owner-only
    /// request.
    Refuse {
        /// Why, as the reply names it.
        reason: &'static str,
    },
}

/// The role to decide with: a missing role is a viewer, the least.
pub fn effective(role: Option<Role>) -> Role {
    role.unwrap_or(Role::Viewer)
}

/// Whether a user of `role` may issue a request of class `access` (FR-001): the one place the
/// role matrix lives.
pub fn decide(role: Role, access: Access) -> Outcome {
    match (role, access) {
        (_, Access::Read) | (Role::Owner, _) | (Role::Operator, Access::Write) => Outcome::Allow,
        (_, Access::Write) => Outcome::Refuse {
            reason: NOT_PERMITTED,
        },
        (_, Access::SettingsWrite) => Outcome::Refuse { reason: FORBIDDEN },
    }
}

/// Whether a viewer who sees `visible` (the daemons its list shows) may drive `daemon`'s
/// sessions: today, whether it sees it at all.
pub fn may_drive(visible: &[Daemon], daemon: &str) -> bool {
    visible.iter().any(|row| row.id == daemon)
}

/// Whether a user of `role` may change the orchestrator's own settings: its GitHub tokens and
/// their project mappings (#2126, FR-004, research D11). Owner only; widening it to Operators
/// changes this function and its tests.
pub fn may_write_settings(role: Role) -> bool {
    decide(role, Access::SettingsWrite) == Outcome::Allow
}

/// Whether a user of `role` may create and revoke enrollment tokens, revoke a daemon and read the
/// token list (#1729, FR-019). Owner only.
pub fn may_manage_enrollment(role: Role) -> bool {
    decide(role, Access::SettingsWrite) == Outcome::Allow
}

/// Whether a user of `role` may invite, change roles, remove users and unlink identities
/// (#1733, FR-012). Owner only.
pub fn may_manage_users(role: Role) -> bool {
    decide(role, Access::SettingsWrite) == Outcome::Allow
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFUSE_WRITE: Outcome = Outcome::Refuse {
        reason: NOT_PERMITTED,
    };
    const REFUSE_OWNER: Outcome = Outcome::Refuse { reason: FORBIDDEN };

    #[test]
    fn a_viewer_is_allowed_reads_only() {
        assert_eq!(decide(Role::Viewer, Access::Read), Outcome::Allow);
        assert_eq!(decide(Role::Viewer, Access::Write), REFUSE_WRITE);
        assert_eq!(decide(Role::Viewer, Access::SettingsWrite), REFUSE_OWNER);
    }

    #[test]
    fn an_operator_is_allowed_reads_and_writes() {
        assert_eq!(decide(Role::Operator, Access::Read), Outcome::Allow);
        assert_eq!(decide(Role::Operator, Access::Write), Outcome::Allow);
        assert_eq!(decide(Role::Operator, Access::SettingsWrite), REFUSE_OWNER);
    }

    #[test]
    fn an_owner_is_allowed_everything() {
        for access in [Access::Read, Access::Write, Access::SettingsWrite] {
            assert_eq!(decide(Role::Owner, access), Outcome::Allow);
        }
    }

    #[test]
    fn an_absent_or_empty_role_is_a_viewer() {
        assert_eq!(effective(None), Role::Viewer);
        assert_eq!(effective(Role::parse("")), Role::Viewer);
        assert_eq!(decide(effective(None), Access::Write), REFUSE_WRITE);
    }

    #[test]
    fn only_an_owner_may_write_settings() {
        assert!(may_write_settings(Role::Owner));
        assert!(!may_write_settings(Role::Operator));
        assert!(!may_write_settings(Role::Viewer));
    }
    use micold_core::client_api::messages::DaemonStatus;

    #[test]
    fn only_an_owner_may_manage_users() {
        assert!(may_manage_users(Role::Owner));
        assert!(!may_manage_users(Role::Operator));
        assert!(!may_manage_users(Role::Viewer));
    }

    #[test]
    fn only_an_owner_may_manage_enrollment() {
        assert!(may_manage_enrollment(Role::Owner));
        assert!(!may_manage_enrollment(Role::Operator));
        assert!(!may_manage_enrollment(Role::Viewer));
    }

    fn daemon(id: &str, status: DaemonStatus) -> Daemon {
        Daemon {
            id: id.into(),
            name: id.into(),
            status,
        }
    }

    #[test]
    fn a_visible_daemon_may_be_driven_whatever_its_status() {
        let visible = [
            daemon("d1", DaemonStatus::Online),
            daemon("d2", DaemonStatus::Offline),
        ];
        assert!(may_drive(&visible, "d1"));
        assert!(may_drive(&visible, "d2"));
    }

    #[test]
    fn an_unknown_or_invisible_daemon_may_not() {
        assert!(!may_drive(&[daemon("d1", DaemonStatus::Online)], "d9"));
        assert!(!may_drive(&[], "d1"));
    }
}
