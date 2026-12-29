//! Depth and stored role of a location on the worktree parent chain (spec 2286 M1, 2414).
//!
//! `default` is depth 0; a worktree is its parent's depth plus one, or 1 when it has no recorded
//! parent. The daemon refuses an agent tool call that would create a worktree deeper than
//! `session.max_depth`, or a new session in a worktree deeper than it.

use serde::{Deserialize, Serialize};

/// The depth of a location: 0 for `default`, a worktree's fixed at its creation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Depth(pub u8);

/// The maximum depth in force, `session.max_depth`: range 1 to 4 (`HARD_MAX = 4`); no other value
/// is constructible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxDepth(u8);

impl MaxDepth {
    pub const HARD_MAX: u8 = 4;

    pub fn get(self) -> u8 {
        self.0
    }
}

impl Default for MaxDepth {
    fn default() -> Self {
        Self(3)
    }
}

impl TryFrom<i64> for MaxDepth {
    type Error = String;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        match u8::try_from(value) {
            Ok(n @ 1..=Self::HARD_MAX) => Ok(Self(n)),
            _ => Err(format!(
                "`session.max_depth` must be a whole number from 1 to {}, not {value}",
                Self::HARD_MAX
            )),
        }
    }
}

/// The role of a session or worktree: stored when it is created, never computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Coordinator,
    Worker,
}

impl Role {
    /// The word it is stored as.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Coordinator => "coordinator",
            Role::Worker => "worker",
        }
    }
}

/// What was stored at creation: a role and a depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    role: Role,
    depth: Depth,
}

impl Standing {
    /// A worker at `depth`: the standing every daemon path but the state area's builds, so no
    /// tool argument can promote a session or worktree (spec 2414 FR-003).
    pub fn worker(depth: Depth) -> Self {
        Self {
            role: Role::Worker,
            depth,
        }
    }

    /// A coordinator at depth 0: the standing of the session the runtime starts in a
    /// coordinator's state area (#2460 FR-018). Only that creation path calls it, so the role
    /// comes from how the session was created, never from a client value (spec 2414 FR-004).
    pub fn coordinator_area() -> Self {
        Self {
            role: Role::Coordinator,
            depth: Depth(0),
        }
    }

    /// A standing read back from storage, whatever role it holds. Crate-private: a daemon path
    /// cannot mint a coordinator this way, only load one that is already stored.
    pub(crate) fn stored(role: Role, depth: Depth) -> Self {
        Self { role, depth }
    }

    /// The same standing at another depth: a moved worktree keeps its role (spec 1857 FR-018).
    pub fn at(self, depth: Depth) -> Self {
        Self { depth, ..self }
    }

    pub fn role(self) -> Role {
        self.role
    }

    pub fn depth(self) -> Depth {
        self.depth
    }
}

/// What a depth refusal was about: drives the message form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusalTarget {
    /// A worktree to be created: its directory name when known, `None` in the derived form.
    NewWorktree(Option<String>),
    /// A new session in this existing worktree.
    Session(String),
    /// An existing worktree, by an adoption of it or of one above it (spec 1857 FR-018).
    Adopted(String),
    /// A worktree just created: an adoption moved its parent while git worked (spec 1857 FR-018).
    Created(String),
}

/// A `depth_limit` refusal: the daemon maps it to `ErrorCategory::DepthLimit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepthRefusal {
    pub attempted: Depth,
    pub max: MaxDepth,
    pub target: RefusalTarget,
}

impl DepthRefusal {
    /// The same refusal of a new worktree, naming its directory.
    pub fn naming(self, dir: &str) -> Self {
        Self {
            target: RefusalTarget::NewWorktree(Some(dir.to_string())),
            ..self
        }
    }

