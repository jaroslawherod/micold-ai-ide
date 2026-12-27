//! Which session each connection has in view (feature 039, wire W1.1, W1.2).
//!
//! Pure, no I/O, and lost when the service stops: a connection reports again after every `Welcome`.
//! The service counts an attention event only for a session that [`Views::is_in_view`] denies.

use std::collections::HashMap;

use micold_core::platform::protocol::messages::WindowView;
use micold_core::sessions::session::SessionId;

use crate::platform::state::ClientId;

/// The session each reporting connection has in view.
#[derive(Debug, Default)]
pub struct Views(HashMap<ClientId, Option<SessionId>>);

impl Views {
    /// Store `client`'s report in place of its last one. A report without keyboard focus has no
    /// session in view (FR-016), whatever it carries.
    ///
    /// Returns the session the report brought into view (W2.2, FR-019): the one it names, unless
    /// this connection's last report named it already.
    pub fn set_view(&mut self, client: ClientId, view: WindowView) -> Option<SessionId> {
        let in_view = view.in_view.filter(|_| view.focused);
        let before = self.0.insert(client, in_view).flatten();
        in_view.filter(|session| before != Some(*session))
    }

    /// Forget `client`'s report: its connection ended.
    pub fn remove(&mut self, client: ClientId) {
        self.0.remove(&client);
    }

    /// Whether any connection reports `session` in view.
    pub fn is_in_view(&self, session: SessionId) -> bool {
        self.0.values().any(|in_view| *in_view == Some(session))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST_WINDOW: ClientId = 1;
    const SECOND_WINDOW: ClientId = 2;

    fn session(n: u128) -> SessionId {
        SessionId::from_uuid(uuid::Uuid::from_u128(n))
    }

    fn viewing(session: SessionId) -> WindowView {
        WindowView {
            focused: true,
            in_view: Some(session),
        }
    }

    #[test]
    fn a_second_report_from_a_connection_replaces_its_first() {
        let (a, b) = (session(1), session(2));
        let mut views = Views::default();

        views.set_view(FIRST_WINDOW, viewing(a));
        views.set_view(FIRST_WINDOW, viewing(b));

        assert!(
            views.is_in_view(b),
            "the window's last report names the session it has in view"
        );
        assert!(
            !views.is_in_view(a),
            "one window has one session in view: its earlier report is replaced, not kept"
        );
    }

    /// U59 (FR-019): the report tells the service which session came into view.
    #[test]
    fn a_report_returns_the_session_that_came_into_view() {
        let (a, b) = (session(1), session(2));
        let mut views = Views::default();

        assert_eq!(
            views.set_view(FIRST_WINDOW, viewing(a)),
            Some(a),
            "the window's first report brings its session into view"
        );
        assert_eq!(
            views.set_view(FIRST_WINDOW, viewing(b)),
            Some(b),
            "a report naming another session brings that one into view"
        );
    }

    /// U60 (FR-019): a report that brings nothing into view returns nothing.
    #[test]
    fn a_report_naming_the_same_session_or_none_returns_nothing() {
        let a = session(1);
        let mut views = Views::default();
        views.set_view(FIRST_WINDOW, viewing(a));

        assert_eq!(
            views.set_view(FIRST_WINDOW, viewing(a)),
            None,
            "the session was in this window's view already"
        );
        assert_eq!(
            views.set_view(
                FIRST_WINDOW,
                WindowView {
                    focused: true,
                    in_view: None,
                },
            ),
            None,
            "a report with no session brings none into view"
        );
        assert_eq!(
            views.set_view(
                FIRST_WINDOW,
                WindowView {
                    focused: false,
                    in_view: Some(a),
                },
            ),
            None,
            "a window without keyboard focus has no session in view"
        );
    }

    #[test]
    fn an_unfocused_report_is_stored_with_nothing_in_view() {
        let a = session(1);
        let mut views = Views::default();

        views.set_view(
            FIRST_WINDOW,
            WindowView {
                focused: false,
                in_view: Some(a),
            },
        );

        assert!(
            !views.is_in_view(a),
            "a window without keyboard focus has no session in view, whatever its report carried"
        );
    }

    #[test]
    fn a_session_is_in_view_while_any_report_names_it() {
        let (a, b, nobody_views) = (session(1), session(2), session(3));
        let mut views = Views::default();

        views.set_view(FIRST_WINDOW, viewing(a));
        views.set_view(SECOND_WINDOW, viewing(b));

        assert!(views.is_in_view(a), "the first window has it in view");
        assert!(views.is_in_view(b), "the second window has it in view");
        assert!(
            !views.is_in_view(nobody_views),
            "no report names this session"
        );

        views.set_view(
            FIRST_WINDOW,
            WindowView {
                focused: true,
                in_view: None,
            },
        );
        assert!(
            !views.is_in_view(a),
            "the only window that had it in view reports nothing in view now"
        );
        assert!(views.is_in_view(b), "the other window's report stands");
    }

    #[test]
    fn a_removed_connection_s_report_is_forgotten() {
        let a = session(1);
        let mut views = Views::default();
        views.set_view(FIRST_WINDOW, viewing(a));
        views.set_view(SECOND_WINDOW, viewing(a));

        views.remove(FIRST_WINDOW);
        assert!(
            views.is_in_view(a),
            "the second window still has the session in view"
        );

        views.remove(SECOND_WINDOW);
        assert!(
            !views.is_in_view(a),
            "no connection is left that reported the session in view"
        );
    }

    /// Two connections on one session: it stays in view until both are gone.
    #[test]
    fn a_session_two_connections_show_stays_in_view_until_both_are_gone() {
        let a = session(1);
        let mut views = Views::default();
        views.set_view(FIRST_WINDOW, viewing(a));
        views.set_view(SECOND_WINDOW, viewing(a));
        views.remove(FIRST_WINDOW);
        assert!(views.is_in_view(a));
        views.remove(SECOND_WINDOW);
        assert!(!views.is_in_view(a));
    }
}
