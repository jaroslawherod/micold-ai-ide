//! When a session's turn waits on the user (feature 905), and which sessions count as unread
//! (feature 575). Render-free.

use crate::sessions::session::{Session, SessionId};

/// What the service saw a session do, as far as its turn is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnChange {
    /// The user sent a prompt: a turn starts.
    PromptSubmitted,
    /// The session worked.
    Working,
    /// The session stopped mid-turn to ask for a permission or an answer.
    AskedUser,
    /// The session finished its turn.
    Finished,
}

/// One live session's turn: whether it runs, and whether it is paused on the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Turn {
    /// No turn runs.
    #[default]
    NotInTurn,
    /// The session works on its turn.
    Working,
    /// The session stopped mid-turn to ask the user.
    Paused,
}

impl Turn {
    /// Apply `change`. A session that asks without having worked is in no turn.
    pub fn change(&mut self, change: TurnChange) {
        *self = match (*self, change) {
            (_, TurnChange::PromptSubmitted | TurnChange::Working) => Turn::Working,
            (Turn::NotInTurn, TurnChange::AskedUser) | (_, TurnChange::Finished) => Turn::NotInTurn,
            (Turn::Working | Turn::Paused, TurnChange::AskedUser) => Turn::Paused,
        };
    }

    /// Whether the session stopped mid-turn to ask the user for a permission or an answer and has
    /// not carried on since (feature 905, D2).
    pub fn paused_on_user(self) -> bool {
        self == Turn::Paused
    }
}

/// Whether `session` counts as unread for a location's or a project's attention mark (feature
/// 575, data-model "Counted session").
///
/// Unread in 039's sense (FR-016), not the session the window has in view (039 FR-019: a session
/// in view is read the moment it is), and not closed (039 US1 scenario 9: a closed session is out
/// of the user's way and must not call them back to it).
pub fn counts_as_unread(session: &Session, in_view: Option<SessionId>) -> bool {
    session.unread && !session.archived && in_view != Some(session.id)
}

#[cfg(test)]
mod counted_session_tests {
    use super::*;
    use crate::sessions::session::{AiCli, SessionLocation};

    fn unread_session() -> Session {
        let mut session = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
        session.unread = true;
        session
    }

    #[test]
    fn an_unread_session_out_of_view_counts() {
        assert!(
            counts_as_unread(&unread_session(), None),
            "an unread, not closed session no window has in view counts (575 FR-002)"
        );
    }

    #[test]
    fn the_session_in_view_does_not_count() {
        let session = unread_session();
        assert!(
            !counts_as_unread(&session, Some(session.id)),
            "the session the window has in view is not counted (039 FR-019)"
        );
    }

    #[test]
    fn a_read_session_does_not_count() {
        let mut session = unread_session();
        session.unread = false;
        assert!(
            !counts_as_unread(&session, None),
            "a session that is not unread is not counted (575 FR-002)"
        );
    }

    #[test]
    fn a_closed_unread_session_does_not_count() {
        let mut session = unread_session();
        session.archived = true;
        assert!(
            !counts_as_unread(&session, None),
            "a closed session has no row and adds to no mark (575 FR-002, US1 scenario 5)"
        );
    }

    #[test]
    fn an_unread_session_counts_while_another_is_in_view() {
        let session = unread_session();
        assert!(
            counts_as_unread(&session, Some(SessionId::new())),
            "another session in view leaves this one counted (575 FR-002)"
        );
    }
}

#[cfg(test)]
mod turn_tests {
    use super::*;

    fn after(changes: &[TurnChange]) -> Turn {
        let mut turn = Turn::default();
        for change in changes {
            turn.change(*change);
        }
        turn
    }

    #[test]
    fn a_turn_is_paused_only_while_it_waits_for_the_user() {
        use TurnChange::*;
        for (changes, paused) in [
            (&[][..], false),
            (&[AskedUser], false),
            (&[PromptSubmitted], false),
            (&[PromptSubmitted, AskedUser], true),
            (&[Working, AskedUser], true),
            (&[Working, AskedUser, AskedUser], true),
            (&[Working, AskedUser, Working], false),
            (&[Working, AskedUser, PromptSubmitted], false),
            (&[Working, AskedUser, Finished], false),
            (&[Working, Finished, AskedUser], false),
        ] {
            assert_eq!(after(changes).paused_on_user(), paused, "{changes:?}");
        }
    }
}
