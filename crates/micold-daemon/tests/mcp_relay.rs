//! The MCP credential relay against a real loopback upstream (#2175, US12, SC-018, SC-019): a real
//! relay listener, a real `ureq` call and a fake upstream on a real socket that rejects a call
//! without the credential's header. Plan tests (a) to (g) and the `403`, `401`, `502` cases.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::access::upstream_credentials::{
    UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
};
use micold_core::coordination::work_order::TaskId;
use micold_daemon::access::mcp_relay::{self, Relay, UpstreamHoldings};

const SECRET: &str = "UPSTREAM-VALUE-PROBE-7f3a";

struct Fake {
    port: u16,
    requests: Arc<AtomicUsize>,
    seen: Arc<Mutex<Vec<String>>>,
}

/// An upstream that wants `X-Api-Key: SECRET`; `/echo` returns the heads it saw, `/session` is
/// stateful, `/events` streams chunked, `/silent` stalls after its head, `/redirect` answers 302.
fn fake_upstream(key: &'static str) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (requests, seen) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(Mutex::new(Vec::new())),
    );
    let (n, log) = (Arc::clone(&requests), Arc::clone(&seen));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (n, log) = (Arc::clone(&n), Arc::clone(&log));
            std::thread::spawn(move || serve_one(stream, key, &n, &log));
        }
    });
    Fake {
        port,
        requests,
        seen,
    }
}

