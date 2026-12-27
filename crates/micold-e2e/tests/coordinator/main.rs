//! The `coordinator` suite (#2778): a coordinator session and the workers it starts, end to end on
//! kind. `tools` (M2) proves placement across daemons, project selection and the workspace. It runs
//! on the tokens release (two daemons, the client API, the fake GitHub), after the `tokens` suite.

// The tokens suite's helpers (client API, clones, the tool server of a session's binding file).
#[allow(dead_code)]
#[path = "../tokens/support.rs"]
mod support;

mod board;
mod harness;
mod lost;
mod messages;
mod prs;
mod queue;
mod rig;
mod tools;
