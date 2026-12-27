//! The enrollment endpoint over real TLS on loopback (#1729, contracts/enroll-http.md): the 200
//! shape, the 400/403/409 mapping, the 16 KiB body cap, the 429 failure limit, and a reply that
//! never echoes the token.

use std::sync::Arc;

use micold_core::access::enroll::CreateToken;
/// The 16 KiB cap of contracts/enroll-http.md, spelled out so a changed constant fails here.
const MAX_BODY: usize = 16 * 1024;

#[path = "support/enroll_rig.rs"]
mod enroll_rig;
use enroll_rig::{csr, rig};

fn error_of(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body).unwrap()["error"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// #1742 (US3.1): once the stop signal arrives the enrollment listener accepts nobody: a token
/// that was good a moment earlier cannot enroll, and the port refuses the connection.
#[tokio::test]
async fn enrollment_stops_accepting_at_the_stop_signal() {
    let rig = rig().await;
    let token = rig.token(CreateToken::default());
    rig.stop.trigger();
    let started = std::time::Instant::now();
    while tokio::net::TcpStream::connect(rig.addr).await.is_ok() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the enrollment listener still accepts after the stop signal"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    drop(token);
}

/// #1742 (review A F3): the drain waits for an enrollment exchange begun before the signal, so a
/// one-time token is not redeemed with no certificate delivered and the pool closed under it. A
/// peer that connected and said nothing is such an exchange: the drain is not done while it lasts
/// and is, at once, when it ends.
#[tokio::test]
async fn the_drain_waits_for_an_enrollment_exchange_in_hand() {
    let rig = rig().await;
    let peer = tokio::net::TcpStream::connect(rig.addr).await.unwrap();
    // Accepted, its handshake begun.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    rig.stop.trigger();
    let waiting = tokio::spawn({
        let stop = rig.stop.clone();
        async move { stop.wait_for_tasks().await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        !waiting.is_finished(),
        "the drain ended with an enrollment exchange in hand"
    );
    drop(peer);
    tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
        .await
        .expect("the drain ends once the exchange does")
        .unwrap();
    rig.stop.finished();
}

#[tokio::test]
async fn a_valid_token_and_csr_get_200_with_the_certificate_and_the_ca() {
    let rig = rig().await;
    let token = rig.token(CreateToken::default());
    let (status, body) = rig.enroll(&token, &csr(None)).await;
    assert_eq!(status, 200, "{body}");
    let reply: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(reply["daemon_id"].as_str().unwrap().starts_with("d-"));
    assert!(reply["certificate_pem"]
        .as_str()
        .unwrap()
        .contains("BEGIN CERTIFICATE"));
    assert_eq!(reply["ca_pem"].as_str().unwrap(), rig.ca_pem);
    assert_eq!(reply["ca_sha256"].as_str().unwrap(), rig.ca_sha256);
    assert!(reply["not_after"].as_u64().unwrap() > reply["not_before"].as_u64().unwrap());
    assert!(!body.contains(&token), "the reply never echoes the token");
    assert!(!body.contains("PRIVATE KEY"));
}

#[tokio::test]
async fn refusals_map_to_400_403_and_409_and_never_echo_the_token() {
    let rig = rig().await;
    let secret = "mce_ThisIsTheSecretValue";
    let spent = rig.token(CreateToken::default());
    assert_eq!(rig.enroll(&spent, &csr(None)).await.0, 200);
    let bound = rig.token(CreateToken {
        bound_daemon_id: Some(
            micold_core::platform::protocol::routing::WireDaemonId::new("want").unwrap(),
        ),
        ..CreateToken::default()
    });
    let fresh = rig.token(CreateToken::default());
    let rsa = include_str!("../../micold-core/tests/fixtures/rsa2048.csr.pem");
    let cases: Vec<(String, String, u16, &str)> = vec![
        (secret.to_owned(), csr(None), 403, "unknown_token"),
        (spent.clone(), csr(None), 403, "token_spent"),
        (fresh.clone(), "not a csr".to_owned(), 400, "malformed_csr"),
        (fresh.clone(), rsa.to_owned(), 400, "unsupported_key"),
        (bound.clone(), csr(Some("other")), 409, "id_mismatch"),
    ];
    for (token, csr, expected_status, expected_error) in cases {
        let (status, body) = rig.enroll(&token, &csr).await;
        assert_eq!(
            (status, error_of(&body).as_str()),
            (expected_status, expected_error),
            "{body}"
        );
        assert!(
            !body.contains(&token),
            "{expected_error} echoed the token: {body}"
        );
    }
    assert_eq!(
        rig.enroll(&fresh, &csr(None)).await.0,
        200,
        "refused CSRs left the token unspent"
    );
}

/// #3064: until the provisioned rows are attached nobody comes back, and a malformed request is no
/// more than that.
#[tokio::test]
async fn a_return_without_a_valid_proof_is_refused() {
    let rig = rig().await;
    let send = |body: String| {
        let rig = &rig;
        async move {
            let (status, body) = rig.send("/v1/re-enroll", body.as_bytes(), None).await;
            (status, error_of(&body))
        }
    };
    let malformed = (400, "malformed_request".to_owned());
    assert_eq!(send("{}".to_owned()).await, malformed);
    let token = rig.token(CreateToken::default());
    let (_, enrolled) = rig.enroll(&token, &csr(None)).await;
    let enrolled: serde_json::Value = serde_json::from_str(&enrolled).unwrap();
    let ask = |signature: &str| {
        serde_json::json!({
            "certificate_pem": enrolled["certificate_pem"],
            "csr_pem": csr(None),
            "signed_at": 0,
            "signature": signature,
        })
        .to_string()
    };
    assert_eq!(send(ask("not base64!")).await, malformed);
    let refused = (403, "not_expired".to_owned());
    assert_eq!(send(ask("AAAA")).await, refused, "it is in force: it links");
}

#[tokio::test]
async fn other_paths_and_bad_json_are_refused() {
    let rig = rig().await;
    assert_eq!(rig.send("/v1/other", b"{}", None).await.0, 404);
    let (status, body) = rig.send("/v1/enroll", b"{not json", None).await;
    assert_eq!(
        (status, error_of(&body).as_str()),
        (400, "malformed_request")
    );
    let (status, body) = rig.send("/v1/enroll", br#"{"token":"x"}"#, None).await;
    assert_eq!(
        (status, error_of(&body).as_str()),
        (400, "malformed_request")
    );
}

#[tokio::test]
async fn a_body_over_16_kib_is_refused_413_and_exactly_16_kib_is_read() {
    let rig = rig().await;
    let (status, body) = rig
        .send("/v1/enroll", &vec![b'x'; MAX_BODY + 1], None)
        .await;
    assert_eq!((status, error_of(&body).as_str()), (413, "too_large"));
    // The claimed length alone is enough: the server does not wait for the body.
    let (status, _) = rig.send("/v1/enroll", b"", Some(MAX_BODY + 1)).await;
    assert_eq!(status, 413);
    let (status, body) = rig.send("/v1/enroll", &vec![b' '; MAX_BODY], None).await;
    assert_eq!(
        (status, error_of(&body).as_str()),
        (400, "malformed_request")
    );
}

#[tokio::test]
async fn the_eleventh_failure_from_one_address_in_a_minute_is_429() {
    let rig = rig().await;
    for attempt in 0..10 {
        let (status, _) = rig.enroll("mce_unknown", &csr(None)).await;
        assert_eq!(status, 403, "attempt {attempt}");
    }
    let (status, body) = rig.enroll("mce_unknown", &csr(None)).await;
    assert_eq!((status, error_of(&body).as_str()), (429, "rate_limited"));
    let good = rig.token(CreateToken::default());
    assert_eq!(
        rig.enroll(&good, &csr(None)).await.0,
        429,
        "the limit is per address"
    );
}

/// #2689 (FR-006): with the listener endpoint attached, `/listener/v1` is answered over the same
/// TLS listener (bearer-guarded, the POST body read); unattached, those paths are `404`.
#[tokio::test]
async fn the_listener_endpoint_is_served_only_once_attached() {
    use micold_orchestrator::fleet::listener_api::{DaemonLookup, DaemonStanding, ListenerApi};
    use micold_orchestrator::fleet::provisioning::FakeMinter;

    struct Starting;
    impl DaemonLookup for Starting {
        fn standing<'a>(
            &'a self,
            _: &'a str,
        ) -> futures_util::future::BoxFuture<'a, DaemonStanding> {
            Box::pin(async { DaemonStanding::Starting })
        }
    }

    let rig = rig().await;
    let auth = Some("Bearer listener-secret");
    let healthz = rig
        .request("GET", "/listener/v1/healthz", auth, b"", None)
        .await;
    assert_eq!(healthz.0, 404, "not attached: {}", healthz.1);

    let api = ListenerApi::new("listener-secret", Arc::new(Starting), FakeMinter::new());
    assert!(rig.listener.set(Arc::new(api)).is_ok());
    let healthz = rig
        .request("GET", "/listener/v1/healthz", auth, b"", None)
        .await;
    assert_eq!(healthz, (200, "{}".to_owned()));
    let (status, _) = rig
        .request("GET", "/listener/v1/healthz", None, b"", None)
        .await;
    assert_eq!(status, 401);
    let body = br#"{"daemonId":"d1"}"#;
    let (status, reply) = rig
        .request("POST", "/listener/v1/enrollment", auth, body, None)
        .await;
    assert_eq!(status, 200, "{reply}");
    assert!(reply.contains("\"token\""));
    let big = vec![b'x'; MAX_BODY + 1];
    let (status, _) = rig
        .request("POST", "/listener/v1/enrollment", auth, &big, None)
        .await;
    assert_eq!(status, 413);
}
