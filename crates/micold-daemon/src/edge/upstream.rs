//! The edge's HTTP clients for the pod's MCP servers (#2051, M2, FR-006).
//!
//! One client per server, to `127.0.0.1` only. Each holds one initialised streamable-http session
//! (`Mcp-Session-Id`); it initialises on first use and again when the server forgot the session or
//! was restarted. A reply is JSON or a server-sent event stream; either way the JSON-RPC response
//! whose id matches the request is what returns.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use micold_core::edge::frame::{FrameErrorCode, MAX_FRAME_JSON};
use micold_core::edge::ServerName;
use serde_json::{json, Value};

/// `mcp.callTimeoutSeconds` unless the chart sets another.
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(60);

/// Why a call to a server failed.
pub type Failure = (FrameErrorCode, String);

/// The pod's MCP servers and their sessions.
pub struct Upstreams {
    servers: BTreeMap<ServerName, String>,
    timeout: Duration,
    sessions: Mutex<BTreeMap<ServerName, String>>,
    /// The next request id sent upstream: every control-site session shares one upstream session
    /// per server, and their own ids (each numbering from 0 or 1) must not meet in it.
    next_id: AtomicU64,
}

/// Parse `grafana=http://127.0.0.1:8081/mcp,kubernetes=...` (the chart's `MICOLD_EDGE_UPSTREAMS`).
pub fn parse_servers(text: &str) -> Result<BTreeMap<ServerName, String>, String> {
    let mut servers = BTreeMap::new();
    for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let (name, url) = entry
            .split_once('=')
            .ok_or_else(|| format!("{entry:?} is not name=url"))?;
        let name: ServerName = name.parse().map_err(|e| format!("{e}"))?;
        if !url.starts_with("http://127.0.0.1:") && !url.starts_with("http://localhost:") {
            return Err(format!("{name}: {url:?} is not a loopback http URL"));
        }
        servers.insert(name, url.to_owned());
    }
    Ok(servers)
}

impl Upstreams {
    /// Clients for `servers`, each call limited to `timeout`.
    pub fn new(servers: BTreeMap<ServerName, String>, timeout: Duration) -> Arc<Self> {
        Arc::new(Self {
            servers,
            timeout,
            sessions: Mutex::default(),
            next_id: AtomicU64::new(1),
        })
    }

    /// Send the JSON-RPC request `json` to `server` and return its JSON-RPC response.
    pub async fn call(
        self: &Arc<Self>,
        server: ServerName,
        json: String,
    ) -> Result<String, Failure> {
        let this = Arc::clone(self);
        tokio::task::spawn_blocking(move || this.call_blocking(server, &json))
            .await
            .map_err(|e| (FrameErrorCode::Upstream, e.to_string()))?
    }

    fn call_blocking(&self, server: ServerName, json: &str) -> Result<String, Failure> {
        let url = self.servers.get(&server).ok_or_else(|| {
            (
                FrameErrorCode::Upstream,
                format!("this edge does not run the {server} MCP server"),
            )
        })?;
        let (json, original) = self.own_id(json);
        let json = json.as_str();
        let id = serde_json::from_str::<Value>(json)
            .ok()
            .and_then(|v| v.get("id").cloned());
        // One deadline for the whole call, initialisation and a retry included, so the edge
        // answers within `callTimeoutSeconds` and before the orchestrator gives up.
        let deadline = Instant::now() + self.timeout;
        for attempt in 0..2 {
            let session = self.session(server, url, deadline)?;
            match self.post(url, Some(&session), json, id.as_ref(), deadline) {
                Ok((200..=299, _, body)) => return Ok(restore_id(&body, original.as_ref())),
                // The server forgot the session (a restart): initialise again, once.
                Ok((404 | 400, _, _)) if attempt == 0 => {
                    self.sessions.lock().expect("sessions lock").remove(&server);
                }
                Ok((status, _, _)) => {
                    return Err((
                        FrameErrorCode::Upstream,
                        format!("the {server} MCP server answered {status}"),
                    ))
                }
                // Not sent again: the server may have run the call already, and a tool that writes
                // would run twice. The next call initialises a fresh session.
                Err(e) => {
                    self.sessions.lock().expect("sessions lock").remove(&server);
                    return Err((
                        FrameErrorCode::Upstream,
                        format!("the {server} MCP server: {e}"),
                    ));
                }
            }
        }
        Err((
            FrameErrorCode::Upstream,
            format!("the {server} MCP server did not answer"),
        ))
    }

    /// `json` with its request id replaced by one unique on this edge, and the caller's id
    /// (none for a notification or unparsable JSON, which go out unchanged).
    fn own_id(&self, json: &str) -> (String, Option<Value>) {
        let Ok(mut value) = serde_json::from_str::<Value>(json) else {
            return (json.to_owned(), None);
        };
        let Some(slot) = value.get_mut("id") else {
            return (json.to_owned(), None);
        };
        let ours = json!(format!(
            "edge-{}",
            self.next_id.fetch_add(1, Ordering::Relaxed)
        ));
        let original = std::mem::replace(slot, ours);
        (value.to_string(), Some(original))
    }

