//! What the #2051 M2 edge MCP tests share: an orchestrator with the edge `acme` linked over the real
//! link, the edge's frame hook calling a fake MCP server on a real socket, and the orchestrator's
//! edge MCP endpoint served on a real port.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use micold_core::edge::{EdgeName, ServerName};
use micold_core::orchestrator::ca::CertLifetime;
use micold_core::orchestrator::resume::BacklogBound;
use micold_daemon::edge::frame_handler;
use micold_daemon::edge::upstream::{parse_servers, Upstreams};
use micold_daemon::orchestrator::edge_proxy::EdgeProxy;
use micold_daemon::orchestrator::{http_min, Detached};
use micold_daemon::orchestrator_link::dial::{self, Conns, Handshake};
use micold_daemon::orchestrator_link::renew::LinkCert;
use micold_daemon::orchestrator_link::EdgeLink;
use serde_json::{json, Value};
use tokio::task::JoinHandle;

use crate::support::{
    dial as dial_orch, edge_announcement, enroll_bound, eventually, orchestrator, Ca,
};

/// The session id the fake MCP server hands out.
pub const UPSTREAM_SESSION: &str = "up-1";

pub fn acme() -> EdgeName {
    "acme".parse().unwrap()
}

/// A fake Kubernetes MCP server: `initialize` hands out [`UPSTREAM_SESSION`], `tools/list` lists
/// `pods_list`, `tools/call` waits `arguments.sleep_ms` and answers `arguments.tag`. A `tools/*`
/// request without the session id is a 400. Returns its URL and how many `initialize` it saw.
pub fn fake_mcp() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let inits = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&inits);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let seen = Arc::clone(&seen);
            std::thread::spawn(move || answer_mcp(stream, &seen));
        }
    });
    (url, inits)
}

fn answer_mcp(mut stream: TcpStream, inits: &AtomicUsize) {
    let Some((head, body)) = read_request(&mut stream) else {
        return;
    };
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request["method"].as_str().unwrap_or_default();
    let has_session = head
        .to_ascii_lowercase()
        .contains(&format!("mcp-session-id: {UPSTREAM_SESSION}"));
    let (status, extra, reply) = match method {
        "initialize" => {
            inits.fetch_add(1, Ordering::SeqCst);
            let result = json!({"protocolVersion": "2025-03-26", "capabilities": {"tools": {}}});
            (
                "200 OK",
                format!("Mcp-Session-Id: {UPSTREAM_SESSION}\r\n"),
                json!({"jsonrpc": "2.0", "id": id, "result": result}),
            )
        }
        _ if !has_session => (
            "400 Bad Request",
            String::new(),
            json!({"error": "no session"}),
        ),
        "tools/list" => (
            "200 OK",
            String::new(),
            json!({"jsonrpc": "2.0", "id": id, "result": {"tools": [{"name": "pods_list"}]}}),
        ),
        "tools/call" => {
            let args = &request["params"]["arguments"];
            std::thread::sleep(Duration::from_millis(
                args["sleep_ms"].as_u64().unwrap_or(0),
            ));
            let text = args["tag"].as_str().unwrap_or_default();
            let result = json!({"content": [{"type": "text", "text": text}]});
            (
                "200 OK",
                String::new(),
                json!({"jsonrpc": "2.0", "id": id, "result": result}),
            )
        }
        _ => ("404 Not Found", String::new(), json!({})),
    };
    let body = reply.to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// The head and the `Content-Length` body of one request.
fn read_request(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_len = loop {
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(k) => buf.extend_from_slice(&chunk[..k]),
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_len]).into_owned();
    let length = head
        .lines()
        .find_map(|l| {
            let (name, value) = l.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while buf.len() < head_len + length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(k) => buf.extend_from_slice(&chunk[..k]),
        }
    }
    Some((head, buf[head_len..].to_vec()))
}

/// One HTTP reply: its status, its head lowercased and its body.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub head: String,
    pub body: String,
}

impl Answer {
    /// The value of header `name` (lowercase).
    pub fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|l| {
            let (n, v) = l.split_once(':')?;
            (n.trim() == name).then(|| v.trim().to_owned())
        })
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("JSON body: {self:?}"))
    }
}

