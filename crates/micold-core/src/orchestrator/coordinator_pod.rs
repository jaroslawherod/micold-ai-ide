//! A coordinator's runtime as the orchestrator stores it (#2460, data-model.md): where its
//! session runs and how far it got. Milestone 1 uses `Placement::None` (a session started on a
//! chosen daemon) with the `Running` and `Removed` states; milestone 2 adds the dedicated pod and
//! its transitions.

/// Where a coordinator's session runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// A daemon pod of its own (milestone 2).
    Dedicated,
    /// No dedicated pod: its session is started on a daemon the user chose (US1.4, US5).
    None,
}

/// How far a coordinator's runtime got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodState {
    /// Its pod is being created or its session started.
    Starting,
    /// Its session runs.
    Running,
    /// Its pod or session was lost and is being replaced.
    Recovering,
    /// It gave up; the cause says why.
    Failed,
    /// It is being removed.
    Removing,
    /// It was removed: every later request on it is refused.
    Removed,
}

macro_rules! text_enum {
    ($ty:ty { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $ty {
            /// The stored text.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            /// The value stored as `text`; `None` for any other text.
            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

text_enum!(Placement { Dedicated => "dedicated", None => "none" });
text_enum!(PodState {
    Starting => "starting",
    Running => "running",
    Recovering => "recovering",
    Failed => "failed",
    Removing => "removing",
    Removed => "removed",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_and_placement_reads_back_from_its_text() {
        for state in [
            PodState::Starting,
            PodState::Running,
            PodState::Recovering,
            PodState::Failed,
            PodState::Removing,
            PodState::Removed,
        ] {
            assert_eq!(PodState::parse(state.as_str()), Some(state));
        }
        for placement in [Placement::Dedicated, Placement::None] {
            assert_eq!(Placement::parse(placement.as_str()), Some(placement));
        }
        assert_eq!(PodState::parse("gone"), None);
    }
}
