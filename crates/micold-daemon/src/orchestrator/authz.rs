//! Who may drive a daemon's sessions from `/api/ws` (#2061, research R8, decision D1).
//!
//! D1: every signed-in user who can see a daemon may drive its sessions; finer roles are out of
//! scope (spec *Assumptions*). This is the one place that rule lives: `ws.rs` asks it before it
//! serves any request [`classify`](micold_core::client_api::classify::classify) marks
//! [`Access::Write`](micold_core::client_api::classify::Access::Write), and refuses with
//! `error {code: "refused"}` when it says no. Revising D1 changes this function and its tests only.

use micold_core::client_api::messages::Daemon;
use micold_core::orchestrator::Role;

/// The `reason` of a refusal this check makes.
pub const NOT_PERMITTED: &str = "not_permitted";

/// Whether a viewer who sees `visible` (the daemons its list shows) may drive `daemon`'s
/// sessions: today, whether it sees it at all.
pub fn may_drive(visible: &[Daemon], daemon: &str) -> bool {
    visible.iter().any(|row| row.id == daemon)
}

/// Whether a user of `role` may change the orchestrator's own settings: its GitHub tokens and
/// their project mappings (#2126, FR-004, research D11). Owner only; widening it to Operators
/// changes this function and its tests.
pub fn may_write_settings(role: Role) -> bool {
    role == Role::Owner
}

/// Whether a user of `role` may create and revoke enrollment tokens, revoke a daemon and read the
/// token list (#1729, FR-019). Owner only.
pub fn may_manage_enrollment(role: Role) -> bool {
    role == Role::Owner
}

/// Whether a user of `role` may invite, change roles, remove users and unlink identities
/// (#1733, FR-012). Owner only.
pub fn may_manage_users(role: Role) -> bool {
    role == Role::Owner
}

/// Whether a user of `role` may add, edit, start, stop, replace or remove a provisioned daemon and
/// scan or confirm an SSH host key (#1957, FR-024). Owner only: members and viewers are refused.
pub fn may_provision(role: Role) -> bool {
    role == Role::Owner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_owner_may_write_settings() {
        assert!(may_write_settings(Role::Owner));
        assert!(!may_write_settings(Role::Operator));
        assert!(!may_write_settings(Role::Viewer));
    }
    use micold_core::client_api::messages::DaemonStatus;

    #[test]
    fn only_an_owner_may_provision() {
        assert!(may_provision(Role::Owner));
        assert!(!may_provision(Role::Operator));
        assert!(!may_provision(Role::Viewer));
    }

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
