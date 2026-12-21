//! #1742 M2 (T017, US2): each `/api/ws` connection has its own request budget. A request over it
//! is answered `rate_limited` / `session_rate` and the connection stays open; other connections,
//! of the same user or not, are served; terminal input and resize take no token.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use micold_core::orchestrator::limits::Limit;
use micold_core::orchestrator::metrics::{Metrics, RefusalKind};
use micold_daemon::orchestrator::config::LimitSettings;
use micold_daemon::orchestrator::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws};

fn nz(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

/// An orchestrator whose connections may send `rate` requests a second, `burst` at once, counting
/// refusals into the returned metrics.
async fn limited(rate: u32, burst: u32) -> (Api, Arc<Metrics>) {
    with_limit(Limit::On(nz(rate)), burst).await
}

async fn with_limit(limit: Limit, burst: u32) -> (Api, Arc<Metrics>) {
    let metrics = Arc::new(Metrics::default());
    let api = Api::start_with(ApiOptions {
        limits: LimitSettings {
            session_requests_per_second: limit,
            session_request_burst: nz(burst),
            ..LimitSettings::default()
        },
        metrics: Arc::clone(&metrics),
        ..fast()
    })
    .await;
    (api, metrics)
}

/// A request any connection may send and the orchestrator answers itself.
fn cheap(id: u64) -> Value {
    json!({"id": id, "type": "list_daemon_details"})
}

fn is_rate_limited(reply: &Value) -> bool {
    reply["type"] == "error" && reply["code"] == "rate_limited"
}

/// Send requests `ids` at once, then read their replies in order.
async fn burst_of(ws: &mut Ws, ids: std::ops::RangeInclusive<u64>) -> Vec<Value> {
    for id in ids.clone() {
        ws.send(cheap(id)).await;
    }
    let mut replies = Vec::new();
    for id in ids {
        replies.push(ws.reply(id).await);
    }
    replies
}

/// One token a second: nothing refills while a test sends its burst.
const SLOW: u32 = 1;

/// US2.1, FR-004: the request over the budget is refused naming the limit; the connection stays
/// open and answers the next request.
#[tokio::test]
async fn the_request_over_the_budget_is_refused_and_the_connection_stays_open() {
    const BURST: u32 = 3;
    let (api, _) = limited(SLOW, BURST).await;
    let mut ws = api.client().await;
    let replies = burst_of(&mut ws, 1..=u64::from(BURST) + 1).await;
    for reply in &replies[..BURST as usize] {
        assert_eq!(reply["type"], "daemon_details", "within the burst: {reply}");
    }
    assert_eq!(
        replies[BURST as usize],
        json!({"id": u64::from(BURST) + 1, "type": "error", "code": "rate_limited",
               "reason": "session_rate",
               "message": format!("session request limit: {SLOW}/s, burst {BURST}")}),
        "contracts/client-api.md: the refusal answers the request by its id"
    );
    let next = ws.ask(cheap(99)).await;
    assert!(
        next["type"] == "daemon_details" || is_rate_limited(&next),
        "the connection is still open and answering: {next}"
    );
}

/// US2.3: a limited connection that waits one refill window is served again.
#[tokio::test]
async fn after_one_refill_window_it_is_served_again() {
    let (api, _) = limited(SLOW, 1).await;
    let mut ws = api.client().await;
    assert_eq!(ws.ask(cheap(1)).await["type"], "daemon_details");
    assert!(
        is_rate_limited(&ws.ask(cheap(2)).await),
        "the budget is spent"
    );
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let reply = ws.ask(cheap(3)).await;
    assert_eq!(reply["type"], "daemon_details", "refilled: {reply}");
}

/// US2.2, US2.4, SC-002: one connection at 10x its limit; the same user's other connection, within
/// its own, is served every time.
#[tokio::test]
async fn the_same_users_other_connection_is_served_while_one_is_at_ten_times_its_limit() {
    const BURST: u32 = 5;
    let (api, _) = limited(SLOW, BURST).await;
    let mut noisy = api.client().await;
    let mut quiet = api.client().await;
    let noisy_replies = burst_of(&mut noisy, 1..=u64::from(10 * BURST)).await;
    assert!(
        noisy_replies.iter().any(is_rate_limited),
        "the noisy connection is limited"
    );
    for reply in burst_of(&mut quiet, 1..=u64::from(BURST)).await {
        assert_eq!(
            reply["type"], "daemon_details",
            "the other connection has its own budget: {reply}"
        );
    }
}

/// Research R2: terminal input and resize frames take no token; a request after 100 of them still
/// has the whole burst.
#[tokio::test]
async fn terminal_input_and_resize_take_no_token() {
    const BURST: u32 = 2;
    let (api, _) = limited(SLOW, BURST).await;
    let mut ws = api.client().await;
    for id in 1..=100u64 {
        ws.send(
            json!({"id": id, "type": "terminal_input", "session": "s", "serial": id,
                       "data": "YQ=="}),
        )
        .await;
    }
    for id in 101..=110u64 {
        ws.send(
            json!({"id": id, "type": "terminal_resize", "session": "s", "cols": 80,
                       "rows": 24}),
        )
        .await;
    }
    for id in 1..=110u64 {
        let reply = ws.reply(id).await;
        assert!(
            !is_rate_limited(&reply),
            "a terminal frame took a token: {reply}"
        );
    }
    for reply in burst_of(&mut ws, 201..=200 + u64::from(BURST)).await {
        assert_eq!(
            reply["type"], "daemon_details",
            "the burst is whole: {reply}"
        );
    }
}

/// FR-009: every refusal is one `session_rate` refusal in the metrics.
#[tokio::test]
async fn each_refusal_counts_one_session_rate_refusal() {
    const BURST: u32 = 2;
    let (api, metrics) = limited(SLOW, BURST).await;
    let mut ws = api.client().await;
    let refused = burst_of(&mut ws, 1..=12)
        .await
        .iter()
        .filter(|reply| is_rate_limited(reply))
        .count() as u64;
    assert!(refused > 0, "the burst was exceeded");
    assert_eq!(metrics.refusals(RefusalKind::SessionRate), refused);
}

/// FR-006: `"off"` is no limit: 10x the default rate at once is all served.
#[tokio::test]
async fn an_off_limit_never_refuses() {
    let (api, metrics) = with_limit(Limit::Off, 1).await;
    let mut ws = api.client().await;
    for reply in burst_of(&mut ws, 1..=200).await {
        assert_eq!(reply["type"], "daemon_details", "no limit: {reply}");
    }
    assert_eq!(metrics.refusals(RefusalKind::SessionRate), 0);
}
