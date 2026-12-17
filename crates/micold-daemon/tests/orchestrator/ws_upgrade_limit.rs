//! #1742 M3 (T028, US2.5, FR-003a): `/api/ws` upgrades are limited per source address. The upgrade
//! over the limit completes and is closed 4429 `rate_limited` before any authentication frame is
//! read; another address is served; behind a trusted proxy the forwarded address is the key.

use std::net::{IpAddr, SocketAddr};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use micold_core::orchestrator::limits::Limit;
use micold_core::orchestrator::metrics::{Metrics, RefusalKind};
use micold_daemon::orchestrator::config::LimitSettings;
use micold_daemon::orchestrator::ws::ApiOptions;
use tokio::net::{TcpSocket, TcpStream};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::ws_support::{fast, Api, Ws, ALLOWED};

const PER_MINUTE: u32 = 2;

async fn limited(trusted_proxies: Vec<IpAddr>) -> (Api, Arc<Metrics>) {
    let metrics = Arc::new(Metrics::default());
    let api = Api::start_with(ApiOptions {
        limits: LimitSettings {
            upgrades_per_minute: Limit::On(NonZeroU32::new(PER_MINUTE).unwrap()),
            ..LimitSettings::default()
        },
        trusted_proxies,
        metrics: Arc::clone(&metrics),
        ..fast()
    })
    .await;
    (api, metrics)
}

/// An upgrade of `/api/ws` from local address `from`, with `forwarded` as `X-Forwarded-For`;
/// nothing is sent after it.
async fn upgrade(addr: SocketAddr, from: &str, forwarded: Option<&str>) -> Ws {
    let mut request = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("origin", ALLOWED.parse().unwrap());
    if let Some(forwarded) = forwarded {
        request
            .headers_mut()
            .insert("x-forwarded-for", forwarded.parse().unwrap());
    }
    let socket = TcpSocket::new_v4().unwrap();
    socket
        .bind(SocketAddr::new(from.parse().unwrap(), 0))
        .unwrap();
    let stream: TcpStream = socket.connect(addr).await.expect("the listener accepts");
    let (socket, _) = tokio_tungstenite::client_async(request, stream)
        .await
        .expect("the upgrade completes, even over the limit");
    Ws(socket)
}

/// The close the server sends: its code and reason.
async fn close_of(ws: &mut Ws) -> Option<(u16, String)> {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.0.next())
            .await
            .expect("the server closes the socket")
        {
            Some(Ok(Message::Close(frame))) => {
                return frame.map(|f| (u16::from(f.code), f.reason.to_string()))
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            other => panic!("expected a close frame: {other:?}"),
        }
    }
}

/// A socket that is served: it answers a ping request after signing in.
async fn is_served(ws: &mut Ws) -> bool {
    ws.send(serde_json::json!({"type": "auth", "token": micold_daemon::orchestrator::authn::STATIC_TOKEN}))
        .await;
    ws.next().await["type"] == "auth_ok"
}

/// US2.5, FR-003a: the third upgrade from one address is closed 4429 `rate_limited` with no frame
/// sent by the client; the first two are served; another address is served.
#[tokio::test]
async fn the_upgrade_over_the_limit_is_closed_4429_before_any_frame_is_read() {
    let (api, metrics) = limited(Vec::new()).await;
    for n in 0..PER_MINUTE {
        let mut ws = upgrade(api.addr, "127.0.0.1", None).await;
        assert!(is_served(&mut ws).await, "upgrade {n} is within the limit");
    }
    let mut over = upgrade(api.addr, "127.0.0.1", None).await;
    assert_eq!(
        close_of(&mut over).await,
        Some((4429, "rate_limited".to_owned())),
        "closed with no authentication frame sent"
    );
    let mut other = upgrade(api.addr, "127.0.0.2", None).await;
    assert!(is_served(&mut other).await, "another address is served");
    assert_eq!(
        metrics.refusals(RefusalKind::UpgradeRate),
        1,
        "FR-009: the refusal is counted as upgrade_rate"
    );
}

/// Behind a trusted proxy the forwarded address is the key: two clients through one proxy address
/// each get their own budget.
#[tokio::test]
async fn behind_a_trusted_proxy_each_forwarded_address_has_its_own_budget() {
    let (api, _) = limited(vec!["127.0.0.1".parse().unwrap()]).await;
    for _ in 0..PER_MINUTE {
        let mut ws = upgrade(api.addr, "127.0.0.1", Some("10.0.0.1")).await;
        assert!(is_served(&mut ws).await);
    }
    let mut over = upgrade(api.addr, "127.0.0.1", Some("10.0.0.1")).await;
    assert_eq!(close_of(&mut over).await.map(|c| c.0), Some(4429));
    let mut other = upgrade(api.addr, "127.0.0.1", Some("10.0.0.2")).await;
    assert!(
        is_served(&mut other).await,
        "a second forwarded address through the same proxy has its own budget"
    );
}

/// An address that is not a trusted proxy cannot pick its own key with a header.
#[tokio::test]
async fn an_untrusted_peer_cannot_change_its_key_with_a_header() {
    let (api, _) = limited(Vec::new()).await;
    for n in 0..PER_MINUTE {
        let mut ws = upgrade(api.addr, "127.0.0.1", Some(&format!("10.0.0.{n}"))).await;
        assert!(is_served(&mut ws).await);
    }
    let mut over = upgrade(api.addr, "127.0.0.1", Some("10.9.9.9")).await;
    assert_eq!(close_of(&mut over).await.map(|c| c.0), Some(4429));
}