/// Send one request to `addr` and read the reply to its end.
pub async fn http(
    addr: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Answer {
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\n");
    for (n, v) in headers {
        req.push_str(&format!("{n}: {v}\r\n"));
    }
    req.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    let addr = addr.to_owned();
    let raw = tokio::task::spawn_blocking(move || {
        let mut s = TcpStream::connect(&addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    })
    .await
    .unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Answer {
        status,
        head: head.to_ascii_lowercase(),
        body: body.to_owned(),
    }
}

/// A JSON-RPC request.
pub fn rpc(id: u64, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

/// The orchestrator, its edge `acme` linked and the endpoint on a real port.
pub struct EdgeRig {
    _dir: tempfile::TempDir,
    pub orch: Detached,
    pub proxy: Arc<EdgeProxy>,
    /// `127.0.0.1:<port>` of the edge MCP endpoint.
    pub addr: String,
    /// How many sessions the fake MCP server initialised.
    pub inits: Arc<AtomicUsize>,
    cert: Arc<LinkCert>,
    hook: EdgeLink,
    link: Option<JoinHandle<std::io::Result<()>>>,
}

impl EdgeRig {
    pub async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ca = Ca::new();
        let service = ca.service(dir.path(), CertLifetime::default()).await;
        let orch = orchestrator(&service);
        orch.edges().set_known(&[acme()]);
        let cert = Arc::new(enroll_bound(&service, &ca, "acme").await.unwrap());
        let (url, inits) = fake_mcp();
        let servers = parse_servers(&format!("kubernetes={url}")).unwrap();
        let hook = frame_handler(Upstreams::new(servers, Duration::from_secs(10)));
        let proxy = Arc::clone(orch.edges().proxy());
        let addr = serve_endpoint(&proxy).await;
        let mut rig = Self {
            _dir: dir,
            orch,
            proxy,
            addr,
            inits,
            cert,
            hook,
            link: None,
        };
        rig.relink().await;
        rig
    }

    /// Link the edge (again) and wait until a call crosses it.
    pub async fn relink(&mut self) {
        let framed = match dial_orch(
            &self.orch,
            &edge_announcement("acme", true),
            Some(&self.cert),
        )
        .await
        .unwrap()
        {
            Handshake::Linked(framed) => framed,
            Handshake::Refused { message, .. } => panic!("refused: {message}"),
            Handshake::HelloRefused(why) => panic!("Hello refused: {why}"),
        };
        let (cert, hook) = (Arc::clone(&self.cert), Arc::clone(&self.hook));
        self.link = Some(tokio::spawn(async move {
            let mut conns = Conns::new();
            let bound = BacklogBound::default();
            dial::steady_link(framed, None, &mut conns, bound, Some(cert), Some(&hook)).await
        }));
        let list = rpc(0, "tools/list", json!({}));
        let end = tokio::time::Instant::now() + Duration::from_secs(5);
        while self
            .proxy
            .call(&acme(), ServerName::Kubernetes, list.clone())
            .await
            .is_err()
        {
            assert!(tokio::time::Instant::now() < end, "the edge never answered");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// End the edge's side of the link, as a dropped connection does.
    pub fn drop_link(&mut self) {
        if let Some(link) = self.link.take() {
            link.abort();
        }
    }

    /// Whether the orchestrator shows `acme` online.
    pub fn online(&self) -> bool {
        self.orch
            .edges()
            .view()
            .into_iter()
            .any(|(name, state)| name == acme() && state.online)
    }

    pub async fn until_offline(&self) {
        assert!(eventually(Duration::from_secs(5), || !self.online()).await);
    }
}

/// Serve `proxy` on a loopback port, as the orchestrator's API listener does for its paths.
async fn serve_endpoint(proxy: &Arc<EdgeProxy>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    proxy.set_base_url(format!("http://{addr}"));
    let proxy = Arc::clone(proxy);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let proxy = Arc::clone(&proxy);
            tokio::spawn(async move {
                if let Ok(reply) = proxy.serve(&mut stream).await {
                    let _ = http_min::write_reply(&mut stream, &reply).await;
                }
            });
        }
    });
    addr
}
