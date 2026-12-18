//! The orchestrator's MCP endpoint for edges (#2051, M2, FR-006).
//!
//! A control-site session reaches an edge's MCP server through the daemon's credential relay
//! (`mcp_relay`): upstream `edge-<name>-<server>` whose URL is `/v1/edge-mcp/<name>/<server>` on the
//! client API listener. That endpoint ends the session's streamable-http exchange: `initialize` is
//! answered here (with an `Mcp-Session-Id`), `tools/list` and `tools/call` cross the edge's link as
//! [`McpFrame`]s, matched to their callers by call id. A link that is down or drops fails the call
//! with `-32001 edge "<name>" is offline` at once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use micold_core::edge::frame::{FrameErrorCode, McpFrame, EDGE_OFFLINE_CODE, MAX_FRAME_JSON};
use micold_core::edge::{EdgeName, ServerName};
use micold_core::protocol::messages::DaemonMsg;
use micold_core::protocol::routing::control_payload;
use micold_core::scoped_credential::SecretToken;
use micold_core::upstream_credentials::{
    UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
};
use serde_json::{json, Value};
use tokio::io::AsyncRead;
use tokio::sync::{mpsc, oneshot};

use super::http_min::{self, Head, Reply};

/// The path prefix of the endpoint.
pub const PATH_PREFIX: &str = "/v1/edge-mcp/";

/// JSON-RPC code of a failure other than "offline".
const UPSTREAM_CODE: i64 = -32002;

/// How long the orchestrator waits for the edge's answer (the edge's own limit is shorter).
const WAIT: Duration = Duration::from_secs(75);

/// Whether `path` is an edge MCP request.
pub fn is_edge_path(path: &str) -> bool {
    path.starts_with(PATH_PREFIX)
}

type Answer = Result<String, (i64, String)>;

#[derive(Debug)]
struct Slot {
    generation: u64,
    out: mpsc::Sender<Bytes>,
    pending: HashMap<u64, oneshot::Sender<Answer>>,
}

#[derive(Debug)]
struct Grant {
    daemon: String,
    task: String,
    edge: EdgeName,
    server: ServerName,
}

/// The edge links' calls and the grants that may make them.
#[derive(Default, Debug)]
pub struct EdgeProxy {
    links: Mutex<HashMap<EdgeName, Slot>>,
    grants: Mutex<HashMap<String, Grant>>,
    sessions: Mutex<std::collections::HashSet<String>>,
    next_call: AtomicU64,
    next_generation: AtomicU64,
    base_url: Mutex<Option<String>>,
}

fn offline(edge: &EdgeName) -> (i64, String) {
    (EDGE_OFFLINE_CODE, format!("edge \"{edge}\" is offline"))
}

impl EdgeProxy {
    /// Where daemons reach this endpoint: `http://127.0.0.1:<port>` unless told otherwise.
    pub fn set_base_url(&self, url: String) {
        *self.base_url.lock().expect("proxy lock") = Some(url);
    }

