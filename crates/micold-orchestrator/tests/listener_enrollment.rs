//! The orchestrator's `/listener/v1` endpoint and the listener's HTTP token client
//! (#2689, T013, FR-006, FR-012, contracts/listener-enrollment.md): bearer guard, token
//! unavailable then available, `409 already_enrolled`, the token never in an error or a log line.

#[path = "../../micold-core/tests/support/log_capture.rs"]
mod log_capture;
use std::io::Write;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use micold_orchestrator::fleet::listener::token_client::{
    HttpTokens, TokenAnswer, TokenSource, Unavailable,
};
use micold_orchestrator::fleet::listener_api::{DaemonLookup, DaemonStanding, ListenerApi};
use micold_orchestrator::fleet::provisioning::FakeMinter;
use micold_orchestrator::platform::http_min;
use tracing_subscriber::fmt::MakeWriter;

const CREDENTIAL: &str = "listener-credential-0123456789";
const TOKEN: &str = "mce_fake";

struct Standing(Mutex<DaemonStanding>, Mutex<Vec<String>>);

impl DaemonLookup for Standing {
    fn standing<'a>(&'a self, _: &'a str) -> BoxFuture<'a, DaemonStanding> {
        let now = *self.0.lock().unwrap();
        Box::pin(async move { now })
    }

    fn volume_replaced<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, ()> {
        self.1.lock().unwrap().push(daemon_id.to_owned());
        Box::pin(async {})
    }
}

fn api(standing: DaemonStanding) -> (Arc<ListenerApi>, Arc<Standing>) {
    let lookup = Arc::new(Standing(Mutex::new(standing), Mutex::default()));
    let api = ListenerApi::new(CREDENTIAL, lookup.clone(), FakeMinter::new());
    (Arc::new(api), lookup)
}

fn bearer(value: &str) -> String {
    format!("Bearer {value}")
}

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Buf {
    type Writer = Buf;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn a_missing_or_wrong_credential_is_401() {
    let (api, _) = api(DaemonStanding::Starting);
    let body = br#"{"daemonId":"d1"}"#;
    let (none, _) = api
        .handle("POST", "/listener/v1/enrollment", None, body)
        .await;
    let wrong = bearer("nope");
    let (bad, text) = api
        .handle("POST", "/listener/v1/enrollment", Some(&wrong), body)
        .await;
    assert_eq!((none, bad), (401, 401));
    assert!(!text.contains(TOKEN));
}

/// #2806: an enrolled daemon asked for on a volume the listener just made is lost, and only then.
#[tokio::test]
async fn an_enrolled_daemon_on_a_new_volume_is_reported_lost() {
    let (api, lookup) = api(DaemonStanding::Enrolled);
    let auth = bearer(CREDENTIAL);
    let (kept, _) = api
        .handle(
            "POST",
            "/listener/v1/enrollment",
            Some(&auth),
            br#"{"daemonId":"d1"}"#,
        )
        .await;
    assert_eq!(kept, 409);
    assert!(
        lookup.1.lock().unwrap().is_empty(),
        "a kept volume is not a loss"
    );
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let (new, _) = api
        .handle(
            "POST",
            "/listener/v1/enrollment",
            Some(&auth),
            br#"{"daemonId":"d1","newVolume":true}"#,
        )
        .await;
    assert_eq!(new, 409);
    assert_eq!(*lookup.1.lock().unwrap(), vec!["d1".to_owned()]);
}

#[tokio::test]
async fn healthz_answers_200_with_the_credential() {
    let (api, _) = api(DaemonStanding::Unknown);
    let auth = bearer(CREDENTIAL);
    let (status, _) = api
        .handle("GET", "/listener/v1/healthz", Some(&auth), b"")
        .await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn enrollment_by_standing_and_rate_limit() {
    let auth = bearer(CREDENTIAL);
    let body = br#"{"daemonId":"d1"}"#;
    let path = "/listener/v1/enrollment";

    let (unknown, _) = api(DaemonStanding::Unknown);
    let (status, text) = unknown.handle("POST", path, Some(&auth), body).await;
    assert_eq!((status, text.contains("unknown_daemon")), (404, true));

    let (enrolled, _) = api(DaemonStanding::Enrolled);
    let (status, text) = enrolled.handle("POST", path, Some(&auth), body).await;
    assert_eq!((status, text.contains("already_enrolled")), (409, true));

    let (starting, _) = api(DaemonStanding::Starting);
    let (status, text) = starting.handle("POST", path, Some(&auth), body).await;
    assert_eq!(status, 200);
    let reply: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(reply["token"], TOKEN);
    assert!(reply["enrollUrl"].is_string() && reply["caSha256"].is_string());
    let (again, text) = starting.handle("POST", path, Some(&auth), body).await;
    assert_eq!(again, 429);
    assert!(!text.contains(TOKEN));
}

/// Serve `api` over plain HTTP, one request per connection, for [`HttpTokens`].
async fn serve(api: Arc<ListenerApi>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let api = Arc::clone(&api);
            tokio::spawn(async move {
                let Ok(Ok(head)) = http_min::read_head(&mut stream).await else {
                    return;
                };
                let body = http_min::read_body(&mut stream, &head, 4096)
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or_default();
                let (status, text) = api
                    .handle(
                        &head.method,
                        head.path(),
                        head.header("authorization"),
                        &body,
                    )
                    .await;
                let _ =
                    http_min::write_reply(&mut stream, &http_min::Reply::json(status, text)).await;
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn the_client_sees_unavailable_then_a_grant_then_already_enrolled_and_logs_no_token() {
    let logs = Buf::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(logs.clone())
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let _guard = crate::log_capture::set_default(subscriber);

    let dir = tempfile::tempdir().unwrap();
    let credential = dir.path().join("token");
    std::fs::write(&credential, format!("{CREDENTIAL}\n")).unwrap();
    let (api, standing) = api(DaemonStanding::Unknown);
    let base = serve(api).await;
    let client = HttpTokens::new(&base, credential, None);

    assert_eq!(client.enrollment("d1").await, Err(Unavailable));
    *standing.0.lock().unwrap() = DaemonStanding::Starting;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let granted = client.enrollment("d1").await.unwrap();
    assert!(matches!(&granted, TokenAnswer::Grant { token, .. } if token == TOKEN));
    assert!(!format!("{granted:?}").contains(TOKEN));
    *standing.0.lock().unwrap() = DaemonStanding::Enrolled;
    assert_eq!(
        client.enrollment("d2").await,
        Ok(TokenAnswer::AlreadyEnrolled)
    );

    // On a volume made new, the same answer is told to the orchestrator as a loss (#2806).
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    assert_eq!(
        client.enrollment_on_new_volume("d2").await,
        Ok(TokenAnswer::AlreadyEnrolled)
    );
    assert_eq!(*standing.1.lock().unwrap(), vec!["d2".to_owned()]);

    let written = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(!written.contains(TOKEN), "token in logs: {written}");
}

/// A source that only knows `enrollment`: asking on a new volume falls back to it.
struct Plain;

impl TokenSource for Plain {
    fn enrollment<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>> {
        Box::pin(async { Ok(TokenAnswer::AlreadyEnrolled) })
    }
}

#[tokio::test]
async fn a_source_without_a_new_volume_call_answers_as_for_any_volume() {
    assert_eq!(
        Plain.enrollment_on_new_volume("d1").await,
        Ok(TokenAnswer::AlreadyEnrolled)
    );
}