    /// The server's session id, initialising one when there is none.
    fn session(&self, server: ServerName, url: &str, deadline: Instant) -> Result<String, Failure> {
        if let Some(id) = self.sessions.lock().expect("sessions lock").get(&server) {
            return Ok(id.clone());
        }
        let init = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": {"name": "micold-edge", "version": "1"},
        }})
        .to_string();
        let fail = |e: String| {
            (
                FrameErrorCode::Upstream,
                format!("the {server} MCP server: {e}"),
            )
        };
        let (status, session, _) = self
            .post(url, None, &init, Some(&json!(0)), deadline)
            .map_err(&fail)?;
        if !(200..=299).contains(&status) {
            return Err(fail(format!("initialize answered {status}")));
        }
        let session = session.unwrap_or_default();
        let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string();
        self.post(url, Some(&session), &note, None, deadline)
            .map_err(&fail)?;
        self.sessions
            .lock()
            .expect("sessions lock")
            .insert(server, session.clone());
        Ok(session)
    }

    /// POST `body` before `deadline`; the status, the session id header and the JSON-RPC
    /// response matching `id`.
    fn post(
        &self,
        url: &str,
        session: Option<&str>,
        body: &str,
        id: Option<&Value>,
        deadline: Instant,
    ) -> Result<(u16, Option<String>, String), String> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("no answer within {}s", self.timeout.as_secs()));
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(left))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        let mut request = ureq::http::Request::builder()
            .method("POST")
            .uri(url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(session) = session.filter(|s| !s.is_empty()) {
            request = request.header("Mcp-Session-Id", session);
        }
        let response = agent
            .run(request.body(body.to_owned()).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let session = response
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let sse = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|t| t.starts_with("text/event-stream"));
        let mut text = String::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_FRAME_JSON as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        Ok((
            status,
            session,
            if sse { pick_event(&text, id) } else { text },
        ))
    }
}

/// The JSON-RPC response `body` with the caller's request id `original` put back.
fn restore_id(body: &str, original: Option<&Value>) -> String {
    let Some(original) = original else {
        return body.to_owned();
    };
    match serde_json::from_str::<Value>(body) {
        Ok(mut value) if value.get("id").is_some() => {
            value["id"] = original.clone();
            value.to_string()
        }
        _ => body.to_owned(),
    }
}

/// The `data:` payload of the event stream `text` whose JSON-RPC id is `id` (the last one with
/// any data when `id` is none or nothing matches).
pub fn pick_event(text: &str, id: Option<&Value>) -> String {
    // Events end at a blank line, whichever line ending the server uses.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut last = String::new();
    for event in text.split("\n\n") {
        let data: Vec<&str> = event
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .map(str::trim_start)
            .collect();
        if data.is_empty() {
            continue;
        }
        let data = data.join("\n");
        let matches = serde_json::from_str::<Value>(&data)
            .ok()
            .is_some_and(|v| id.is_some_and(|id| v.get("id") == Some(id)));
        if matches {
            return data;
        }
        last = data;
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chart_list_parses_and_refuses_a_non_loopback_url() {
        let servers =
            parse_servers("grafana=http://127.0.0.1:1/mcp,kubernetes=http://127.0.0.1:2/mcp")
                .unwrap();
        assert_eq!(servers.len(), 2);
        assert!(parse_servers("grafana=http://example.com/mcp").is_err());
        assert!(parse_servers("nope=http://127.0.0.1:1/mcp").is_err());
        assert!(parse_servers("grafana").is_err());
        assert!(parse_servers("").unwrap().is_empty());
    }

    #[test]
    fn an_event_stream_yields_the_response_with_the_matching_id() {
        let text = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/x\"}\n\n\
                    event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{}}\n\n";
        assert!(pick_event(text, Some(&json!(7))).contains("\"id\":7"));
        assert!(pick_event(text, None).contains("\"id\":7"));
    }

    #[test]
    fn a_crlf_event_stream_is_split_into_its_events() {
        let text = "data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/x\"}\r\n\r\n\
                    data: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{}}\r\n\r\n";
        let picked = pick_event(text, Some(&json!(7)));
        assert_eq!(picked, "{\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{}}");
    }

    #[test]
    fn two_callers_with_the_same_request_id_get_distinct_upstream_ids_and_their_own_back() {
        let ups = Upstreams::new(BTreeMap::new(), Duration::from_secs(1));
        let a = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{}}"#;
        let (sent_a, original_a) = ups.own_id(a);
        let (sent_b, original_b) = ups.own_id(a);
        let id = |s: &str| serde_json::from_str::<Value>(s).unwrap()["id"].clone();
        assert_ne!(id(&sent_a), id(&sent_b));
        assert_eq!(original_a, Some(json!(1)));
        assert_eq!(original_b, Some(json!(1)));
        let answer = json!({"jsonrpc": "2.0", "id": id(&sent_b), "result": {}}).to_string();
        let back = restore_id(&answer, original_b.as_ref());
        assert_eq!(id(&back), json!(1));
    }

    #[test]
    fn a_notification_keeps_no_id() {
        let ups = Upstreams::new(BTreeMap::new(), Duration::from_secs(1));
        let note = r#"{"jsonrpc":"2.0","method":"notifications/cancelled"}"#;
        let (sent, original) = ups.own_id(note);
        assert_eq!(original, None);
        assert!(serde_json::from_str::<Value>(&sent)
            .unwrap()
            .get("id")
            .is_none());
    }
}
