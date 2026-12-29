//! The tool server's loopback listener (feature 034, contracts/binding.md §1–§3).
//!
//! A stateless MCP Streamable HTTP endpoint: every request is one `POST /mcp` (or `POST /command`, the `micold` command's, #3180) carrying one JSON-RPC
//! message and a bearer credential, answered with one JSON response and closed. There is no session
//! header, no server-sent stream and no `GET`, so there is nothing to resume and nothing to leak
//! between requests (research R2).
//!
//! Order of checks per connection, each before the next is attempted: a bounded head (431), the
//! route (404), the method (405), the credential (401, identical for every cause), a bounded body
//! (413), then the JSON-RPC message. Neither the body nor the credential is ever logged (SC-006).

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::platform::mcp::command::ROUTE;
use micold_core::platform::mcp::errors::{tool_failure, tool_success};
use micold_core::platform::mcp::jsonrpc::{self, ListScope, Route};
use micold_core::sessions::session::SessionId;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

use super::credentials::Credentials;
use crate::platform::http::{self, respond, respond_json, Body, HeadRead};
use crate::platform::state::DaemonState;

/// The largest request body the endpoint reads (contracts/binding.md §3).
pub const MAX_BODY: usize = 1024 * 1024;

/// How long the daemon waits, after writing a self-targeted call's reply, for the agent to close its
/// side before it acts anyway (#1602, research R2). Keeps SC-001's 10 s with margin.
pub const DELIVERY_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// The route of MCP clients.
const PATH: &str = "/mcp";

/// The bound tool server: its address, its credentials, and where it writes binding files.
pub struct ToolServer {
    addr: SocketAddr,
    credentials: Arc<Credentials>,
    binding_dir: PathBuf,
}

impl ToolServer {
    /// Bind an ephemeral loopback port. Binding files go under `binding_dir`, created owner-only on
    /// first write.
    pub async fn bind(binding_dir: PathBuf) -> io::Result<(Self, TcpListener)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let server = Self {
            addr,
            credentials: Arc::new(Credentials::default()),
            binding_dir,
        };
        Ok((server, listener))
    }

    /// The bound address.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The URL a bound CLI is pointed at.
    pub fn url(&self) -> String {
        format!("http://{}{PATH}", self.addr)
    }

    /// `session`'s credential, issued on first use.
    pub fn credential_for(&self, session: SessionId) -> String {
        self.credentials.credential_for(session)
    }

    /// The session a presented credential names, if it is live.
    pub fn session_for(&self, credential: &str) -> Option<SessionId> {
        self.credentials.session_for(credential)
    }

    /// Whether `session` holds a credential: it was bound when it started and has not been revoked.
    pub fn is_bound(&self, session: SessionId) -> bool {
        self.credentials.is_issued(session)
    }

    /// Where `session`'s binding file lives.
    pub fn binding_file(&self, session: SessionId) -> PathBuf {
        self.binding_dir.join(binding_file_name(session))
    }

    /// Write `session`'s binding file owner-only, replacing any earlier one; returns its path.
    pub fn write_binding(&self, session: SessionId, contents: &[u8]) -> io::Result<PathBuf> {
        micold_core::platform::owner_only::write(
            &self.binding_dir,
            &binding_file_name(session),
            contents,
        )
    }

    /// Withdraw `session`'s credential and delete its binding file. Blocking file I/O: call it
    /// outside the state lock.
    pub fn revoke(&self, session: SessionId) {
        self.credentials.revoke(session);
        remove_if_present(&self.binding_file(session));
    }
}

/// The binding-file directory under the service's data directory (`<data_dir>/mcp`), falling back
/// to the system temporary directory when no data directory resolves — the rule the hook settings
/// directory follows.
pub fn default_binding_dir() -> PathBuf {
    micold_core::platform::paths::data_subdir("mcp")
        .unwrap_or_else(|| std::env::temp_dir().join("micold-daemon-mcp"))
}

fn binding_file_name(session: SessionId) -> String {
    format!("{}.json", session.0)
}

fn remove_if_present(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        if e.kind() != io::ErrorKind::NotFound {
            tracing::warn!(file = %path.display(), error = %e, "could not delete a binding file");
        }
    }
}

/// The accept loop, for the daemon's lifetime. An accept error is transient and skipped.
pub async fn serve(listener: TcpListener, state: Arc<DaemonState>) {
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _peer)) => stream,
            Err(_) => continue,
        };
        let state = Arc::clone(&state);
        tokio::spawn(async move {
            // A handler error is a peer that went away mid-request; it never propagates.
            let _ = handle_connection(stream, state).await;
        });
    }
}

