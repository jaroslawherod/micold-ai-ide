//! The `access` suite (#2816): a worker started by a coordinator has its project's GitHub access and
//! git author, end to end on kind. It runs on the tokens release (two daemons, the client API, the
//! fake GitHub) on a CI shard of its own. `worker` (US1) proves `gh`, a commit, a merge and a push
//! from inside the worker's session, `refusal` (US2) that a start that could not work creates nothing,
//! `repos` (US1) that each of several repositories gets its own token,
//! `issues` (US4) that a coordinator's issue tools write only what a user allowed,
//! `secrecy` (US5) that a token reaches neither another project's session nor a record,
//! `restart` (US3) that the access outlives the daemon's pod and its volume.

// The tokens suite's helpers and the coordinator suite's rig (a coordinator and its workers).
#[allow(dead_code)]
#[path = "../coordinator/harness.rs"]
mod harness;
#[allow(dead_code)]
#[path = "../coordinator/rig.rs"]
mod rig;
#[allow(dead_code)]
#[path = "../tokens/support.rs"]
mod support;

mod gh;
mod issues;
mod refusal;
mod repos;
mod restart;
mod secrecy;
mod session;
mod worker;
