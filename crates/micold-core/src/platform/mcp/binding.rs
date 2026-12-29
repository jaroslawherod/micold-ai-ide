//! The per-session launch binding to the tool server (feature 034, contracts/binding.md §4–§6).
//!
//! A bound session is spawned with a few extra arguments pointing its CLI at a per-session config
//! file that names one HTTP server, `micold`, with the session's bearer credential. No user or
//! project configuration file is ever written (FR-003): the file lives under the service's own data
//! directory, and the arguments add to the user's servers rather than replacing them.
//!
//! This module is pure: it builds the arguments and the file's bytes, and checks (read-only) whether
//! the user already configured a server named `micold`. The daemon writes the file and logs.

use std::fmt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::command::COMMAND;
use super::jsonrpc::SERVER_NAME;
use crate::sessions::provider::ToolServerSupport;

/// How long the CLI waits for one tool call, in milliseconds. A destructive call can wait up to 60 s
/// for the user's answer (FR-014), so the CLI's own timeout must be longer.
pub const TOOL_TIMEOUT_MS: u64 = 120_000;

/// How long a structured session's CLI waits for one tool call (#942 R3): the prompt tool holds
/// the call until the user decides, with no deadline. Node's largest timer (about 24.8 days); a
/// larger value overflows to an immediate timeout.
pub const PROMPT_TOOL_TIMEOUT_MS: u64 = 2_147_483_647;

/// What a bound spawn adds: the arguments, appended after every other argument, and the contents of
/// the file they name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingPlan {
    pub args: Vec<String>,
    pub file_contents: String,
}

/// Why a session of an AI CLI is started unbound (FR-005). Its `Display` is the log text of
/// contracts/binding.md §5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// The CLI cannot reach an MCP server; the provider's reason.
    Unsupported(&'static str),
    /// The user already configured a server named `micold`, in this file.
    NameTaken(PathBuf),
    /// The service's tool server is not running.
    ServerUnavailable,
    /// The binding file could not be written.
    WriteFailed(String),
    /// A crash respawn of a session that was not bound when it started: it keeps what it started
    /// with (FR-004).
    UnboundAtStart,
    /// The credential relay could not bind: the session starts without entries for these upstream
    /// credentials (names, never values; #2175, FR-040).
    RelayUnavailable(Vec<String>),
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkipReason::Unsupported(reason) => f.write_str(reason),
            SkipReason::NameTaken(path) => write!(
                f,
                "a server named \"{SERVER_NAME}\" is already configured in {}",
                path.display()
            ),
            SkipReason::ServerUnavailable => f.write_str("tool server unavailable"),
            SkipReason::WriteFailed(error) => write!(f, "could not write the binding: {error}"),
            SkipReason::UnboundAtStart => f.write_str("not bound when it started"),
            SkipReason::RelayUnavailable(names) => write!(
                f,
                "the credential relay is unavailable; no access to the upstream credential(s) {}",
                names.join(", ")
            ),
        }
    }
}

/// Why the last start of a session left out some or all of its MCP servers, as the app shows it
/// (#2630, FR-010). Built from [`SkipReason`]; names upstreams and files only, never a token or a
/// credential value (FR-011). Externally tagged, as the daemon wire's postcard needs; the client
/// API names it [`ClientBindingNotice`](crate::platform::client_api::messages::ClientBindingNotice), tagged by
/// `kind`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingNotice {
    /// The tool server is turned off: only a daemon of an earlier version reports this.
    Disabled,
    /// The CLI cannot reach an MCP server; the provider's reason.
    Unsupported { reason: String },
    /// The user already configured a server named `micold`, in this file (shown, not
    /// a `PathBuf`: a non-UTF-8 path must not fail the summary's encoding).
    NameTaken { file: String },
    /// The service's tool server is not running.
    ServerUnavailable,
    /// The binding file could not be written.
    WriteFailed { error: String },
    /// A crash respawn of a session that was not bound when it started.
    UnboundAtStart,
    /// The credential relay could not bind: no entries for these upstreams (names only).
    RelayUnavailable { upstreams: Vec<String> },
}

