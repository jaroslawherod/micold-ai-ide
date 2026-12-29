//! The micold tool server of a real session on a kind stack, shared by the `tokens` and `coordinator`
//! suites: the daemon container's commands, the MCP binding files its AI CLIs were given, and the
//! `tools/call` client that reads a session's address and token from one.

use std::time::Duration;

use serde_json::{json, Value};

use crate::fleet::cluster::{http_post_within, Cluster};
use crate::fleet::daemons::{self, DAEMONS};

/// Runs `script` on the first daemon and returns its standard output.
pub fn in_daemon(cluster: &Cluster, script: &str) -> String {
    on_daemon(cluster, DAEMONS[0], script)
}

/// Runs `script` where `daemon` runs and returns its standard output.
pub fn on_daemon(cluster: &Cluster, daemon: &str, script: &str) -> String {
    let out = daemons::exec(cluster, daemon, &["sh", "-c", script])
        .expect("kubectl exec into the daemon");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The processes started with an MCP binding file (the AI CLIs), as `sh` for a `for` loop over
/// `/proc`: `$p` is one of them. The wrapper above each (`session-exec`) has its CLI's arguments
/// too and is left out. A process that ended since the list was made is no error: `2>` comes before `<`,
/// so that the shell's own message about the missing file goes there too.
pub const EACH_SESSION_CLI: &str = "for p in /proc/[0-9]*; do \
    if tr '\\0' '\\n' 2>/dev/null <$p/cmdline | grep -qx -e '--mcp-config' && \
    ! tr '\\0' '\\n' 2>/dev/null <$p/cmdline | grep -qx -e session-exec; then ";

/// The binding file paths the AI CLIs of the first daemon were given.
pub fn binding_files(cluster: &Cluster) -> Vec<String> {
    binding_files_in(cluster, DAEMONS[0])
}

/// The binding file paths the AI CLIs of `daemon` were given.
pub fn binding_files_in(cluster: &Cluster, daemon: &str) -> Vec<String> {
    let script = format!(
        "{EACH_SESSION_CLI}tr '\\0' '\\n' <$p/cmdline | grep -x -A1 -e '--mcp-config' | tail -n1; fi; done"
    );
    let mut files: Vec<String> = on_daemon(cluster, daemon, &script)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/'))
        .map(str::to_owned)
        .collect();
    files.sort();
    files.dedup();
    files
}

/// Leaves the conversation an AI CLI would have recorded, once its daemon has recorded the session as
/// running: a real CLI writes none before its first prompt is answered, and a session with no
/// conversation is not resumed (`tests/tokens/resume.rs`). The CLI's arguments name its id.
const RECORD_CONVERSATION: &str = r#"
for p in /proc/[0-9]*; do
  args=$(tr '\0' '\n' <$p/cmdline 2>/dev/null)
  printf '%s\n' "$args" | grep -qxF -- "$BINDING" || continue
  id=$(printf '%s\n' "$args" | grep -x -A1 -e '--session-id' | tail -n1)
  key=$(readlink $p/cwd | sed 's/[^A-Za-z0-9]/-/g')
  grep -l '"was_running": *true' "$DATA"/sessions/*.json 2>/dev/null | xargs grep -l "$id" >/dev/null || exit
  dir="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/projects/$key"
  mkdir -p "$dir"
  printf '%s\n' '{"type":"user","message":{"role":"user","content":"hello"}}' >"$dir/$id.jsonl"
  echo "$id"
  exit
done
"#;

/// Records a conversation of the session on `daemon` that was given the binding file `binding`, so
/// that a restarted daemon resumes it: its id, or `None` while the daemon has not recorded the
/// session as running.
pub fn record_conversation(cluster: &Cluster, daemon: &str, binding: &str) -> Option<String> {
    let data = daemons::data_dir(daemon);
    let script = format!("BINDING='{binding}'; DATA={data}\n{RECORD_CONVERSATION}");
    let id = on_daemon(cluster, daemon, &script).trim().to_owned();
    (!id.is_empty()).then_some(id)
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
        let (status, body) = self.ask(tool, arguments).expect("the tool server");
        assert_eq!(status, 200, "{tool}: {body}");
        rpc_body(&body)["result"].clone()
    }

    /// [`Self::result`], or `None` when the server does not answer the session, which may have ended.
    pub fn try_result(&self, tool: &str, arguments: Value) -> Option<Value> {
        let (status, body) = self.ask(tool, arguments).ok()?;
        (status == 200).then(|| rpc_body(&body)["result"].clone())
    }

    /// The status and body of the server's reply.
    fn ask(&self, tool: &str, arguments: Value) -> std::io::Result<(u16, String)> {
        let body = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":tool,"arguments":arguments}})
        .to_string();
        let bearer = format!("Bearer {}", self.token);
        let headers = [
            ("Accept", "application/json, text/event-stream"),
            ("Authorization", bearer.as_str()),
        ];
        http_post_within(
            self.addr,
            &self.path,
            &headers,
            &body,
            Duration::from_secs(90),
        )
        .map(|reply| (reply.status, reply.body))
    }
}

/// How many events of the `read_inbox` reply `inbox` are of `kind`.
pub fn events_of_type(inbox: &Value, kind: &str) -> usize {
    inbox["events"]
        .as_array()
        .map_or(0, |all| all.iter().filter(|e| e["type"] == kind).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The error of a redirect goes where the errors go at that moment, and a caller may have sent them to the output.
    #[test]
    fn a_process_that_ends_during_the_look_says_nothing() {
        let gone = EACH_SESSION_CLI.replace("/proc/[0-9]*", "/nonexistent/1");
        assert_ne!(gone, EACH_SESSION_CLI);
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("{gone}echo $p; fi; done 2>&1")])
            .output()
            .expect("sh");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    }

    /// #3200: the request id of a `worker_back` names the absence that it ends.
    #[test]
    fn a_worker_that_is_back_does_not_count_as_one_that_was_unreachable() {
        let inbox = json!({"events": [{
            "type": "worker_back",
            "request_id": "worker_unreachable:unit:7:back",
        }]});
        assert_eq!(events_of_type(&inbox, "worker_unreachable"), 0);
        assert_eq!(events_of_type(&inbox, "worker_back"), 1);
    }
}