    /// An edge's link is up; frames for it go to `out`. Dropping the guard (the link ended) fails
    /// every call still waiting on it.
    pub fn attach(self: &Arc<Self>, edge: EdgeName, out: mpsc::Sender<Bytes>) -> LinkCalls {
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed) + 1;
        let old = self.links.lock().expect("proxy lock").insert(
            edge.clone(),
            Slot {
                generation,
                out,
                pending: HashMap::new(),
            },
        );
        if let Some(old) = old {
            fail_all(&edge, old.pending);
        }
        LinkCalls {
            proxy: Arc::clone(self),
            edge,
            generation,
        }
    }

    /// A frame the edge sent: answers its call.
    pub fn deliver(&self, edge: &EdgeName, frame: McpFrame) {
        let (call, answer) = match frame {
            McpFrame::Response { call_id, json } => (call_id, Ok(json)),
            McpFrame::Error {
                call_id,
                code,
                message,
            } => {
                let code = match code {
                    FrameErrorCode::EdgeOffline => EDGE_OFFLINE_CODE,
                    _ => UPSTREAM_CODE,
                };
                (call_id, Err((code, message)))
            }
            McpFrame::Request { .. } | McpFrame::Cancel { .. } => return,
        };
        let waiting = self
            .links
            .lock()
            .expect("proxy lock")
            .get_mut(edge)
            .and_then(|slot| slot.pending.remove(&call));
        if let Some(waiting) = waiting {
            let _ = waiting.send(answer);
        }
    }

    /// Send `json` to `server` of `edge` and wait for the answer.
    pub async fn call(&self, edge: &EdgeName, server: ServerName, json: String) -> Answer {
        let call_id = self.next_call.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        let out = {
            let mut links = self.links.lock().expect("proxy lock");
            let slot = links.get_mut(edge).ok_or_else(|| offline(edge))?;
            slot.pending.insert(call_id, tx);
            slot.out.clone()
        };
        let abandon = Abandon {
            proxy: self,
            edge,
            call_id,
            out: &out,
            armed: true,
        };
        let frame = McpFrame::Request {
            call_id,
            server,
            json,
        }
        .bounded();
        let sent = control_payload(&DaemonMsg::EdgeMcp { frame })
            .ok()
            .is_some_and(|payload| out.try_send(Bytes::from(payload)).is_ok());
        if !sent {
            return Err(offline(edge));
        }
        let answer = tokio::time::timeout(WAIT, rx).await;
        let mut abandon = abandon;
        match answer {
            Ok(Ok(answer)) => {
                abandon.armed = false;
                answer
            }
            Ok(Err(_)) => {
                abandon.armed = false;
                Err(offline(edge))
            }
            Err(_) => Err((
                UPSTREAM_CODE,
                format!("edge \"{edge}\" did not answer in time"),
            )),
        }
    }

    /// A grant for `task` on `daemon` to call `server` of `edge`, for the task's work order.
    pub fn mint(
        &self,
        daemon: &str,
        task: &str,
        edge: &EdgeName,
        server: ServerName,
    ) -> Option<UpstreamGrant> {
        let base = self.base_url.lock().expect("proxy lock").clone()?;
        let exposed = micold_core::edge::ExposedName {
            edge: edge.clone(),
            server,
        };
        let name = UpstreamName::parse(&exposed.relay_name()).ok()?;
        let url = UpstreamUrl::parse(&format!(
            "{}{}{edge}/{server}",
            base.trim_end_matches('/'),
            PATH_PREFIX
        ))
        .ok()?;
        let bearer = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        self.grants.lock().expect("proxy lock").insert(
            bearer.clone(),
            Grant {
                daemon: daemon.to_owned(),
                task: task.to_owned(),
                edge: edge.clone(),
                server,
            },
        );
        Some(UpstreamGrant {
            credential: UpstreamCredential {
                name,
                url,
                auth: UpstreamAuth::Header {
                    name: "Authorization".to_owned(),
                    scheme: Some("Bearer".to_owned()),
                },
            },
            value: SecretToken::new(bearer),
        })
    }

    /// `task` on `daemon` is over (or is handed new grants): its grants stop working. Task ids
    /// such as `location:<dir>` repeat across daemons, so the daemon is part of the key.
    pub fn revoke_task(&self, daemon: &str, task: &str) {
        self.grants
            .lock()
            .expect("proxy lock")
            .retain(|_, grant| grant.daemon != daemon || grant.task != task);
    }

    /// How many grants are live.
    pub fn grant_count(&self) -> usize {
        self.grants.lock().expect("proxy lock").len()
    }

    /// Serve one request already peeked as an edge MCP path.
    pub async fn serve<S>(&self, stream: &mut S) -> std::io::Result<Reply>
    where
        S: AsyncRead + Unpin,
    {
        let head = match http_min::read_head(stream).await? {
            Ok(head) => head,
            Err(_) => return Ok(Reply::error(400, "malformed_request")),
        };
        if head.method == "POST" {
            let body = match http_min::read_body(stream, &head, MAX_FRAME_JSON).await? {
                Ok(body) => body,
                Err(_) => return Ok(Reply::error(413, "too_large")),
            };
            return Ok(self.handle(&head, &body).await);
        }
        Ok(self.handle(&head, &[]).await)
    }

    /// Answer one request.
    pub async fn handle(&self, head: &Head, body: &[u8]) -> Reply {
        let Some(rest) = head.path().strip_prefix(PATH_PREFIX) else {
            return Reply::error(404, "not_found");
        };
        let Some((edge, server)) = rest
            .split_once('/')
            .and_then(|(e, s)| Some((e.parse::<EdgeName>().ok()?, s.parse::<ServerName>().ok()?)))
        else {
            return Reply::error(404, "not_found");
        };
        let bearer = head
            .header("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default();
        let granted = self
            .grants
            .lock()
            .expect("proxy lock")
            .get(bearer)
            .is_some_and(|g| g.edge == edge && g.server == server);
        if !granted {
            return Reply::error(401, "unauthorized");
        }
        match head.method.as_str() {
            "DELETE" => {
                if let Some(id) = head.header("mcp-session-id") {
                    self.sessions.lock().expect("proxy lock").remove(id);
                }
                Reply::json(200, String::new())
            }
            "POST" => self.rpc(&edge, server, head, body).await,
            _ => Reply::error(405, "method_not_allowed").with("Allow: POST, DELETE"),
        }
    }

    async fn rpc(&self, edge: &EdgeName, server: ServerName, head: &Head, body: &[u8]) -> Reply {
        let Ok(request) = serde_json::from_slice::<Value>(body) else {
            return Reply::error(400, "invalid_json");
        };
        let id = request.get("id").cloned();
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let Some(id) = id else {
            // A notification (`notifications/initialized`, `notifications/cancelled`).
            return Reply::json(202, String::new());
        };
        let reply = |value: Value| Reply::json(200, value.to_string());
        let failure = |code: i64, message: String| {
            reply(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
        };
        match method {
            "initialize" => {
                let session = uuid::Uuid::new_v4().to_string();
                self.sessions
                    .lock()
                    .expect("proxy lock")
                    .insert(session.clone());
                let version = request
                    .pointer("/params/protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or("2025-03-26");
                reply(json!({"jsonrpc": "2.0", "id": id, "result": {
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": format!("micold-edge-{edge}-{server}"), "version": "1"},
                }}))
                .with(format!("Mcp-Session-Id: {session}"))
            }
            "ping" => reply(json!({"jsonrpc": "2.0", "id": id, "result": {}})),
            "tools/list" | "tools/call" => {
                if let Some(session) = head.header("mcp-session-id") {
                    if !self.sessions.lock().expect("proxy lock").contains(session) {
                        return Reply::error(404, "unknown_session");
                    }
                }
                let text = String::from_utf8_lossy(body).into_owned();
                match self.call(edge, server, text).await {
                    Ok(answer) => Reply::json(200, answer),
                    Err((code, message)) => failure(code, message),
                }
            }
            _ => failure(
                -32601,
                format!("method {method:?} is not available through an edge"),
            ),
        }
    }

    fn drop_link(&self, edge: &EdgeName, generation: u64) {
        let pending = {
            let mut links = self.links.lock().expect("proxy lock");
            match links.get(edge) {
                Some(slot) if slot.generation == generation => {
                    links.remove(edge).map(|s| s.pending)
                }
                _ => None,
            }
        };
        if let Some(pending) = pending {
            fail_all(edge, pending);
        }
    }
}

fn fail_all(edge: &EdgeName, pending: HashMap<u64, oneshot::Sender<Answer>>) {
    for (_, waiting) in pending {
        let _ = waiting.send(Err(offline(edge)));
    }
}

/// Cancels a call whose caller went away.
struct Abandon<'a> {
    proxy: &'a EdgeProxy,
    edge: &'a EdgeName,
    call_id: u64,
    out: &'a mpsc::Sender<Bytes>,
    armed: bool,
}

impl Drop for Abandon<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Some(slot) = self
            .proxy
            .links
            .lock()
            .expect("proxy lock")
            .get_mut(self.edge)
        {
            slot.pending.remove(&self.call_id);
        }
        let cancel = DaemonMsg::EdgeMcp {
            frame: McpFrame::Cancel {
                call_id: self.call_id,
            },
        };
        if let Ok(payload) = control_payload(&cancel) {
            let _ = self.out.try_send(Bytes::from(payload));
        }
    }
}

