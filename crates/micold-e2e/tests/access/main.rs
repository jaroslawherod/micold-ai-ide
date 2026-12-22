//! The `access` suite (#2816): a worker started by a coordinator has its project's GitHub access and
//! git author, end to end on kind. It runs on the tokens release (two daemons, the client API, the
//! fake GitHub) on a CI shard of its own. `worker` (US1) proves `gh`, a commit, a merge and a push
//! from inside the worker's session.

// The tokens suite's helpers and the coordinator suite's rig (a coordinator and its workers).
#[allow(dead_code)]
#[path = "../coordinator/rig.rs"]
mod rig;
#[allow(dead_code)]
#[path = "../tokens/support.rs"]
mod support;

mod gh;
mod session;
mod worker;
