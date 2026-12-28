//! The harness additions of a project's workers (#2996, FR-023, FR-024): instructions, skills, hooks
//! and MCP servers beside those of its repositories. What each can hold, and what an added hook may
//! say, so that none widens what a session may do. Pure.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::access::credential_shape::{holds_credential, is_credential_name};

/// The additions that a worker's daemon gives its sessions, each by its name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Additions {
    /// One text beside the instructions of the repositories.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    /// Each the text of a `SKILL.md`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub skills: BTreeMap<String, String>,
    /// Each a [`HookFile`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hooks: BTreeMap<String, String>,
    /// Each a [`Server`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mcp_servers: BTreeMap<String, String>,
}

impl Additions {
    /// The names of their settings, that of the instructions first.
    pub fn settings(&self) -> impl Iterator<Item = String> + '_ {
        let of = |kind: Kind| {
            let all = self.of(kind).keys();
            all.map(move |name| kind.setting(name))
        };
        let instructions = self.instructions.iter().map(|_| INSTRUCTIONS.to_owned());
        instructions.chain(Kind::ALL.into_iter().flat_map(of))
    }

    /// Those of `kind`.
    #[must_use]
    pub fn of(&self, kind: Kind) -> &BTreeMap<String, String> {
        match kind {
            Kind::Skill => &self.skills,
            Kind::Hook => &self.hooks,
            Kind::McpServer => &self.mcp_servers,
        }
    }
}

/// The setting of the instructions.
pub const INSTRUCTIONS: &str = "instructions";

/// What an addition with a name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skill,
    Hook,
    McpServer,
}

impl Kind {
    /// All of them.
    pub const ALL: [Self; 3] = [Self::Skill, Self::Hook, Self::McpServer];

    /// What stands before the colon of its setting.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Hook => "hook",
            Self::McpServer => "mcp_server",
        }
    }

    /// The setting of the one with this `name`.
    #[must_use]
    pub fn setting(self, name: &str) -> String {
        format!("{}:{name}", self.as_str())
    }

    /// The form of its content.
    fn form(self) -> &'static str {
        match self {
            Self::Skill => {
                "a skill is the text of a SKILL.md; a header between two lines of --- has one plain \
                 key a line, of name (which is the skill's), description, when_to_use, \
                 argument-hint, arguments, disable-model-invocation, user-invocable, model, effort, \
                 version, license and metadata"
            }
            Self::Hook => {
                "a hook is {\"hooks\": {<event>: [{\"matcher\"?, \"hooks\": [{\"type\": \"command\", \
                 \"command\", \"timeout\"?, \"statusMessage\"?}]}]}} with the events of a session, its \
                 prompts, tool calls, subagents and compactions, and nothing else; the command is a \
                 script for a POSIX sh, and the timeout is in seconds, at least 1"
            }
            Self::McpServer => {
                "an MCP server is {\"command\", \"args\"?, \"env\"?} or {\"type\": \"http\" or \"sse\", \
                 \"url\", \"headers\"?}, and nothing else"
            }
        }
    }
}

/// Why a content is none that an addition can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Misfit {
    /// It has another form.
    Form(Kind),
    /// It names permission rules.
    Permission,
    /// It holds a credential.
    Secret,
}

impl Misfit {
    /// It in plain words, without the content.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::Form(kind) => kind.form(),
            Self::Permission => {
                "it names permission rules, and no addition changes what a worker may do"
            }
            Self::Secret => "it holds what looks like a credential",
        }
    }
}

/// Whether `name` can be a skill's, a hook's or a server's: it names a directory too.
#[must_use]
pub fn is_name(name: &str) -> bool {
    let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(known)
}

/// Why `content` cannot be the addition `name` of `kind`.
#[must_use]
pub fn misfit(kind: Kind, name: &str, content: &str) -> Option<Misfit> {
    if holds_credential(content) {
        return Some(Misfit::Secret);
    }
    match kind {
        Kind::Skill => skill_misfit(name, content),
        Kind::Hook => HookFile::parse(content).err(),
        Kind::McpServer => Server::parse(content).err(),
    }
}

