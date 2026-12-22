//! The micold tool server of a real session on a kind stack, shared by the `tokens` and `coordinator`
//! suites: the daemon container's commands, the MCP binding files its AI CLIs were given, and the
//! `tools/call` client that reads a session's address and token from one.

use std::time::Duration;

use serde_json::{json, Value};

use crate::cluster::{http_post_within, Cluster};

/// The container of the first sidecar daemon (`ci/tokens.yaml`).
pub const DAEMON: &str = "daemon-0";

/// Runs `script` in the first daemon's container and returns its standard output.
pub fn in_daemon(cluster: &Cluster, script: &str) -> String {
    in_container(cluster, DAEMON, script)
}

/// Runs `script` in the daemon container `container` and returns its standard output.
pub fn in_container(cluster: &Cluster, container: &str, script: &str) -> String {
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let out = cluster
        .exec(&pod, container, &["sh", "-c", script])
        .expect("kubectl exec into the daemon");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The processes started with an MCP binding file (the AI CLIs), as `sh` for a `for` loop over
/// `/proc`: `$p` is one of them.
pub const EACH_SESSION_CLI: &str = "for p in /proc/[0-9]*; do \
    if tr '\\0' '\\n' <$p/cmdline 2>/dev/null | grep -qx -e '--mcp-config'; then ";

/// The binding file paths the AI CLIs in the first daemon's container were given.
pub fn binding_files(cluster: &Cluster) -> Vec<String> {
    binding_files_in(cluster, DAEMON)
}

/// The binding file paths the AI CLIs in the daemon container `container` were given.
pub fn binding_files_in(cluster: &Cluster, container: &str) -> Vec<String> {
    let script = format!(
        "{EACH_SESSION_CLI}tr '\\0' '\\n' <$p/cmdline | grep -x -A1 -e '--mcp-config' | tail -n1; fi; done"
    );
    let mut files: Vec<String> = in_container(cluster, container, &script)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/'))
        .map(str::to_owned)
        .collect();
    files.sort();
    files.dedup();
    files
}

/// What a session's binding file says about one MCP server: its loopback port, path and token.
pub struct Entry {
    pub port: u16,
    pub path: String,
    pub token: String,
}

/// The entry of the server listed as `key` (`micold` is the daemon's own tool server).
pub fn server_entry(binding: &str, key: &str) -> Entry {
    let name = key;
    let document: Value = serde_json::from_str(binding)
        .unwrap_or_else(|e| panic!("the binding file is JSON: {e}: {binding}"));
    let server = &document["mcpServers"][key];
    let url = server["url"]
        .as_str()
        .unwrap_or_else(|| panic!("the binding lists no server for {name}: {document}"));
    let rest = url
        .strip_prefix("http://127.0.0.1:")
        .unwrap_or_else(|| panic!("the relay address is loopback: {url}"));
    let (port, path) = rest.split_once('/').expect("a path after the port");
    let token = server["headers"]["Authorization"]
        .as_str()
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or_else(|| panic!("a relay token for {name}: {server}"));
    Entry {
        port: port.parse().expect("a port"),
        path: format!("/{path}"),
        token: token.to_owned(),
    }
}

/// The JSON-RPC body of an HTTP reply: plain JSON, or the `data:` line of an event stream.
fn rpc_body(body: &str) -> Value {
    let text = body
        .lines()
        .find_map(|l| l.strip_prefix("data:"))
        .unwrap_or(body)
        .trim();
    serde_json::from_str(text).unwrap_or_else(|e| panic!("a JSON-RPC reply: {e}: {body}"))
}

pub struct Tools {
    pub addr: std::net::SocketAddr,
    pub path: String,
    pub token: String,
}

impl Tools {
    /// `tools/call` `tool` with `arguments`; the result's structured content, which must not be an
    /// error.
    pub fn call(&self, tool: &str, arguments: Value) -> Value {
        let result = self.result(tool, arguments);
        assert_eq!(result["isError"], json!(false), "{tool} failed: {result}");
        result["structuredContent"].clone()
    }

    /// `tools/call` `tool` with `arguments`; the whole result, an error or not.
    pub fn result(&self, tool: &str, arguments: Value) -> Value {
        let body = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":tool,"arguments":arguments}})
        .to_string();
        let bearer = format!("Bearer {}", self.token);
        let headers = [
            ("Accept", "application/json, text/event-stream"),
            ("Authorization", bearer.as_str()),
        ];
        let reply = http_post_within(
            self.addr,
            &self.path,
            &headers,
            &body,
            Duration::from_secs(90),
        )
        .expect("the tool server");
        assert_eq!(reply.status, 200, "{tool}: {reply:?}");
        rpc_body(&reply.body)["result"].clone()
    }
}