/// One live edge link's claim on the proxy; dropping it fails the calls still waiting.
pub struct LinkCalls {
    proxy: Arc<EdgeProxy>,
    edge: EdgeName,
    generation: u64,
}

impl LinkCalls {
    /// A frame from the edge.
    pub fn deliver(&self, frame: McpFrame) {
        self.proxy.deliver(&self.edge, frame);
    }

    /// The link is lost: fail what waits on it now rather than when the task unwinds.
    pub fn close(&self) {
        self.proxy.drop_link(&self.edge, self.generation);
    }
}

impl Drop for LinkCalls {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge() -> EdgeName {
        "acme".parse().unwrap()
    }

    #[tokio::test]
    async fn a_call_without_a_link_is_offline() {
        let proxy = EdgeProxy::default();
        let err = proxy
            .call(&edge(), ServerName::Grafana, "{}".into())
            .await
            .unwrap_err();
        assert_eq!(
            err,
            (EDGE_OFFLINE_CODE, "edge \"acme\" is offline".to_owned())
        );
    }

    #[tokio::test]
    async fn a_dropped_link_fails_a_waiting_call_and_a_response_answers_by_id() {
        let proxy = Arc::new(EdgeProxy::default());
        let (tx, mut rx) = mpsc::channel(8);
        let link = proxy.attach(edge(), tx);
        let p = Arc::clone(&proxy);
        let first =
            tokio::spawn(async move { p.call(&edge(), ServerName::Grafana, "a".into()).await });
        let p = Arc::clone(&proxy);
        let second =
            tokio::spawn(async move { p.call(&edge(), ServerName::Kubernetes, "b".into()).await });
        let mut sent = Vec::new();
        for _ in 0..2 {
            let bytes = rx.recv().await.unwrap();
            let text = String::from_utf8_lossy(&bytes).into_owned();
            sent.push(text);
        }
        assert!(sent.iter().all(|t| t.contains("EdgeMcp")));
        // Answer the second call only (id 2), out of order.
        link.deliver(McpFrame::Response {
            call_id: 2,
            json: "two".into(),
        });
        let answers = [first.is_finished(), second.is_finished()];
        let _ = answers;
        drop(link);
        let a = first.await.unwrap();
        let b = second.await.unwrap();
        let outcomes = [a, b];
        assert!(outcomes.iter().any(|o| o == &Ok("two".to_owned())));
        assert!(outcomes
            .iter()
            .any(|o| o == &Err((EDGE_OFFLINE_CODE, "edge \"acme\" is offline".to_owned()))));
    }

    #[test]
    fn a_grant_dies_with_its_task() {
        let proxy = EdgeProxy::default();
        proxy.set_base_url("http://127.0.0.1:1".into());
        let grant = proxy
            .mint("d1", "t1", &edge(), ServerName::Grafana)
            .unwrap();
        assert_eq!(grant.credential.name.as_str(), "edge-acme-grafana");
        proxy
            .mint("d2", "t1", &edge(), ServerName::Grafana)
            .unwrap();
        assert_eq!(proxy.grant_count(), 2);
        proxy.revoke_task("d1", "t1");
        assert_eq!(
            proxy.grant_count(),
            1,
            "the same task id on another daemon keeps its grant"
        );
        proxy.revoke_task("d2", "t1");
        assert_eq!(proxy.grant_count(), 0);
    }
}
