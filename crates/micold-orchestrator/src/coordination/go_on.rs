//! Sees to it that a worker whose task got its place in IMPLEMENT after a wait goes on (#2903).

use micold_core::platform::client_api::messages::Snapshot;

use super::queue::QueueEnv;

/// What the looks at the unread go-on events remember, in memory.
#[derive(Debug, Default)]
pub struct GoOns;

/// Looks at every unread go-on event.
pub fn look(_env: &QueueEnv<'_>, _go_ons: &GoOns, _snapshot: &dyn Fn() -> Snapshot) {}