impl From<&SkipReason> for BindingNotice {
    fn from(reason: &SkipReason) -> Self {
        match reason {
            SkipReason::Unsupported(reason) => BindingNotice::Unsupported {
                reason: (*reason).to_owned(),
            },
            SkipReason::NameTaken(file) => BindingNotice::NameTaken {
                file: file.display().to_string(),
            },
            SkipReason::ServerUnavailable => BindingNotice::ServerUnavailable,
            SkipReason::WriteFailed(error) => BindingNotice::WriteFailed {
                error: error.clone(),
            },
            SkipReason::UnboundAtStart => BindingNotice::UnboundAtStart,
            SkipReason::RelayUnavailable(names) => BindingNotice::RelayUnavailable {
                upstreams: names.clone(),
            },
        }
    }
}

/// The binding for a CLI with `support`, reaching the server at `url` with `credential`, through the
/// config file at `file`, waiting `timeout_ms` for each tool call ([`TOOL_TIMEOUT_MS`], or
/// [`PROMPT_TOOL_TIMEOUT_MS`] for a structured session). An unsupported CLI is skipped with its
/// reason.
pub fn plan(
    support: ToolServerSupport,
    url: &str,
    credential: &str,
    file: &Path,
    timeout_ms: u64,
) -> Result<BindingPlan, SkipReason> {
    let mut entry = json!({
        "type": "http",
        "url": url,
        "headers": {"Authorization": format!("Bearer {credential}")},
        "timeout": timeout_ms,
    });
    let file_arg = file.to_string_lossy().into_owned();
    let args = match support {
        ToolServerSupport::McpConfigArg => vec![
            "--mcp-config".to_string(),
            file_arg,
            "--allowedTools".to_string(),
            format!("mcp__{SERVER_NAME}"),
        ],
        ToolServerSupport::AdditionalMcpConfig => {
            entry["tools"] = json!(["*"]);
            vec![
                "--additional-mcp-config".to_string(),
                format!("@{file_arg}"),
                "--allow-tool".to_string(),
                SERVER_NAME.to_string(),
            ]
        }
        ToolServerSupport::Unsupported { reason } => return Err(SkipReason::Unsupported(reason)),
    };
    let document = json!({"mcpServers": {SERVER_NAME: entry}});
    Ok(BindingPlan {
        args,
        file_contents: serde_json::to_string_pretty(&document).expect("JSON always serialises"),
    })
}

/// `base` with the permission to run the `micold` command in the session's shell without a question
/// (#3180, contracts/command.md *Launch*).
pub fn plan_command(support: ToolServerSupport, mut base: BindingPlan) -> BindingPlan {
    match support {
        ToolServerSupport::McpConfigArg => base.args.push(format!("Bash({COMMAND}:*)")),
        ToolServerSupport::AdditionalMcpConfig => base
            .args
            .extend(["--allow-tool".to_string(), format!("shell({COMMAND}:*)")]),
        ToolServerSupport::Unsupported { .. } => {}
    }
    base
}

/// One upstream the session reaches through the relay (#2175, FR-040): the relay URL for it and the
/// per-(task, upstream) token. The binding holds only these, never the upstream's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayServer {
    /// The upstream credential's name; the server is listed as `micold-<name>`.
    pub name: String,
    /// `http://127.0.0.1:<port>/u/<name>`.
    pub url: String,
    /// The relay token the agent presents.
    pub token: String,
}

/// `base` with one `mcpServers` entry per relay server, in the same file, and the arguments that
/// let the CLI call their tools (pure; #2175, FR-040). The entry holds the relay address and the
/// relay token only.
pub fn plan_relay(
    support: ToolServerSupport,
    base: BindingPlan,
    relays: &[RelayServer],
    timeout_ms: u64,
) -> BindingPlan {
    if relays.is_empty() {
        return base;
    }
    let mut document: Value =
        serde_json::from_str(&base.file_contents).expect("a plan's file is JSON");
    let mut args = base.args;
    for relay in relays {
        let key = format!("{SERVER_NAME}-{}", relay.name);
        let mut entry = json!({
            "type": "http",
            "url": relay.url,
            "headers": {"Authorization": format!("Bearer {}", relay.token)},
            "timeout": timeout_ms,
        });
        match support {
            ToolServerSupport::AdditionalMcpConfig => {
                entry["tools"] = json!(["*"]);
                args.extend(["--allow-tool".to_string(), key.clone()]);
            }
            _ => args.push(format!("mcp__{key}")),
        }
        document["mcpServers"][&key] = entry;
    }
    BindingPlan {
        args,
        file_contents: serde_json::to_string_pretty(&document).expect("JSON always serialises"),
    }
}