    pub fn message(&self) -> String {
        let (depth, max) = (self.attempted.0, self.max.get());
        let limit = format!("deeper than the maximum depth {max} set by session.max_depth");
        const HAND_UP: &str = "hand this work to your parent session (send_parent_input)";
        match &self.target {
            RefusalTarget::NewWorktree(dir) => {
                let what = match dir {
                    Some(dir) => format!("worktree \"{dir}\""),
                    None => "a new worktree".to_string(),
                };
                format!("creating {what} would put it at depth {depth}, {limit}; do not create it: {HAND_UP}")
            }
            RefusalTarget::Adopted(dir) => format!(
                "the adoption would put worktree \"{dir}\" at depth {depth}, {limit}; choose a \
                 parent nearer to default"
            ),
            RefusalTarget::Created(dir) => format!(
                "worktree \"{dir}\" was created, but its parent moved meanwhile, which puts it at \
                 depth {depth}, {limit}; it has no session: remove it (delete_worktree) and {HAND_UP}"
            ),
            RefusalTarget::Session(dir) => format!(
                "worktree \"{dir}\" is at depth {depth}, {limit}; no new session may be created there: {HAND_UP}"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn max(n: i64) -> MaxDepth {
        MaxDepth::try_from(n).expect("valid maximum")
    }

    #[test]
    fn max_depth_accepts_both_ends_of_the_range() {
        for n in 1..=4 {
            assert_eq!(max(n).get() as i64, n, "1 to 4 are valid maximums");
        }
    }

    #[test]
    fn max_depth_refuses_values_outside_the_range_naming_the_setting() {
        for n in [0, 5, -1] {
            let err = MaxDepth::try_from(n).expect_err("outside 1 to 4 is refused");
            assert!(
                err.contains("session.max_depth") && err.contains("1 to 4"),
                "the error names the setting and the range: {err}"
            );
        }
    }

    #[test]
    fn max_depth_defaults_to_three_with_a_hard_maximum_of_four() {
        assert_eq!(MaxDepth::default().get(), 3, "the default maximum is 3");
        assert_eq!(MaxDepth::HARD_MAX, 4, "no maximum above 4 exists");
    }

    #[test]
    fn role_serialises_as_coordinator_and_worker_only() {
        let texts: Vec<String> = [Role::Coordinator, Role::Worker]
            .iter()
            .map(|r| serde_json::to_string(r).unwrap())
            .collect();
        assert_eq!(texts, ["\"coordinator\"", "\"worker\""], "wire names");
        for old in ["\"bot\"", "\"lead\""] {
            assert!(
                serde_json::from_str::<Role>(old).is_err(),
                "{old} is not a role"
            );
        }
    }

    #[test]
    fn a_worker_standing_is_a_worker_at_that_depth() {
        for n in 0..=4u8 {
            let value = serde_json::to_value(Standing::worker(Depth(n))).unwrap();
            assert_eq!(
                value,
                serde_json::json!({"role": "worker", "depth": n}),
                "worker at depth {n}"
            );
        }
    }

    #[test]
    fn refusal_messages_follow_the_contract() {
        let refusal = |target| DepthRefusal {
            attempted: Depth(4),
            max: max(3),
            target,
        };
        assert_eq!(
            refusal(RefusalTarget::NewWorktree(Some("feat-x".into()))).message(),
            "creating worktree \"feat-x\" would put it at depth 4, deeper than the maximum depth 3 \
             set by session.max_depth; do not create it: hand this work to your parent session \
             (send_parent_input)",
            "literal form names the directory"
        );
        assert_eq!(
            refusal(RefusalTarget::NewWorktree(None)).message(),
            "creating a new worktree would put it at depth 4, deeper than the maximum depth 3 \
             set by session.max_depth; do not create it: hand this work to your parent session \
             (send_parent_input)",
            "derived form says a new worktree"
        );
        assert_eq!(
            refusal(RefusalTarget::Session("C".into())).message(),
            "worktree \"C\" is at depth 4, deeper than the maximum depth 3 set by \
             session.max_depth; no new session may be created there: hand this work to your \
             parent session (send_parent_input)",
            "session form names the worktree"
        );
    }
}