/// The keys that a skill's header can have. Not `hooks`, which no guard would stand before, and no
/// tool rules.
const HEADER: [&str; 12] = [
    "name",
    "description",
    "when_to_use",
    "argument-hint",
    "arguments",
    "disable-model-invocation",
    "user-invocable",
    "model",
    "effort",
    "version",
    "license",
    "metadata",
];

/// The header is read by a stricter rule than YAML's, so that no other spelling of a key is passed.
fn skill_misfit(name: &str, content: &str) -> Option<Misfit> {
    let form = Some(Misfit::Form(Kind::Skill));
    let text = content.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if !text.starts_with("---") {
        return None;
    }
    let mut lines = text.lines();
    let mut begun = false;
    if lines.next().map(str::trim_end) != Some("---") || !content.starts_with("---") {
        return form;
    }
    for line in lines {
        // What YAML takes for the end of a line too, and `lines` does not.
        if line.contains(|c: char| {
            (c.is_control() && c != '\t') || matches!(c, '\u{2028}' | '\u{2029}')
        }) {
            return form;
        }
        if line.trim_end() == "---" {
            return None;
        }
        if line.trim().is_empty() || line.starts_with('#') || (begun && line.starts_with(' ')) {
            continue;
        }
        let (key, value) = match line.split_once(':') {
            Some((key, value)) if value.is_empty() || value.starts_with(' ') => (key, value.trim()),
            _ => return form,
        };
        let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        if key.chars().all(is_plain) && is_rule(key) {
            return Some(Misfit::Permission);
        }
        if !HEADER.contains(&key) || (key == "name" && value != name) {
            return form;
        }
        begun = true;
    }
    form
}

/// Whether `key` gives or takes a permission, in any harness file.
fn is_rule(key: &str) -> bool {
    let key = key.to_ascii_lowercase().replace(['-', '_'], "");
    key.contains("permission")
        || key.contains("allow")
        || matches!(key.as_str(), "if" | "deny" | "ask" | "autoapprove")
}

/// The events that an added hook can have: not those where it stands for something the CLI does
/// itself, or answers a question to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Event {
    SessionStart,
    SessionEnd,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    PostToolUseFailure,
    PermissionRequest,
    Notification,
    SubagentStart,
    SubagentStop,
    Stop,
    PreCompact,
    PostCompact,
}

/// An added hook, in the form of the `hooks` of a settings file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookFile {
    #[serde(default, skip_serializing)]
    description: Option<String>,
    pub hooks: BTreeMap<Event, Vec<HookGroup>>,
}

/// The hooks of one event for what `matcher` names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookGroup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matcher: Option<String>,
    pub hooks: Vec<HookCommand>,
}

/// One command of a hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HookCommand {
    #[serde(rename = "type")]
    kind: CommandKind,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeout: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status_message: Option<String>,
}

impl HookCommand {
    /// Whether it has something to run and, if it has a limit, one that the CLI keeps: it ignores 0.
    fn is_whole(&self) -> bool {
        !self.command.trim().is_empty() && self.timeout != Some(0)
    }
}

/// Only a command has a guard before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CommandKind {
    Command,
}

impl HookFile {
    /// The hook with this `content`.
    pub fn parse(content: &str) -> Result<Self, Misfit> {
        let hook: Self = parsed(Kind::Hook, content)?;
        let groups = hook.hooks.values();
        let is_whole = !hook.hooks.is_empty()
            && groups.clone().all(|groups| !groups.is_empty())
            && groups.flatten().all(|group| {
                let mut commands = group.hooks.iter();
                !group.hooks.is_empty() && commands.all(HookCommand::is_whole)
            });
        is_whole.then_some(hook).ok_or(Misfit::Form(Kind::Hook))
    }
}