/// Where the user's own MCP configuration may name servers, as the session would see it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigLocations {
    /// The user's home directory.
    pub home: Option<PathBuf>,
    /// `CLAUDE_CONFIG_DIR`, when it is set in the session's environment.
    pub claude_config_dir: Option<PathBuf>,
    /// The Copilot CLI's config directory (`COPILOT_HOME` or `~/.copilot`).
    pub copilot_config_dir: Option<PathBuf>,
    /// The Codex home (`CODEX_HOME` or `~/.codex`), whose `config.toml` records trusted projects.
    pub codex_home: Option<PathBuf>,
}

impl ConfigLocations {
    /// The `.claude.json` Claude reads: `$CLAUDE_CONFIG_DIR/.claude.json` when that is set, else
    /// `~/.claude.json`.
    pub fn claude_json(&self) -> Option<PathBuf> {
        match &self.claude_config_dir {
            Some(dir) => Some(dir.join(".claude.json")),
            None => self.home.as_ref().map(|home| home.join(".claude.json")),
        }
    }

    /// The directory of Claude's user `settings.json`: `$CLAUDE_CONFIG_DIR` when that is set, else
    /// `~/.claude`. Not the directory of [`claude_json`](Self::claude_json), which is the home
    /// directory itself when the variable is unset.
    pub fn claude_settings_dir(&self) -> Option<PathBuf> {
        match &self.claude_config_dir {
            Some(dir) => Some(dir.clone()),
            None => self.home.as_ref().map(|home| home.join(".claude")),
        }
    }
}

/// The first user configuration file that already names a server `micold` for a session of a CLI
/// with `support` working in `cwd`, or `None` (research R14). Read-only; a file that is absent,
/// unreadable or malformed names nothing.
pub fn name_taken(
    support: ToolServerSupport,
    locations: &ConfigLocations,
    cwd: &Path,
) -> Option<PathBuf> {
    match support {
        ToolServerSupport::McpConfigArg => {
            if let Some(path) = locations.claude_json() {
                if let Some(doc) = read_json(&path) {
                    let cwd_key = cwd.to_string_lossy();
                    let in_project = doc
                        .get("projects")
                        .and_then(|projects| projects.get(cwd_key.as_ref()));
                    if names_micold(&doc) || in_project.is_some_and(names_micold) {
                        return Some(path);
                    }
                }
            }
            let project_file = cwd.join(".mcp.json");
            read_json(&project_file)
                .filter(names_micold)
                .map(|_| project_file)
        }
        ToolServerSupport::AdditionalMcpConfig => {
            let path = locations
                .copilot_config_dir
                .as_ref()?
                .join("mcp-config.json");
            read_json(&path).filter(names_micold).map(|_| path)
        }
        ToolServerSupport::Unsupported { .. } => None,
    }
}

/// Whether the JSON file at `path` defines a server `micold` under `mcpServers`: a file that, placed
/// as a CLI's MCP config, would make the tool server skip binding (daemon config rule V17).
pub fn file_names_micold(path: &Path) -> bool {
    read_json(path).is_some_and(|doc| names_micold(&doc))
}

/// Whether `object.mcpServers` has a key `micold`.
fn names_micold(object: &Value) -> bool {
    object
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_some_and(|servers| servers.contains_key(SERVER_NAME))
}

