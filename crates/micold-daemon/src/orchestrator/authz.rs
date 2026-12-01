//! Who may drive a daemon's sessions from `/api/ws` (#2061, research R8, decision D1).
//!
//! D1: every signed-in user who can see a daemon may drive its sessions; finer roles are out of
//! scope (spec *Assumptions*). This is the one place that rule lives: `ws.rs` asks it before it
//! serves any request [`classify`](micold_core::client_api::classify::classify) marks
//! [`Access::Write`](micold_core::client_api::classify::Access::Write), and refuses with
//! `error {code: "refused"}` when it says no. Revising D1 changes this function and its tests only.

use micold_core::client_api::messages::Daemon;

/// The `reason` of a refusal this check makes.
pub const NOT_PERMITTED: &str = "not_permitted";

/// Whether a viewer who sees `visible` (the daemons its list shows) may drive `daemon`'s
/// sessions: today, whether it sees it at all.
pub fn may_drive(visible: &[Daemon], daemon: &str) -> bool {
    visible.iter().any(|row| row.id == daemon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::client_api::messages::DaemonStatus;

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