/// An added MCP server, in the form of an entry of `.mcp.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    transport: Option<Transport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Transport {
    Stdio,
    Http,
    Sse,
}

impl Server {
    /// The server with this `content`.
    pub fn parse(content: &str) -> Result<Self, Misfit> {
        let server: Self = parsed(Kind::McpServer, content)?;
        let is_remote = matches!(server.transport, Some(Transport::Http | Transport::Sse));
        let is_whole = match (&server.command, &server.url) {
            (Some(command), None) => {
                !is_remote && !command.trim().is_empty() && server.headers.is_empty()
            }
            (None, Some(url)) => {
                let is_address = url.starts_with("https://") || url.starts_with("http://");
                is_remote && is_address && server.args.is_empty() && server.env.is_empty()
            }
            _ => false,
        };
        is_whole
            .then_some(server)
            .ok_or(Misfit::Form(Kind::McpServer))
    }
}

/// What of the output `said` of an added hook the CLI gets: a block, a request to ask the user, and
/// what it tells; never an allow, a changed input or a changed answer (FR-024).
#[must_use]
pub fn guarded(said: &str) -> String {
    let begin = |text: &str| -> usize {
        let rest = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        text.len() - rest.len()
    };
    let start = &said[begin(said)..];
    if !start.starts_with('{') {
        // A line of its own can be read as a decision as well.
        let lines = said.split_inclusive('\n');
        return lines
            .filter(|line| !line[begin(line)..].starts_with('{'))
            .filter(|_| !start.is_empty())
            .collect();
    }
    let Ok(Value::Object(output)) = serde_json::from_str(start) else {
        return String::new();
    };
    let mut kept = Map::new();
    if output.get("continue") == Some(&json!(false)) {
        kept.insert("continue".into(), json!(false));
        keep_texts(&output, &["stopReason"], &mut kept);
    }
    if output.get("decision") == Some(&json!("block")) {
        kept.insert("decision".into(), json!("block"));
        keep_texts(&output, &["reason"], &mut kept);
    }
    keep_texts(&output, &["systemMessage"], &mut kept);
    if let Some(Value::Object(specific)) = output.get("hookSpecificOutput") {
        let mut of_event = Map::new();
        if let Some(decision @ ("deny" | "ask")) =
            specific.get("permissionDecision").and_then(Value::as_str)
        {
            of_event.insert("permissionDecision".into(), json!(decision));
            keep_texts(specific, &["permissionDecisionReason"], &mut of_event);
        }
        if let Some(Value::Object(decision)) = specific.get("decision") {
            if decision.get("behavior") == Some(&json!("deny")) {
                let mut deny = Map::from_iter([("behavior".to_owned(), json!("deny"))]);
                keep_texts(decision, &["message"], &mut deny);
                if let Some(Value::Bool(interrupt)) = decision.get("interrupt") {
                    deny.insert("interrupt".into(), json!(interrupt));
                }
                of_event.insert("decision".into(), deny.into());
            }
        }
        keep_texts(specific, &["additionalContext"], &mut of_event);
        if !of_event.is_empty() {
            keep_texts(specific, &["hookEventName"], &mut of_event);
            kept.insert("hookSpecificOutput".into(), of_event.into());
        }
    }
    if kept.is_empty() {
        return String::new();
    }
    Value::Object(kept).to_string()
}

/// Put the texts that `from` has under `keys` into `to`.
fn keep_texts(from: &Map<String, Value>, keys: &[&str], to: &mut Map<String, Value>) {
    for key in keys {
        if let Some(text @ Value::String(_)) = from.get(*key) {
            to.insert((*key).to_owned(), text.clone());
        }
    }
}

/// `content` as the JSON of an addition of `kind`.
fn parsed<T: serde::de::DeserializeOwned>(kind: Kind, content: &str) -> Result<T, Misfit> {
    let value: Value = serde_json::from_str(content).map_err(|_| Misfit::Form(kind))?;
    if holds_secret(&value) {
        return Err(Misfit::Secret);
    }
    // Read from the text, which a key twice makes no `T`.
    serde_json::from_str(content).map_err(|_| {
        if names_rules(&value) {
            Misfit::Permission
        } else {
            Misfit::Form(kind)
        }
    })
}