pub(crate) fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod relay_tests {
    use super::*;

    fn base(support: ToolServerSupport) -> BindingPlan {
        plan(
            support,
            "http://127.0.0.1:1/mcp",
            "cred",
            Path::new("/b.json"),
            10,
        )
        .unwrap()
    }

    fn relay() -> RelayServer {
        RelayServer {
            name: "metrics".into(),
            url: "http://127.0.0.1:9/u/metrics".into(),
            token: "relay-token".into(),
        }
    }

    #[test]
    fn the_binding_lists_only_the_relay_address_and_token() {
        let plan = plan_relay(
            ToolServerSupport::McpConfigArg,
            base(ToolServerSupport::McpConfigArg),
            &[relay()],
            10,
        );
        let doc: Value = serde_json::from_str(&plan.file_contents).unwrap();
        let entry = &doc["mcpServers"]["micold-metrics"];
        assert_eq!(entry["url"], "http://127.0.0.1:9/u/metrics");
        assert_eq!(entry["headers"]["Authorization"], "Bearer relay-token");
        assert!(
            doc["mcpServers"]["micold"].is_object(),
            "the tool server stays"
        );
        assert_eq!(
            plan.args.last().map(String::as_str),
            Some("mcp__micold-metrics")
        );
    }

    #[test]
    fn copilot_gets_an_allow_tool_per_relay_and_no_relay_changes_nothing() {
        let support = ToolServerSupport::AdditionalMcpConfig;
        let plan = plan_relay(support, base(support), &[relay()], 10);
        assert!(plan
            .args
            .ends_with(&["--allow-tool".to_string(), "micold-metrics".to_string()]));
        assert_eq!(plan_relay(support, base(support), &[], 10), base(support));
    }

    /// #3180: the permission follows that of the tools, before those of relayed servers.
    #[test]
    fn the_command_is_allowed_beside_the_tools() {
        for (support, tail) in [
            (
                ToolServerSupport::McpConfigArg,
                &[
                    "--allowedTools",
                    "mcp__micold",
                    "Bash(micold:*)",
                    "mcp__micold-metrics",
                ][..],
            ),
            (
                ToolServerSupport::AdditionalMcpConfig,
                &[
                    "--allow-tool",
                    "micold",
                    "--allow-tool",
                    "shell(micold:*)",
                    "--allow-tool",
                    "micold-metrics",
                ],
            ),
        ] {
            let before = base(support);
            let plan = plan_relay(
                support,
                plan_command(support, before.clone()),
                &[relay()],
                10,
            );
            assert!(plan
                .args
                .ends_with(&tail.iter().map(|a| a.to_string()).collect::<Vec<_>>()));
            assert_eq!(
                plan_command(support, before.clone()).file_contents,
                before.file_contents
            );
        }
    }

    #[test]
    fn a_skipped_relay_names_the_credentials() {
        let text = SkipReason::RelayUnavailable(vec!["a".into(), "b".into()]).to_string();
        assert!(text.contains("a, b") && text.contains("relay"));
    }

    #[test]
    fn every_skip_reason_has_a_notice_naming_only_names_and_files() {
        use crate::platform::client_api::messages::ClientBindingNotice;
        let cases = [
            (
                SkipReason::Unsupported("Pi has no MCP support"),
                json!({"kind":"unsupported","reason":"Pi has no MCP support"}),
            ),
            (
                SkipReason::NameTaken(PathBuf::from("/home/u/.claude.json")),
                json!({"kind":"name_taken","file":"/home/u/.claude.json"}),
            ),
            (
                SkipReason::ServerUnavailable,
                json!({"kind":"server_unavailable"}),
            ),
            (
                SkipReason::WriteFailed("denied".into()),
                json!({"kind":"write_failed","error":"denied"}),
            ),
            (
                SkipReason::UnboundAtStart,
                json!({"kind":"unbound_at_start"}),
            ),
            (
                SkipReason::RelayUnavailable(vec!["github".into(), "jira".into()]),
                json!({"kind":"relay_unavailable","upstreams":["github","jira"]}),
            ),
        ];
        for (reason, wire) in cases {
            let notice = BindingNotice::from(&reason);
            let packed = postcard::to_stdvec(&notice).unwrap();
            assert_eq!(
                postcard::from_bytes::<BindingNotice>(&packed).unwrap(),
                notice
            );
            let client = ClientBindingNotice::from(&notice);
            assert_eq!(serde_json::to_value(&client).unwrap(), wire, "{reason:?}");
            let back: ClientBindingNotice = serde_json::from_value(wire).unwrap();
            assert_eq!(back, client, "round trip of {reason:?}");
        }
    }
}
