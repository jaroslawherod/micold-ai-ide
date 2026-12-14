//! #2061 T010 (research R8, D1): every request that drives a session is checked by
//! `authz::may_drive` before it is served — refused for a daemon the viewer does not see — and the
//! requests served before #2061 still succeed with the check in place.

use std::sync::Arc;

use serde_json::json;

use crate::ws_support::{fast, serve, Scripted, Ws, ALLOWED};

async fn client_seeing(daemons: &[&str]) -> Ws {
    let directory = Arc::new(Scripted::default());
    for id in daemons {
        directory.add_daemon(id);
    }
    let addr = serve(directory, fast()).await;
    Ws::connect(addr, Some(ALLOWED)).await.expect("upgrade")
}

#[tokio::test]
async fn a_write_request_for_a_daemon_the_viewer_does_not_see_is_refused() {
    let mut ws = client_seeing(&["d1"]).await;
    for request in [
        json!({"id":1,"type":"create_session","daemon":"d9","project":"p","location":"l","kind":"terminal"}),
        json!({"id":1,"type":"end_session","daemon":"d9","session":"s"}),
        json!({"id":1,"type":"rename_session","daemon":"d9","session":"s","name":"x"}),
        json!({"id":1,"type":"open_terminal","daemon":"d9","session":"s"}),
        json!({"id":1,"type":"open_transcript","daemon":"d9","project":"p","session":"s"}),
        json!({"id":1,"type":"send_prompt","daemon":"d9","session":"s","text":"hi"}),
    ] {
        let reply = ws.ask(request.clone()).await;
        assert_eq!(reply["type"], "error", "{request}");
        assert_eq!(reply["code"], "refused", "{request}");
        assert_eq!(reply["reason"], "not_permitted", "{request}");
    }
}

#[tokio::test]
async fn a_write_request_for_a_visible_daemon_passes_the_check() {
    let mut ws = client_seeing(&["d1"]).await;
    let reply = ws
        .ask(json!({"id":2,"type":"end_session","daemon":"d1","session":"s"}))
        .await;
    assert_ne!(reply["reason"], "not_permitted", "{reply}");
}

/// The regression guard of T011: the requests `/api/ws` served before #2061 answer as before.
#[tokio::test]
async fn the_requests_served_before_still_succeed_with_the_check_in_place() {
    let mut ws = client_seeing(&["d1"]).await;
    assert_eq!(ws.ask(json!({"id":1,"type":"ping"})).await["type"], "pong");
    assert_eq!(
        ws.ask(json!({"id":2,"type":"list_daemons"})).await["type"],
        "daemons"
    );
    assert_eq!(
        ws.ask(json!({"id":3,"type":"list_sessions"})).await["type"],
        "sessions"
    );
    assert_eq!(
        ws.ask(json!({"id":4,"type":"read_session","daemon":"d1","project":"p","session":"s"}))
            .await["type"],
        "session_content"
    );
    assert_eq!(
        ws.ask(json!({"id":5,"type":"subscribe"})).await["type"],
        "subscribed"
    );
    assert_eq!(
        ws.ask(json!({"id":6,"type":"list_providers","daemon":"d9"}))
            .await["reason"],
        "unsupported",
        "list_providers reads, so it is not checked; M1b serves it"
    );
}

/// A directory that serves no structured sessions answers a visible daemon's follow and prompt
/// with `unsupported`, not `not_permitted`.
#[tokio::test]
async fn a_structured_request_for_a_visible_daemon_reaches_the_directory() {
    let mut ws = client_seeing(&["d1"]).await;
    for request in [
        json!({"id":1,"type":"open_transcript","daemon":"d1","project":"p","session":"s"}),
        json!({"id":2,"type":"send_prompt","daemon":"d1","session":"s","text":"hi"}),
        json!({"id":3,"type":"open_terminal","daemon":"d1","session":"s"}),
        json!({"id":4,"type":"create_session","daemon":"d1","project":"p","location":"l","kind":"terminal"}),
        json!({"id":5,"type":"rename_session","daemon":"d1","session":"s","name":"x"}),
        json!({"id":6,"type":"set_model","daemon":"d1","session":"s","model":"sonnet"}),
        json!({"id":7,"type":"dismiss_lost_to_oom","daemon":"d1","session":"s"}),
    ] {
        let reply = ws.ask(request.clone()).await;
        assert_eq!(reply["reason"], "unsupported", "{request}: {reply}");
    }
}