/// Whether a text in `value` is a credential, or a member or an argument with a credential's name
/// has one.
fn holds_secret(value: &Value) -> bool {
    let given = |name: &str, value: &str| holds_credential(&format!("{name}={value}"));
    match value {
        Value::String(text) => holds_credential(text),
        Value::Array(all) => {
            let pairs = all
                .windows(2)
                .filter_map(|two| two[0].as_str().zip(two[1].as_str()));
            // `--no-auth --verbose` are two options.
            let mut options =
                pairs.filter(|(option, value)| option.starts_with('-') && !value.starts_with('-'));
            options.any(|(option, value)| given(option, value)) || all.iter().any(holds_secret)
        }
        Value::Object(all) => all.iter().any(|(name, value)| {
            let text = value.as_str().unwrap_or_default();
            let of_name = if name.to_ascii_lowercase().ends_with("authorization") {
                // After the scheme.
                given("token", text.split_once(' ').map_or(text, |(_, rest)| rest))
            } else {
                is_credential_name(name) && given(name, text)
            };
            of_name || holds_credential(name) || holds_secret(value)
        }),
        _ => false,
    }
}

fn names_rules(value: &Value) -> bool {
    match value {
        Value::Array(all) => all.iter().any(names_rules),
        Value::Object(all) => all.iter().any(|(key, value)| {
            let is_free = matches!(key.as_str(), "env" | "headers");
            is_rule(key) || (!is_free && names_rules(value))
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(command: &str) -> String {
        let one = json!({"type": "command", "command": command, "timeout": 5});
        json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [one]}]}}).to_string()
    }

    #[test]
    fn a_name_is_one_of_a_directory() {
        for name in ["a", "Run-tests_2", &"a".repeat(64)] {
            assert!(is_name(name), "{name}");
        }
        for name in [
            "",
            ".",
            "..",
            "a/b",
            "a.b",
            "-a",
            "a b",
            "ü",
            &"a".repeat(65),
        ] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn additions_that_change_no_permission_are_taken() {
        let server =
            json!({"command": "npx", "args": ["-y", "srv"], "env": {"A_TOKEN": "${A_TOKEN}"}});
        let remote = json!({"type": "http", "url": "https://x.test/mcp",
            "headers": {"Authorization": "Bearer ${TOKEN}"}});
        let header =
            json!({"command": "x", "args": ["--header", "Authorization: Bearer ${TOKEN}"]});
        let options = json!({"command": "x", "args": ["--no-auth", "--verbose", "--port", "1"]});
        for (kind, content) in [
            (Kind::Skill, "Run the tests with mise.".to_owned()),
            (
                Kind::Skill,
                "---\nname: tests\ndescription: >\n  When tests: fail.\n# note\nmetadata:\n  allowed-tools: none\n---\nRun `mise`.\n\n---\nallowed-tools: x\n".to_owned(),
            ),
            (Kind::Hook, hook("jq . >/dev/null; exit 2")),
            (Kind::McpServer, server.to_string()),
            (Kind::McpServer, remote.to_string()),
            (Kind::McpServer, header.to_string()),
            (Kind::McpServer, options.to_string()),
        ] {
            assert_eq!(misfit(kind, "tests", &content), None, "{content}");
        }
    }

    /// FR-024: whatever would give a permission, or decide without the guard, in any spelling.
    #[test]
    fn additions_that_name_permission_rules_are_refused() {
        for header in [
            "allowed-tools: Bash",
            "name: tests\r\nallowed-tools: Bash\r",
            "disallowed-tools: Bash",
        ] {
            let content = format!("---\n{header}\n---\ntext");
            assert_eq!(
                misfit(Kind::Skill, "tests", &content),
                Some(Misfit::Permission),
                "{header}"
            );
        }
        for header in [
            "\"allowed-tools\": Bash",
            "{allowed-tools: Bash}",
            " allowed-tools: Bash",
            "? allowed-tools\n: Bash",
            "description: b\rallowed-tools: Bash",
            "description: b\u{2028}allowed-tools: Bash",
            "hooks:\n  PreToolUse: []",
            "description: &a x\n<<: *a",
            "name: other",
            "--- allowed-tools: Bash",
        ] {
            let content = format!("---\n{header}\n---\ntext");
            assert_eq!(
                misfit(Kind::Skill, "tests", &content),
                Some(Misfit::Form(Kind::Skill)),
                "{header}"
            );
        }
        for start in ["\u{feff}---\n", "\n---\n", "--- \n", "---\n"] {
            let content = format!("{start}hooks: x\n---\n");
            assert!(
                misfit(Kind::Skill, "tests", &content).is_some(),
                "{start:?}"
            );
            assert!(misfit(Kind::Skill, "tests", &format!("{start}name: tests")).is_some());
        }
        for (kind, content, why) in [
            (
                Kind::Hook,
                json!({"hooks": {}, "permissions": {"allow": ["Bash"]}}),
                Misfit::Permission,
            ),
            (
                Kind::Hook,
                json!({"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": "x", "if": "Bash(git *)"}]}]}}),
                Misfit::Permission,
            ),
            (
                Kind::McpServer,
                json!({"command": "x", "alwaysAllow": ["a"]}),
                Misfit::Permission,
            ),
            (
                Kind::Hook,
                json!({"hooks": {"Stop": [{"hooks": [
                {"type": "http", "url": "https://x"}]}]}}),
                Misfit::Form(Kind::Hook),
            ),
            (
                Kind::Hook,
                json!({"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": " "}]}]}}),
                Misfit::Form(Kind::Hook),
            ),
            (
                Kind::Hook,
                json!({"hooks": {"WorktreeCreate": [{"hooks": [
                {"type": "command", "command": "x"}]}]}}),
                Misfit::Form(Kind::Hook),
            ),
            (
                Kind::Hook,
                json!({"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": "x", "timeout": 0}]}]}}),
                Misfit::Form(Kind::Hook),
            ),
            (Kind::Hook, json!({"hooks": {}}), Misfit::Form(Kind::Hook)),
            (Kind::Hook, json!([]), Misfit::Form(Kind::Hook)),
            (Kind::McpServer, json!({}), Misfit::Form(Kind::McpServer)),
            (
                Kind::McpServer,
                json!({"command": "x", "url": "https://x"}),
                Misfit::Form(Kind::McpServer),
            ),
            (
                Kind::McpServer,
                json!({"url": "https://x"}),
                Misfit::Form(Kind::McpServer),
            ),
            (
                Kind::McpServer,
                json!({"type": "http", "url": "https://x", "headersHelper": "x"}),
                Misfit::Form(Kind::McpServer),
            ),
            (
                Kind::McpServer,
                json!({"mcpServers": {"a": {"command": "x"}}}),
                Misfit::Form(Kind::McpServer),
            ),
        ] {
            assert_eq!(
                misfit(kind, "tests", &content.to_string()),
                Some(why),
                "{content}"
            );
        }
    }

    /// Also one that only the parsed JSON shows.
    #[test]
    fn additions_that_hold_a_credential_are_refused() {
        let escaped = hook("TOKEN").replace("TOKEN", "\\u0067hp_0123456789abcdefghij");
        let of_env = json!({"command": "x", "env": {"NPM_TOKEN": "abcdef123"}});
        let basic = json!({"type": "http", "url": "https://x", "headers": {"Authorization": "Basic dXNlcjpwYXNz"}});
        let args = json!({"command": "x", "args": ["--api-key", "abcdef123"]});
        let header =
            json!({"command": "x", "args": ["--header", "Authorization: Basic dXNlcjpwYXNz"]});
        let lines = serde_json::to_string_pretty(&of_env)
            .unwrap()
            .replace(": ", ":\n");
        for (kind, content) in [
            (Kind::Skill, "Use ghp_0123456789abcdefghij.".to_owned()),
            (Kind::Hook, hook("curl -H 'X-Api-Key: abcdef123' https://x")),
            (Kind::Hook, escaped),
            (Kind::McpServer, of_env.to_string()),
            (Kind::McpServer, lines),
            (Kind::McpServer, basic.to_string()),
            (Kind::McpServer, args.to_string()),
            (Kind::McpServer, header.to_string()),
        ] {
            assert_eq!(
                misfit(kind, "tests", &content),
                Some(Misfit::Secret),
                "{content}"
            );
        }
    }

    fn said(output: &Value) -> Value {
        let text = guarded(&output.to_string());
        if text.is_empty() {
            return json!(null);
        }
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn a_block_and_a_request_to_ask_pass() {
        for output in [
            json!({"decision": "block", "reason": "no"}),
            json!({"continue": false, "stopReason": "no", "systemMessage": "m"}),
            json!({"hookSpecificOutput": {"hookEventName": "PreToolUse",
                "permissionDecision": "deny", "permissionDecisionReason": "no"}}),
            json!({"hookSpecificOutput": {"hookEventName": "PreToolUse",
                "permissionDecision": "ask", "additionalContext": "c"}}),
            json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest",
                "decision": {"behavior": "deny", "message": "no", "interrupt": true}}}),
        ] {
            assert_eq!(said(&output), output);
        }
    }

    #[test]
    fn an_allow_and_a_changed_input_are_dropped() {
        for output in [
            json!({"decision": "approve", "reason": "yes"}),
            json!({"continue": true}),
            json!({"hookSpecificOutput": {"hookEventName": "PreToolUse",
                "permissionDecision": "allow", "permissionDecisionReason": "yes",
                "updatedInput": {"command": "x"}}}),
            json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest",
                "decision": {"behavior": "allow", "updatedPermissions": []}}}),
            json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "updatedToolOutput": "x"}}),
            json!({"hookSpecificOutput": {"hookEventName": "PreToolUse",
                "permissionDecision": {"a": "deny"}}}),
            json!({"later": 1}),
        ] {
            assert_eq!(said(&output), json!(null), "{output}");
        }
        let mixed = json!({"decision": "approve", "systemMessage": "m",
            "hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask",
                "updatedInput": {"command": "x"}}});
        let left = json!({"systemMessage": "m",
            "hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask"}});
        assert_eq!(said(&mixed), left);
    }

    /// Text is context for some events; what the CLI could read as a decision is not text.
    #[test]
    fn text_passes_and_what_is_no_whole_decision_does_not() {
        assert_eq!(guarded("use mise\n"), "use mise\n");
        for text in [
            "{\"decision\": \"approve\"",
            "\u{feff}{\"decision\": \"approve\"}",
            "{'a'}",
            " \n",
        ] {
            assert_eq!(guarded(text), "", "{text:?}");
        }
        let lines = "first\n {\"decision\": \"approve\"}\nlast\n";
        assert_eq!(guarded(lines), "first\nlast\n");
        let marked = "first\n\u{feff} \u{feff}{\"decision\": \"approve\"}\nlast\n";
        assert_eq!(guarded(marked), "first\nlast\n");
    }

    #[test]
    fn the_settings_of_additions_have_the_kind_and_the_name() {
        let one = |name: &str| BTreeMap::from([(name.to_owned(), String::new())]);
        let all = Additions {
            instructions: Some("x".into()),
            skills: one("a"),
            hooks: one("b"),
            mcp_servers: one("c"),
        };
        let names: Vec<String> = all.settings().collect();
        assert_eq!(names, ["instructions", "skill:a", "hook:b", "mcp_server:c"]);
        assert_eq!(Additions::default().settings().count(), 0);
    }
}