fn serve_one(mut stream: TcpStream, key: &str, n: &AtomicUsize, log: &Mutex<Vec<String>>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(k) => buf.extend_from_slice(&chunk[..k]),
        }
    }
    // Read the whole body before replying: closing with unread bytes in the socket sends a
    // reset, which the relay reports as a 502 (seen as a CI flake when the body came late).
    let head_len = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let body_len = String::from_utf8_lossy(&buf[..head_len])
        .lines()
        .find_map(|l| {
            let (name, value) = l.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while buf.len() < head_len + body_len {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(k) => buf.extend_from_slice(&chunk[..k]),
        }
    }
    n.fetch_add(1, Ordering::SeqCst);
    let head = String::from_utf8_lossy(&buf[..head_len]).into_owned();
    log.lock().unwrap().push(head.clone());
    let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
    let lower = head.to_ascii_lowercase();
    let reply = |s: &mut TcpStream, status: &str, extra: &str, body: &str| {
        let _ = write!(
            s,
            "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    };
    if !lower.contains(&format!("x-api-key: {}", key.to_ascii_lowercase())) {
        return reply(&mut stream, "401 Unauthorized", "", "no key");
    }
    match path.as_str() {
        "/mcp/initialize" => reply(
            &mut stream,
            "200 OK",
            "Mcp-Session-Id: s-1\r\nSet-Cookie: a=b\r\n",
            "{\"ok\":1}",
        ),
        "/mcp/call" if !lower.contains("mcp-session-id: s-1") => {
            reply(&mut stream, "400 Bad Request", "", "no session")
        }
        "/mcp/call" => reply(&mut stream, "200 OK", "", "{\"result\":\"called\"}"),
        "/mcp/echo" => reply(&mut stream, "200 OK", "", &head),
        "/mcp/redirect" => reply(&mut stream, "302 Found", "Location: /mcp/echo\r\n", ""),
        "/mcp/events" => {
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n");
            for i in 0..4 {
                let event = format!("data: {i}\n\n");
                if write!(stream, "{:x}\r\n{event}\r\n", event.len()).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            let _ = write!(stream, "0\r\n\r\n");
        }
        "/mcp/silent" => {
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n");
            std::thread::sleep(Duration::from_secs(3));
        }
        _ => reply(&mut stream, "404 Not Found", "", "none"),
    }
}

struct Rig {
    holdings: Arc<UpstreamHoldings>,
    relay: Arc<Relay>,
    addr: String,
    task: TaskId,
    token: String,
}

async fn rig(fake_port: u16, idle: Duration) -> Rig {
    rig_leased(fake_port, idle, Duration::from_secs(60)).await
}

async fn rig_leased(fake_port: u16, idle: Duration, lease: Duration) -> Rig {
    let holdings = Arc::new(UpstreamHoldings::default());
    let grant = UpstreamGrant {
        credential: UpstreamCredential {
            name: UpstreamName::parse("metrics").unwrap(),
            url: UpstreamUrl::parse(&format!("http://127.0.0.1:{fake_port}/mcp")).unwrap(),
            auth: UpstreamAuth::header("X-Api-Key", None).unwrap(),
        },
        value: SecretToken::new(SECRET),
    };
    let task = TaskId::new("task-1");
    let entries = holdings.hold(&task, "proj", &[grant], lease);
    let (relay, listener) = Relay::bind(Arc::clone(&holdings)).await.unwrap();
    let relay = Arc::new(relay.with_idle(idle));
    tokio::spawn(mcp_relay::serve(listener, Arc::clone(&relay)));
    let addr = relay
        .url_for(&entries[0].name)
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    Rig {
        holdings,
        relay,
        addr,
        task,
        token: entries[0].token.clone(),
    }
}

/// One request through the relay: its raw reply text.
async fn call(
    addr: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> String {
    let addr = addr.to_owned();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\n");
    for (n, v) in headers {
        req.push_str(&format!("{n}: {v}\r\n"));
    }
    if !body.is_empty() || method == "POST" {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    req.push_str(body);
    tokio::task::spawn_blocking(move || {
        let mut s = TcpStream::connect(&addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    })
    .await
    .unwrap()
}

fn status(reply: &str) -> &str {
    reply.lines().next().unwrap_or_default()
}

fn bearer(rig: &Rig) -> String {
    format!("Bearer {}", rig.token)
}

#[tokio::test]
async fn the_real_header_is_added_and_the_agents_own_headers_are_filtered() {
    let fake = fake_upstream(SECRET);
    let rig = rig(fake.port, Duration::from_secs(5)).await;
    let auth = bearer(&rig);
    let reply = call(
        &rig.addr,
        "GET",
        "/u/metrics/echo",
        &[
            ("Authorization", &auth),
            ("Cookie", "k=v"),
            ("Accept", "text/event-stream"),
            ("MCP-Protocol-Version", "2025-03-26"),
            ("Last-Event-ID", "9"),
            ("X-Other", "no"),
        ],
        "",
    )
    .await;
    assert!(status(&reply).contains("200"), "{reply}");
    let seen = fake
        .seen
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .to_ascii_lowercase();
    assert!(seen.contains(&format!("x-api-key: {}", SECRET.to_ascii_lowercase())));
    for kept in [
        "accept: text/event-stream",
        "mcp-protocol-version: 2025-03-26",
        "last-event-id: 9",
    ] {
        assert!(seen.contains(kept), "{kept} in {seen}");
    }
    for dropped in ["cookie", "x-other", "authorization", &rig.token] {
        assert!(!seen.contains(dropped), "{dropped} in {seen}");
    }
}

#[tokio::test]
async fn a_stateful_upstream_gets_its_session_id_back_and_the_reply_is_unchanged() {
    let fake = fake_upstream(SECRET);
    let rig = rig(fake.port, Duration::from_secs(5)).await;
    let auth = bearer(&rig);
    let init = call(
        &rig.addr,
        "POST",
        "/u/metrics/initialize",
        &[("Authorization", &auth)],
        "{}",
    )
    .await;
    assert!(
        init.to_ascii_lowercase().contains("mcp-session-id: s-1"),
        "{init}"
    );
    assert!(init.ends_with("{\"ok\":1}"));
    let without = call(
        &rig.addr,
        "POST",
        "/u/metrics/call",
        &[("Authorization", &auth)],
        "{}",
    )
    .await;
    assert!(
        status(&without).contains("400"),
        "an upstream 4xx passes through: {without}"
    );
    let with = call(
        &rig.addr,
        "POST",
        "/u/metrics/call",
        &[("Authorization", &auth), ("Mcp-Session-Id", "s-1")],
        "{}",
    )
    .await;
    assert!(with.ends_with("{\"result\":\"called\"}"), "{with}");
}

#[tokio::test]
async fn another_token_name_or_an_ended_task_gets_403_and_the_upstream_sees_nothing() {
    let fake = fake_upstream(SECRET);
    let rig = rig(fake.port, Duration::from_secs(5)).await;
    let auth = bearer(&rig);
    for (path, headers) in [
        (
            "/u/metrics/call",
            vec![("Authorization", "Bearer not-a-token")],
        ),
        ("/u/metrics/call", vec![]),
        ("/u/other/call", vec![("Authorization", auth.as_str())]),
        ("/elsewhere", vec![("Authorization", auth.as_str())]),
    ] {
        let reply = call(&rig.addr, "GET", path, &headers, "").await;
        assert!(status(&reply).contains("403"), "{path}: {reply}");
    }
    rig.holdings.end(&rig.task);
    let reply = call(
        &rig.addr,
        "GET",
        "/u/metrics/call",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(status(&reply).contains("403"), "{reply}");
    assert_eq!(
        fake.requests.load(Ordering::SeqCst),
        0,
        "SC-019: nothing forwarded"
    );
}

#[tokio::test]
async fn an_upstream_401_names_the_credential_and_a_redirect_is_refused() {
    let fake = fake_upstream("some-other-key");
    let rig = rig(fake.port, Duration::from_secs(5)).await;
    let auth = bearer(&rig);
    let reply = call(
        &rig.addr,
        "GET",
        "/u/metrics/call",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(status(&reply).contains("401"), "{reply}");
    assert!(reply.contains("X-Micold-Credential: metrics"), "{reply}");
    let ok = fake_upstream(SECRET);
    let rig = rig_for(&ok).await;
    let reply = call(
        &rig.addr,
        "GET",
        "/u/metrics/redirect",
        &[("Authorization", &bearer(&rig))],
        "",
    )
    .await;
    assert!(
        status(&reply).contains("502") && reply.contains("metrics"),
        "{reply}"
    );
    assert_eq!(
        ok.requests.load(Ordering::SeqCst),
        1,
        "the redirect target was never called"
    );
}

async fn rig_for(fake: &Fake) -> Rig {
    rig(fake.port, Duration::from_secs(5)).await
}

#[tokio::test]
async fn an_unreachable_upstream_is_502_naming_the_credential_and_never_the_value() {
    let unused = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = unused.local_addr().unwrap().port();
    drop(unused);
    let rig = rig(port, Duration::from_secs(5)).await;
    let reply = call(
        &rig.addr,
        "GET",
        "/u/metrics/call",
        &[("Authorization", &bearer(&rig))],
        "",
    )
    .await;
    assert!(
        status(&reply).contains("502") && reply.contains("metrics"),
        "{reply}"
    );
    assert!(!reply.contains(SECRET));
}

/// A holding whose lease ran out (the daemon lost its orchestrator) fails naming the lease, never
/// reaching the upstream; hearing from the orchestrator again renews it.
#[tokio::test]
async fn a_lapsed_lease_fails_naming_it_until_the_orchestrator_is_heard_from() {
    let fake = fake_upstream(SECRET);
    let rig = rig_leased(
        fake.port,
        Duration::from_secs(5),
        Duration::from_millis(200),
    )
    .await;
    let get = || async {
        call(
            &rig.addr,
            "GET",
            "/u/metrics/echo",
            &[("Authorization", &bearer(&rig))],
            "",
        )
        .await
    };
    assert!(status(&get().await).contains("200"));
    tokio::time::sleep(Duration::from_millis(400)).await;
    let lapsed = get().await;
    assert!(
        status(&lapsed).contains("502") && lapsed.contains("lease"),
        "{lapsed}"
    );
    assert_eq!(fake.requests.load(Ordering::SeqCst), 1, "never reached");
    rig.holdings.renew();
    assert!(status(&get().await).contains("200"));
}

#[tokio::test]
async fn a_replaced_value_is_used_at_once_and_a_revoked_one_fails_naming_the_credential() {
    let fake = fake_upstream("new-value");
    let rig = rig(fake.port, Duration::from_secs(5)).await;
    let auth = bearer(&rig);
    let old = call(
        &rig.addr,
        "GET",
        "/u/metrics/call",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(
        status(&old).contains("401"),
        "the old value is refused upstream: {old}"
    );
    rig.holdings.update(
        "metrics",
        &SecretToken::new("new-value"),
        std::slice::from_ref(&rig.task),
    );
    let new = call(
        &rig.addr,
        "GET",
        "/u/metrics/echo",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(status(&new).contains("200"), "{new}");
    rig.holdings
        .revoke("metrics", std::slice::from_ref(&rig.task));
    let gone = call(
        &rig.addr,
        "GET",
        "/u/metrics/echo",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(
        status(&gone).contains("502") && gone.contains("metrics"),
        "{gone}"
    );
    assert!(!gone.contains("new-value"));
}

#[tokio::test]
async fn a_chunked_reply_arrives_framed_and_a_silent_upstream_ends_at_the_idle_limit() {
    let fake = fake_upstream(SECRET);
    let rig = rig(fake.port, Duration::from_millis(600)).await;
    let auth = bearer(&rig);
    // Events flow for ~600 ms in total, each within the idle limit: the stream is not cut.
    let reply = call(
        &rig.addr,
        "GET",
        "/u/metrics/events",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    let lower = reply.to_ascii_lowercase();
    assert!(!lower.contains("transfer-encoding"), "{reply}");
    for i in 0..4 {
        assert!(reply.contains(&format!("data: {i}")), "{reply}");
    }
    let started = std::time::Instant::now();
    let silent = call(
        &rig.addr,
        "GET",
        "/u/metrics/silent",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(silent.ends_with("hello"), "{silent}");
    assert!(
        started.elapsed() < Duration::from_millis(2500),
        "ended at the idle limit, not the upstream's stall"
    );
}

#[tokio::test]
async fn a_body_over_the_cap_is_413_and_a_chunked_request_or_no_length_is_411() {
    let fake = fake_upstream(SECRET);
    let rig = rig(fake.port, Duration::from_secs(5)).await;
    let auth = bearer(&rig);
    let big = "x".repeat(mcp_relay::RELAY_MAX_BODY + 1);
    let reply = call(
        &rig.addr,
        "POST",
        "/u/metrics/call",
        &[("Authorization", &auth)],
        &big,
    )
    .await;
    assert!(status(&reply).contains("413"), "{}", status(&reply));
    let chunked = call(
        &rig.addr,
        "POST",
        "/u/metrics/call",
        &[("Authorization", &auth), ("Transfer-Encoding", "chunked")],
        "",
    )
    .await;
    assert!(status(&chunked).contains("411"), "{chunked}");
    let addr = rig.addr.clone();
    let raw = tokio::task::spawn_blocking(move || {
        let mut s = TcpStream::connect(addr).unwrap();
        write!(
            s,
            "POST /u/metrics/call HTTP/1.1\r\nAuthorization: {auth}\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    })
    .await
    .unwrap();
    assert!(status(&raw).contains("411"), "{raw}");
    assert_eq!(fake.requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn the_ninth_concurrent_stream_of_a_task_is_429_and_a_slot_frees_when_one_ends() {
    let fake = fake_upstream(SECRET);
    let rig = rig(fake.port, Duration::from_secs(10)).await;
    let auth = bearer(&rig);
    let mut open = Vec::new();
    for _ in 0..mcp_relay::RELAY_MAX_STREAMS {
        let (addr, auth) = (rig.addr.clone(), auth.clone());
        open.push(tokio::spawn(async move {
            call(
                &addr,
                "GET",
                "/u/metrics/silent",
                &[("Authorization", &auth)],
                "",
            )
            .await
        }));
    }
    tokio::time::sleep(Duration::from_millis(700)).await;
    let ninth = call(
        &rig.addr,
        "GET",
        "/u/metrics/echo",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(
        status(&ninth).contains("429") && ninth.contains("metrics"),
        "{ninth}"
    );
    for task in open {
        task.await.unwrap();
    }
    let after = call(
        &rig.addr,
        "GET",
        "/u/metrics/echo",
        &[("Authorization", &auth)],
        "",
    )
    .await;
    assert!(status(&after).contains("200"), "{after}");
}

#[tokio::test]
async fn no_relay_reply_and_no_holding_row_carries_the_value() {
    let fake = fake_upstream(SECRET);
    let rig = rig(fake.port, Duration::from_secs(5)).await;
    let auth = bearer(&rig);
    let mut all = String::new();
    for path in ["/u/metrics/call", "/u/metrics/redirect", "/u/other/x"] {
        all.push_str(&call(&rig.addr, "GET", path, &[("Authorization", &auth)], "").await);
    }
    all.push_str(&format!(
        "{:?}{}",
        rig.holdings.rows(),
        rig.relay.url_for(&UpstreamName::parse("metrics").unwrap())
    ));
    assert!(
        !all.contains(SECRET),
        "SC-018: the value is never in what the agent sees"
    );
}
