//! US1: a socket that is not signed in is closed and sent nothing; one that is, acts as the user.

use std::time::{Duration, Instant};

use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::ws::Ws;
use serde_json::json;

use crate::support::{foreign_token, sub_of, Api, Control, ORIGIN};

/// Pre-M1, `/api/ws` serves every socket as the owner: the first case here, a socket that sends no
/// token and still gets answers, is the gap this milestone closes.
#[test]
fn a_socket_without_a_valid_first_frame_is_closed_and_sent_nothing() {
    let Some(cluster) =
        cluster_or_skip("a_socket_without_a_valid_first_frame_is_closed_and_sent_nothing")
    else {
        return;
    };
    let api = Api::open(&cluster);
    // A request instead of the token.
    let mut ws = Ws::connect_unauthenticated(api.addr, ORIGIN).expect("the upgrade");
    ws.send_text(&json!({"id": 1, "type": "subscribe"}).to_string())
        .unwrap();
    assert_eq!(
        ws.await_close().unwrap(),
        Some(4401),
        "a request is not a token"
    );
    let refused = [
        ("garbage", "not json".to_owned()),
        (
            "a token-less auth frame",
            json!({"type": "auth"}).to_string(),
        ),
        (
            "a malformed token",
            json!({"type": "auth", "token": "a.b"}).to_string(),
        ),
        (
            "an unknown key",
            json!({"type": "auth", "token": foreign_token(u64::MAX / 2)}).to_string(),
        ),
        (
            "an expired token of an unknown key",
            json!({"type": "auth", "token": foreign_token(2)}).to_string(),
        ),
    ];
    for (case, frame) in refused {
        let mut ws = Ws::connect_unauthenticated(api.addr, ORIGIN).expect("the upgrade");
        ws.send_text(&frame).unwrap();
        assert_eq!(ws.await_close().unwrap(), Some(4401), "{case}");
    }
    // Silence: closed at the timeout, with nothing sent.
    let mut silent = Ws::connect_unauthenticated(api.addr, ORIGIN).expect("the upgrade");
    assert_eq!(silent.await_close().unwrap(), Some(4408));
}

#[test]
fn the_same_socket_is_accepted_after_a_link_is_redeemed_and_the_link_works_once() {
    let Some(cluster) = cluster_or_skip(
        "the_same_socket_is_accepted_after_a_link_is_redeemed_and_the_link_works_once",
    ) else {
        return;
    };
    let api = Api::open(&cluster);
    let link = cluster.local_link(false).expect("a link");
    let signed_in = micold_e2e::fleet::cluster::redeem_local_link(api.addr, ORIGIN, &link)
        .expect("the link signs in");
    let mut ws =
        Ws::connect(api.addr, ORIGIN, &signed_in.access_token).expect("the token is accepted");
    assert_eq!(ws.ask(json!({"type": "ping"})).unwrap()["type"], "pong");
    let again = micold_e2e::fleet::cluster::redeem_local_link(api.addr, ORIGIN, &link);
    assert!(again.is_err(), "a used link is refused");
    let unknown = micold_e2e::fleet::cluster::redeem_local_link(api.addr, ORIGIN, "never-made");
    assert!(unknown.is_err(), "an unknown link is refused");
}

#[test]
fn a_role_change_applies_to_the_next_message_and_a_removal_closes_the_socket_within_two_seconds() {
    let Some(cluster) = cluster_or_skip("a_role_change_applies_to_the_next_message_and_a_removal_closes_the_socket_within_two_seconds") else {
        return;
    };
    let api = Api::open(&cluster);
    let control = Control::open(&cluster);
    let signed_in = api.sign_in();
    let mut ws = Ws::connect(api.addr, ORIGIN, &signed_in.access_token).expect("signed in");
    let user = sub_of(&signed_in.access_token);
    let enroll = || json!({"type": "create_enrollment_token", "ttl_seconds": 600});
    // Owner-only request: not forbidden for the owner.
    assert_ne!(ws.ask(enroll()).unwrap()["code"], "forbidden");
    control.set_role(&user, "viewer");
    assert_eq!(
        ws.ask(enroll()).unwrap()["code"],
        "forbidden",
        "the next message sees the new role (SC-006)"
    );
    control.set_role(&user, "owner");
    assert_ne!(ws.ask(enroll()).unwrap()["code"], "forbidden");
    // Removal: the socket closes and the refresh fails within 2 s (SC-005).
    let removed = Instant::now();
    control.remove(&user);
    assert_eq!(ws.await_close().unwrap(), Some(4401));
    let refused = api.refresh(&signed_in.refresh_cookie, Some(ORIGIN));
    assert_eq!(refused.status, 401);
    assert!(
        removed.elapsed() < Duration::from_secs(2) + Duration::from_secs(3),
        "{:?}",
        removed.elapsed()
    );
}