/// Handle one connection: exactly one response, then close.
async fn handle_connection(mut stream: TcpStream, state: Arc<DaemonState>) -> io::Result<()> {
    let (head, rest) = match http::read_head(&mut stream).await? {
        HeadRead::Complete { head, rest } => (head, rest),
        HeadRead::TooLarge => {
            return respond(&mut stream, 431, "Request Header Fields Too Large").await
        }
        HeadRead::Malformed => return respond(&mut stream, 400, "Bad Request").await,
        HeadRead::Closed => return Ok(()),
    };

    let path = head.path.split('?').next().unwrap_or(&head.path);
    // The same calls, made by the `micold` command (#3180, contracts/command.md *Route*).
    let by_command = path == ROUTE;
    if path != PATH && !by_command {
        http::discard_body(&mut stream, rest.len(), head.content_length).await;
        return respond(&mut stream, 404, "Not Found").await;
    }
    if head.method != "POST" {
        http::discard_body(&mut stream, rest.len(), head.content_length).await;
        return respond(&mut stream, 405, "Method Not Allowed").await;
    }

    // Missing, malformed and unknown credentials are refused identically (SC-006).
    let caller = head
        .bearer
        .as_deref()
        .and_then(|bearer| state.tool_server()?.session_for(bearer));
    let Some(caller) = caller else {
        http::discard_body(&mut stream, rest.len(), head.content_length).await;
        return respond(&mut stream, 401, "Unauthorized").await;
    };

    let body = match http::read_body(&mut stream, rest, head.content_length, MAX_BODY).await? {
        Body::Complete(body) => body,
        Body::TooLarge => return respond(&mut stream, 413, "Payload Too Large").await,
    };

    let message = match jsonrpc::parse(&body) {
        Ok(message) => message,
        // Contract §1: an authorized POST is answered 200 with one JSON-RPC response, errors included.
        Err(response) => return reply(&mut stream, 200, "OK", &response).await,
    };
    // The prompt tool is the AI CLI's own; the command is never offered it.
    let scope = if by_command {
        ListScope::Terminal
    } else {
        state.prompt_scope(caller)
    };
    match jsonrpc::route(message, env!("CARGO_PKG_VERSION"), scope) {
        Route::Reply(response) => reply(&mut stream, 200, "OK", &response).await,
        Route::Accepted => respond(&mut stream, 202, "Accepted").await,
        Route::CallTool {
            id,
            name,
            arguments,
        } => {
            let called = until_answered(&mut stream, |hangup| {
                let state = Arc::clone(&state);
                async move {
                    let done = if by_command {
                        super::tools::call_by_command(state, caller, name, arguments, hangup).await
                    } else {
                        super::tools::call(state, caller, name, arguments, hangup).await
                    };
                    match done {
                        (Ok(output), deferred) => (tool_success(&output), deferred),
                        (Err(error), deferred) => (tool_failure(&error), deferred),
                    }
                }
            })
            .await;
            let (result, deferred) = called.unwrap_or_else(|| {
                (
                    tool_failure(&micold_core::platform::mcp::errors::OpError::service_error(
                        "the tool call failed unexpectedly",
                    )),
                    None,
                )
            });
            let written = reply(&mut stream, 200, "OK", &jsonrpc::result(id, result)).await;
            if let Some(deferred) = deferred {
                // The user already confirmed: it runs whether or not the reply was delivered.
                // Wait for the agent to close its side (proof it read the reply), at most
                // `DELIVERY_GRACE`, then run it on its own task (#1602, FR-003).
                // Spawned before the wait so a dropped connection task cannot lose it.
                tokio::spawn(async move {
                    let _ = tokio::time::timeout(DELIVERY_GRACE, async {
                        let _ = stream.shutdown().await;
                        peer_closed(&mut stream).await
                    })
                    .await;
                    deferred.run(&state).await
                });
            }
            written
        }
        // A structured session's permission request, held until the user decides (#942 R4).
        Route::Prompt {
            id,
            arguments,
            meta,
        } => {
            let result = until_answered(&mut stream, |hangup| {
                crate::sessions::permission::serve_prompt(state, caller, arguments, meta, hangup)
            })
            .await
            .unwrap_or_else(|| {
                crate::sessions::permission::prompt_result(&serde_json::json!({
                    "behavior": "deny",
                    "message": "The permission request failed unexpectedly.",
                }))
            });
            reply(&mut stream, 200, "OK", &jsonrpc::result(id, result)).await
        }
    }
}

/// Run one call on its own task, so a panic in it answers instead of dropping the connection with
/// no reply (`None`). If the agent hangs up first, `hangup` is cancelled: a request still waiting
/// for the user (a confirmation, a permission request) is abandoned, and a call already past that
/// point finishes. The reply is still written: a client that only half-closed (shut its sending
/// side) still reads it, and for a gone one the write just fails.
async fn until_answered<T, F, Fut>(stream: &mut TcpStream, call: F) -> Option<T>
where
    T: Send + 'static,
    F: FnOnce(CancellationToken) -> Fut,
    Fut: std::future::Future<Output = T> + Send + 'static,
{
    let hangup = CancellationToken::new();
    let mut call = tokio::spawn(call(hangup.clone()));
    let joined = tokio::select! {
        joined = &mut call => joined,
        () = peer_closed(stream) => {
            hangup.cancel();
            call.await
        }
    };
    joined.ok()
}

/// Resolves once the peer has closed the connection (or it failed). Anything the peer sends after
/// its one request is discarded: the connection answers exactly one.
async fn peer_closed(stream: &mut TcpStream) {
    let mut scratch = [0u8; 512];
    loop {
        match stream.read(&mut scratch).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

async fn reply(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    response: &serde_json::Value,
) -> io::Result<()> {
    let body = serde_json::to_vec(response).expect("JSON always serialises");
    respond_json(stream, status, reason, &body).await
}
