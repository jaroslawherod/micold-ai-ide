//! One context (the conversation, or one subagent) as a list of blocks, each with its owner
//! (contracts/analysis.md §2), fitted to the reported figures of each request (§3).

use super::estimate::{estimate, is_code};
use super::labels::Labels;
use super::split::split;
use super::transcript::{content, notified_call, Call, Request};
use super::{Kinds, LaunchNote, Owner, PartKind, Source, Step, StepBlock, StepKind, Thing};
use crate::coordination::briefing::RUNTIME_TEXTS;
use crate::sessions::secret_mask::SecretMask;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What the analysis needs beside the launch note, from the daemon; held in memory only.
#[derive(Clone, Default)]
pub struct Setup {
    pub home: String,
    /// The flow's step files of the repository: step and text.
    pub flow_steps: Vec<(String, String)>,
    pub mask: SecretMask,
}

/// A block that a tool gave back.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub call: String,
    pub tool: String,
    pub input: Value,
    /// Of the result's text.
    pub hash: [u8; 32],
    pub failed: bool,
    /// The return of a subagent.
    pub is_return: bool,
}

/// One text of the context.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub owner: Owner,
    /// The fitted size; the estimate until the block's request is fitted.
    pub tokens: u64,
    pub step: StepBlock,
    /// Stays at a compaction.
    pub startup: bool,
    /// New in the request fitted last.
    pub added: bool,
    pub output: Option<ToolResult>,
    identity: Option<String>,
    uuids: Vec<String>,
}

/// One request's fitting.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    /// `T(i)`.
    pub context: u64,
    /// The sum is the request's figures.
    pub sources: Vec<(Owner, Kinds)>,
    /// Of a context's first request: its blocks but the messages.
    pub startup: Vec<(Owner, u64)>,
    pub step: Step,
}

impl Fitted {
    /// The reported growth.
    pub fn room(&self) -> i64 {
        self.step.room
    }
}

/// The order in which a request after a boundary sends its blocks.
const TOOLS: u8 = 0;
const SYSTEM: u8 = 1;
const STARTUP: u8 = 2;
const MESSAGE: u8 = 3;

fn conversation(part: PartKind, name: &str) -> Owner {
    let thing = if name.is_empty() {
        Thing::Other
    } else {
        Thing::Tool
    };
    Owner::new(Source::Conversation, part, thing, name)
}

fn own_instructions() -> Owner {
    Owner::new(
        Source::ClaudeCode,
        PartKind::OwnInstructions,
        Thing::Other,
        "",
    )
}

fn not_explained() -> Owner {
    Owner::new(Source::ClaudeCode, PartKind::NotExplained, Thing::Other, "")
}

fn sha(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

fn text_step(kind: StepKind, text: &str) -> StepBlock {
    StepBlock {
        kind,
        bytes: text.len() as u64,
        code: is_code(text),
        tokens: None,
    }
}

fn block(owner: Owner, step: StepBlock) -> Block {
    Block {
        owner,
        tokens: estimate(&step),
        step,
        startup: false,
        added: false,
        output: None,
        identity: None,
        uuids: Vec::new(),
    }
}

/// The text of a `content` that is a string or an array of text blocks.
fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|i| i.as_str().or_else(|| i["text"].as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The bytes of `text` that are fixed texts of Micold's.
fn runtime_bytes(text: &str) -> usize {
    let mut covered = vec![false; text.len()];
    for fixed in RUNTIME_TEXTS {
        for (at, found) in text.match_indices(fixed) {
            covered[at..at + found.len()].fill(true);
        }
    }
    for noun in [" message", " messages"] {
        let tail = format!("{noun}, call `read_inbox`");
        for (at, _) in text.match_indices(&tail) {
            let digits = text[..at]
                .bytes()
                .rev()
                .take_while(u8::is_ascii_digit)
                .count();
            if digits > 0 {
                covered[at - digits..at + tail.len()].fill(true);
            }
        }
    }
    covered.iter().filter(|c| **c).count()
}

/// Whether a user text is made of Micold's fixed texts alone.
pub fn is_runtime_text(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && runtime_bytes(text) == text.len()
}

/// One context.
#[derive(Clone, Default)]
pub struct Context {
    index: u32,
    /// Set for a subagent.
    agent_type: Option<String>,
    setup: Setup,
    note: LaunchNote,
    /// The repository, from the first record that names its directory.
    root: String,
    /// Fitted blocks, in the order sent.
    blocks: Vec<Block>,
    /// Blocks since the open request began.
    new: Vec<Block>,
    /// The blocks of the request that began and is not fitted.
    open: Option<Vec<Block>>,
    begun: usize,
    /// A compaction since the last fitted request.
    compacted: bool,
    open_boundary: bool,
    identities: HashMap<String, [u8; 32]>,
    calls: HashMap<String, (String, Value)>,
    /// Instruction files, by path.
    files: HashMap<String, Owner>,
}

impl Context {
    /// The conversation (`index` 0, no agent type) or one subagent.
    pub fn new(index: u32, agent_type: Option<String>, setup: Setup) -> Self {
        Self {
            index,
            agent_type,
            setup,
            ..Self::default()
        }
    }

    /// Takes a launch note: names and sizes for both, the prompt pieces for the conversation only.
    pub fn launch(&mut self, note: &LaunchNote) {
        self.note = note.clone();
        if self.agent_type.is_some() {
            return;
        }
        let mut kept = BTreeSet::new();
        for (i, piece) in note.pieces.iter().enumerate() {
            let identity = format!("piece:{i}:{:?}", piece.owner);
            let step = StepBlock {
                kind: StepKind::Text,
                bytes: piece.bytes,
                code: piece.code,
                tokens: None,
            };
            let hash = sha(&format!("{} {}", piece.bytes, piece.code));
            self.startup(&identity, hash, block(piece.owner.clone(), step), SYSTEM);
            kept.insert(identity);
        }
        let gone: Vec<String> = self
            .identities
            .keys()
            .filter(|k| k.starts_with("piece:") && !kept.contains(*k))
            .cloned()
            .collect();
        for identity in gone {
            self.remove(&identity);
            self.identities.remove(&identity);
        }
    }

    /// The new blocks that no request has sent yet.
    pub fn pending(&self) -> &[Block] {
        &self.new
    }

    /// All fitted blocks, in the order sent.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The calls of an answer, for the owners of their results.
    pub fn calls(&mut self, calls: &[Call]) {
        for call in calls {
            self.calls
                .insert(call.id.clone(), (call.name.clone(), call.input.clone()));
        }
    }

    pub(crate) fn labels(&self) -> Labels<'_> {
        Labels {
            mask: &self.setup.mask,
            root: &self.root,
            home: &self.setup.home,
        }
    }

    fn remove(&mut self, identity: &str) {
        let keep = |b: &Block| b.identity.as_deref() != Some(identity);
        self.blocks.retain(keep);
        self.new.retain(keep);
        if let Some(open) = &mut self.open {
            open.retain(keep);
        }
    }

    /// A startup text: the same again is nothing, another replaces the block.
    fn startup(&mut self, identity: &str, hash: [u8; 32], mut block: Block, rank: u8) {
        match self.identities.insert(identity.to_owned(), hash) {
            Some(known) if known == hash => return,
            Some(_) => self.remove(identity),
            None => {}
        }
        block.startup = true;
        block.identity = Some(identity.to_owned());
        block.uuids = vec![rank.to_string()];
        self.new.push(block);
    }

    fn text(&mut self, identity: &str, owner: Owner, text: &str) {
        let block = block(owner, text_step(StepKind::Text, text));
        self.startup(identity, sha(text), block, STARTUP);
    }

    /// A tool of the launch note or of the CLI.
    pub(crate) fn tool_owner(&self, name: &str) -> Owner {
        let labels = self.labels();
        let Some((server, tool)) = name
            .strip_prefix("mcp__")
            .and_then(|rest| rest.split_once("__"))
        else {
            let name = labels.name(name);
            return Owner::new(Source::ClaudeCode, PartKind::Tool, Thing::Tool, name);
        };
        let source = match self.note.servers.get(server) {
            _ if server == "micold" => Source::Micold,
            Some(source) => *source,
            None if server.starts_with("micold-") => Source::Harness,
            None => Source::ClaudeCode,
        };
        let server = labels.name(server);
        match source {
            Source::Micold => Owner::new(source, PartKind::Tool, Thing::Tool, labels.name(tool)),
            Source::Harness => Owner::new(source, PartKind::McpServer, Thing::Server, server),
            _ => Owner::new(
                Source::ClaudeCode,
                PartKind::UserConfiguration,
                Thing::Server,
                server,
            ),
        }
    }

    /// A skill or an agent.
    pub(crate) fn named(&self, thing: Thing, name: &str) -> Owner {
        let (part, found) = if thing == Thing::Agent {
            (PartKind::Agent, self.note.agents.get(name))
        } else {
            (PartKind::Skill, self.note.skills.get(name))
        };
        let source = match found {
            _ if name.starts_with("micold-flow:") => Some(Source::Micold),
            _ if name.starts_with("project-additions:") => Some(Source::Harness),
            found => found.copied(),
        };
        let name = self.labels().name(name);
        let (source, part) = match source {
            Some(Source::Micold) => (Source::Micold, PartKind::FlowInstructions),
            Some(Source::Harness) => (Source::Harness, part),
            Some(_) => (Source::ClaudeCode, PartKind::UserConfiguration),
            None => (Source::ClaudeCode, PartKind::OwnInstructions),
        };
        Owner::new(source, part, thing, name)
    }

    fn under_root<'a>(&self, path: &'a str) -> Option<&'a str> {
        let root = self.root.trim_end_matches('/');
        (!root.is_empty())
            .then(|| path.strip_prefix(root))
            .flatten()?
            .strip_prefix('/')
    }

    /// The owner of a file that the agent reads, if it is one's.
    fn file_owner(&self, path: &str) -> Option<Owner> {
        if let Some(owner) = self.files.get(path) {
            return Some(owner.clone());
        }
        if let Some((_, rest)) = path.split_once("/.claude/skills/") {
            return Some(self.named(Thing::Skill, rest.split('/').next()?));
        }
        let relative = self.under_root(path)?;
        let inside = relative.strip_prefix(".micold/")?;
        let step = inside
            .strip_prefix("flow/")
            .and_then(|rest| rest.strip_suffix("/instructions.md"));
        Some(match step {
            Some(step) => self.flow_step(Source::Harness, step),
            None => Owner::new(
                Source::Harness,
                PartKind::Instructions,
                Thing::File,
                self.labels().path(path),
            ),
        })
    }

    fn flow_step(&self, source: Source, step: &str) -> Owner {
        let name = self.labels().name(step);
        Owner::new(source, PartKind::FlowStep, Thing::Step, name)
    }

    /// A `user` or `attachment` record.
    pub fn record(&mut self, record: &Value) {
        if self.root.is_empty() {
            if let Some(cwd) = record["cwd"].as_str() {
                self.root = cwd.to_owned();
            }
        }
        if record["type"] == "attachment" {
            self.attachment(record);
        } else {
            self.user(record);
        }
    }

    fn message(&mut self, owner: Owner, step: StepBlock, record: &Value) {
        let mut block = block(owner, step);
        block.uuids = record["uuid"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .collect();
        self.new.push(block);
    }

    /// Text the user's record holds: what is Micold's apart from the rest.
    fn said(&mut self, text: &str, record: &Value, output: Option<ToolResult>) {
        if text.is_empty() {
            return;
        }
        let runtime = runtime_bytes(text);
        let rest = text.len() - runtime;
        let micold = Owner::new(Source::Micold, PartKind::RuntimeMessages, Thing::Other, "");
        if rest == 0 {
            self.message(micold, text_step(StepKind::Message, text), record);
        } else {
            let code = is_code(text);
            let step = |kind, bytes: usize| StepBlock {
                kind,
                bytes: bytes as u64,
                code,
                tokens: None,
            };
            if runtime > 0 {
                self.message(micold, step(StepKind::Text, runtime), record);
            }
            let owner = conversation(PartKind::Messages, "");
            self.message(owner, step(StepKind::Message, rest), record);
        }
        if let (Some(output), Some(last)) = (output, self.new.last_mut()) {
            last.output = Some(output);
        }
    }

    fn user(&mut self, record: &Value) {
        let Some(content) = content(record) else {
            return;
        };
        let meta = record["isMeta"] == true;
        if record["isCompactSummary"] == true {
            let owner = conversation(PartKind::Messages, "");
            let step = text_step(StepKind::Message, &text_of(content));
            return self.message(owner, step, record);
        }
        if meta {
            let skill = record["sourceToolUseID"]
                .as_str()
                .and_then(|id| self.calls.get(id))
                .filter(|(name, _)| name == "Skill")
                .and_then(|(_, input)| input["skill"].as_str());
            let owner = skill.map_or_else(own_instructions, |s| self.named(Thing::Skill, s));
            let step = text_step(StepKind::Message, &text_of(content));
            return self.message(owner, step, record);
        }
        if let Some(text) = content.as_str() {
            let output = notified_call(record).map(|call| ToolResult {
                call: call.to_owned(),
                tool: "Agent".to_owned(),
                input: self
                    .calls
                    .get(call)
                    .map_or(Value::Null, |(_, input)| input.clone()),
                hash: sha(text),
                failed: false,
                is_return: true,
            });
            return self.said(text, record, output);
        }
        let mut said = String::new();
        for item in content.as_array().into_iter().flatten() {
            match item["type"].as_str() {
                Some("tool_result") => self.tool_result(item, record),
                Some("image") => {
                    let owner = conversation(PartKind::Messages, "");
                    let step = StepBlock {
                        kind: StepKind::Image,
                        bytes: 0,
                        code: false,
                        tokens: None,
                    };
                    self.message(owner, step, record);
                }
                _ => said.push_str(item["text"].as_str().unwrap_or_default()),
            }
        }
        self.said(&said, record, None);
    }

    fn tool_result(&mut self, item: &Value, record: &Value) {
        let call = item["tool_use_id"].as_str().unwrap_or_default();
        let (tool, input) = self.calls.get(call).cloned().unwrap_or_default();
        let content = &item["content"];
        let items = content.as_array().map_or(&[][..], Vec::as_slice);
        for reference in items.iter().filter(|i| i["type"] == "tool_reference") {
            let name = reference["tool_name"].as_str().unwrap_or_default();
            let size = self.note.tools.iter().find(|t| t.name == name);
            let step = StepBlock {
                kind: StepKind::Reference,
                bytes: size.map_or(0, |t| t.bytes),
                code: size.is_some(),
                tokens: None,
            };
            self.message(self.tool_owner(name), step, record);
        }
        let output = |text: &str| ToolResult {
            call: call.to_owned(),
            tool: tool.clone(),
            input: input.clone(),
            hash: sha(text),
            failed: item["is_error"] == true,
            is_return: tool == "Agent" && record["toolUseResult"]["isAsync"] != true,
        };
        for _ in items.iter().filter(|i| i["type"] == "image") {
            let step = StepBlock {
                kind: StepKind::Image,
                bytes: 0,
                code: false,
                tokens: None,
            };
            let owner = conversation(PartKind::ToolOutputs, &self.labels().name(&tool));
            self.message(owner, step, record);
            if let Some(last) = self.new.last_mut() {
                last.output = Some(output(""));
            }
        }
        let text = text_of(content);
        if text.is_empty() && !items.is_empty() {
            return;
        }
        for (owner, step) in self.result_parts(&tool, &input, &text) {
            self.message(owner, step, record);
            if let Some(last) = self.new.last_mut() {
                last.output = Some(output(&text));
            }
        }
    }

    /// Whose a tool's text is: the file's, the flow's, or the conversation's.
    fn result_parts(&self, tool: &str, input: &Value, text: &str) -> Vec<(Owner, StepBlock)> {
        let whole = |owner| vec![(owner, text_step(StepKind::Result, text))];
        if tool == "Read" {
            if let Some(owner) = input["file_path"].as_str().and_then(|p| self.file_owner(p)) {
                return whole(owner);
            }
        }
        let flow = tool == "Bash"
            && input["command"]
                .as_str()
                .is_some_and(|c| c.contains("micold-flow"));
        if !flow {
            let name = self.labels().name(tool);
            return whole(conversation(PartKind::ToolOutputs, &name));
        }
        let code = is_code(text);
        let mut left = text.len() as u64;
        let mut parts = Vec::new();
        let mut add = |owner, bytes| {
            let kind = if parts.is_empty() {
                StepKind::Result
            } else {
                StepKind::Text
            };
            let step = StepBlock {
                kind,
                bytes,
                code,
                tokens: None,
            };
            parts.push((owner, step));
        };
        for (step, instructions) in &self.setup.flow_steps {
            let instructions = instructions.trim();
            let bytes = (instructions.len() as u64).min(left);
            if !instructions.is_empty() && text.contains(instructions) {
                left -= bytes;
                add(self.flow_step(Source::Harness, step), bytes);
            }
        }
        if left > 0 {
            let owner = Owner::new(Source::Micold, PartKind::FlowStep, Thing::Step, "");
            add(owner, left);
        }
        parts
    }

    fn attachment(&mut self, record: &Value) {
        let attachment = &record["attachment"];
        let kind = attachment["type"].as_str().unwrap_or_default();
        let rendered = text_of(&record["rendered"]);
        let strings = |key: &str| -> Vec<String> {
            attachment[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        };
        match kind {
            "prompt_snapshot" => self.snapshot(attachment),
            "instructions" => {
                for file in attachment["files"].as_array().into_iter().flatten() {
                    self.instructions(file);
                }
            }
            "skill_listing" => {
                let mut skills: Vec<(String, String)> = Vec::new();
                for line in attachment["content"].as_str().unwrap_or_default().lines() {
                    match (line.strip_prefix("- "), skills.last_mut()) {
                        (Some(item), _) => {
                            let name = item.split_once(": ").map_or(item, |(name, _)| name);
                            skills.push((name.to_owned(), line.to_owned()));
                        }
                        (None, Some((_, text))) => {
                            text.push('\n');
                            text.push_str(line);
                        }
                        (None, None) => {}
                    }
                }
                for (name, text) in skills {
                    let owner = self.named(Thing::Skill, &name);
                    self.text(&format!("skill:{name}"), owner, &text);
                }
            }
            "agent_listing_delta" => {
                for (name, line) in strings("addedTypes").iter().zip(strings("addedLines")) {
                    let owner = self.named(Thing::Agent, name);
                    self.text(&format!("agent:{name}"), owner, &line);
                }
            }
            "deferred_tools_delta" => {
                for (name, line) in strings("addedNames").iter().zip(strings("addedLines")) {
                    let owner = self.tool_owner(name);
                    self.text(&format!("deferred:{name}"), owner, &line);
                }
            }
            "environment" | "model" | "session_context" | "date" | "remote_session_change" => {
                let text = if rendered.is_empty() {
                    attachment.to_string()
                } else {
                    rendered
                };
                self.text(kind, own_instructions(), &text);
            }
            "invoked_skills" => {
                for skill in attachment["skills"].as_array().into_iter().flatten() {
                    let owner =
                        self.named(Thing::Skill, skill["name"].as_str().unwrap_or_default());
                    let text = skill["content"].as_str().unwrap_or_default();
                    self.message(owner, text_step(StepKind::Text, text), record);
                }
            }
            _ => {
                let text = [&rendered, &text_of(&attachment["content"])]
                    .into_iter()
                    .find(|t| !t.is_empty())
                    .cloned()
                    .unwrap_or_else(|| attachment["text"].as_str().unwrap_or_default().to_owned());
                if text.is_empty() {
                    return;
                }
                let owner = if kind.starts_with("hook_") {
                    let name = attachment["hookName"].as_str().unwrap_or_default();
                    let source = self.note.hooks.get(name).copied();
                    Owner::new(
                        source.unwrap_or(Source::Harness),
                        PartKind::Hook,
                        Thing::Hook,
                        self.labels().name(name),
                    )
                } else {
                    own_instructions()
                };
                self.message(owner, text_step(StepKind::Text, &text), record);
            }
        }
    }

    fn instructions(&mut self, file: &Value) {
        let path = file["path"].as_str().unwrap_or_default();
        let text = file["content"].as_str().unwrap_or_default();
        let name = self.labels().path(path);
        let owner = if file["type"] == "User" || self.under_root(path).is_none() {
            let part = PartKind::UserConfiguration;
            Owner::new(Source::ClaudeCode, part, Thing::File, name)
        } else {
            Owner::new(Source::Harness, PartKind::Instructions, Thing::File, name)
        };
        self.files.insert(path.to_owned(), owner.clone());
        self.text(&format!("instructions:{path}"), owner, text);
    }

    fn snapshot(&mut self, attachment: &Value) {
        let system: String = attachment["systemPrompt"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !system.is_empty() {
            let pieces = match self.agent_type {
                Some(_) => 0,
                None => self.note.pieces.iter().map(|p| p.bytes).sum(),
            };
            let owner = match &self.agent_type {
                Some(agent) if self.note.agents.contains_key(agent) => {
                    self.named(Thing::Agent, agent)
                }
                _ => own_instructions(),
            };
            let left = (system.len() as u64).saturating_sub(pieces);
            let step = StepBlock {
                kind: StepKind::Text,
                bytes: left,
                code: is_code(&system),
                tokens: None,
            };
            self.startup("system", sha(&left.to_string()), block(owner, step), SYSTEM);
        }
        for tool in attachment["tools"].as_array().into_iter().flatten() {
            let name = tool["name"].as_str().unwrap_or_default();
            let identity = format!("tool:{name}");
            // The first tools come behind the first answer, though its request sent them.
            let first = self.begun == 1 && self.open.is_some();
            if !self.identities.contains_key(&identity) && self.begun > 0 && !first {
                continue;
            }
            let text = tool.to_string();
            let owner = self.tool_owner(name);
            let block = block(owner, text_step(StepKind::Text, &text));
            let before = self.new.len();
            self.startup(&identity, sha(&text), block, TOOLS);
            if first && self.new.len() > before {
                if let (Some(block), Some(open)) = (self.new.pop(), self.open.as_mut()) {
                    open.push(block);
                }
            }
        }
    }

    /// A request began: what came before it is its new blocks.
    pub fn begin(&mut self) {
        self.begun += 1;
        self.open_boundary = self.begun == 1 || std::mem::take(&mut self.compacted);
        self.open = Some(std::mem::take(&mut self.new));
    }

    /// Whether a request began and is not fitted.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The history was compacted; the open request has to be fitted before.
    pub fn compact(&mut self, preserved: &[String]) {
        let keep = |b: &Block| b.startup || b.uuids.iter().any(|u| preserved.contains(u));
        self.blocks.retain(keep);
        self.new.retain(keep);
        self.compacted = true;
    }

    /// Fits the open request, which is complete, to its figures. `None` when none is open.
    pub fn fit(&mut self, request: &Request) -> Option<Fitted> {
        let mut new = self.open.take()?;
        self.calls(&request.calls);
        let boundary = self.open_boundary;
        if boundary {
            // Startup blocks hold their rank in place of record ids.
            new.sort_by_key(|b| match (&b.identity, b.uuids.first()) {
                (Some(_), Some(rank)) => rank.parse().unwrap_or(MESSAGE),
                _ => MESSAGE,
            });
        }
        let usage = request.usage;
        let total = usage.input + usage.write_5m + usage.write_1h + usage.read;
        let kept: u64 = self.blocks.iter().map(|b| b.tokens).sum();
        let room = total as i64 - kept as i64;
        let estimates: Vec<u64> = new.iter().map(|b| b.tokens).collect();
        let sum: u64 = estimates.iter().sum();
        let step = Step {
            context: self.index,
            boundary,
            room,
            blocks: new.iter().map(|b| b.step).collect(),
        };
        for block in &mut self.blocks {
            block.added = false;
        }
        for block in &mut new {
            block.added = true;
        }
        let mut unexplained = 0;
        if room > 0 {
            let room = room as u64;
            let fits = sum >= room || (!boundary && room <= 2 * sum);
            if fits && sum > 0 {
                for (block, share) in new.iter_mut().zip(split(room, &estimates)) {
                    block.tokens = share;
                }
            } else {
                unexplained = room - sum;
            }
        }
        self.blocks.append(&mut new);
        if unexplained > 0 {
            let step = StepBlock {
                kind: StepKind::Text,
                bytes: 0,
                code: false,
                tokens: None,
            };
            let mut rest = block(not_explained(), step);
            rest.tokens = unexplained;
            rest.startup = self.begun == 1;
            rest.added = true;
            self.blocks.push(rest);
        }
        if room <= 0 {
            self.take_off((kept + sum).saturating_sub(total));
        }
        let sources = self.sources(usage);
        let startup = if self.begun == 1 {
            self.startup_of_first()
        } else {
            Vec::new()
        };
        let mut answer = block(
            conversation(PartKind::Answers, ""),
            StepBlock {
                kind: StepKind::Answer,
                bytes: 0,
                code: false,
                tokens: Some(usage.output),
            },
        );
        answer.uuids = request.uuids.clone();
        self.new.insert(0, answer);
        Some(Fitted {
            context: total,
            sources,
            startup,
            step,
        })
    }

    /// Takes `surplus` off: first from what is not explained, then from messages, then from
    /// startup blocks, in proportion to size.
    fn take_off(&mut self, mut surplus: u64) {
        let group = |b: &Block| {
            if b.owner.part == PartKind::NotExplained {
                0
            } else if !b.startup {
                1
            } else {
                2
            }
        };
        for wanted in 0..3 {
            let sizes: Vec<u64> = self
                .blocks
                .iter()
                .map(|b| if group(b) == wanted { b.tokens } else { 0 })
                .collect();
            let take = surplus.min(sizes.iter().sum());
            if take == 0 {
                continue;
            }
            for (block, share) in self.blocks.iter_mut().zip(split(take, &sizes)) {
                block.tokens -= share;
            }
            surplus -= take;
        }
    }

    /// The kinds of each block, in the order sent: what the cache holds is a prefix.
    fn sources(&self, usage: Kinds) -> Vec<(Owner, Kinds)> {
        let mut left = [usage.read, usage.write_1h, usage.write_5m, usage.input];
        let mut sources: BTreeMap<Owner, Kinds> = BTreeMap::new();
        for block in &self.blocks {
            let mut tokens = block.tokens;
            let mut taken = [0; 4];
            for (taken, left) in taken.iter_mut().zip(&mut left) {
                *taken = tokens.min(*left);
                *left -= *taken;
                tokens -= *taken;
            }
            if block.tokens > 0 {
                let kinds = sources.entry(block.owner.clone()).or_default();
                kinds.read += taken[0];
                kinds.write_1h += taken[1];
                kinds.write_5m += taken[2];
                kinds.input += taken[3];
            }
        }
        if usage.output > 0 {
            sources
                .entry(conversation(PartKind::Answers, ""))
                .or_default()
                .output += usage.output;
        }
        sources.into_iter().collect()
    }

    fn startup_of_first(&self) -> Vec<(Owner, u64)> {
        let mut startup: BTreeMap<Owner, u64> = BTreeMap::new();
        for block in &self.blocks {
            if block.owner.part != PartKind::Messages && block.tokens > 0 {
                *startup.entry(block.owner.clone()).or_default() += block.tokens;
            }
        }
        startup.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::token_use::{Piece, ToolSize};
    use serde_json::json;

    fn owner(source: Source, part: PartKind, thing: Thing, name: &str) -> Owner {
        Owner::new(source, part, thing, name)
    }

    fn note() -> LaunchNote {
        let map = |pairs: &[(&str, Source)]| {
            pairs
                .iter()
                .map(|(n, s)| ((*n).to_owned(), *s))
                .collect::<BTreeMap<_, _>>()
        };
        LaunchNote {
            pieces: vec![Piece {
                owner: owner(Source::Micold, PartKind::RolePrompt, Thing::Other, ""),
                bytes: 4520,
                code: false,
            }],
            tools: vec![ToolSize {
                name: "mcp__other__search".into(),
                bytes: 212,
            }],
            servers: map(&[("gh", Source::Harness), ("mine", Source::ClaudeCode)]),
            skills: map(&[("deploy", Source::Harness), ("notes", Source::ClaudeCode)]),
            agents: map(&[("reviewer", Source::Harness)]),
            hooks: map(&[("Stop", Source::Micold)]),
            ..LaunchNote::default()
        }
    }

    fn context(agent: Option<&str>) -> Context {
        let setup = Setup {
            home: "/home/u".into(),
            flow_steps: vec![("plan".into(), "  Write the plan.\n".into())],
            ..Setup::default()
        };
        let mut c = Context::new(0, agent.map(str::to_owned), setup);
        c.launch(&note());
        c
    }

    fn attach(c: &mut Context, attachment: Value) {
        c.record(&json!({"type": "attachment", "cwd": "/repo", "attachment": attachment}));
    }

    fn user(c: &mut Context, content: Value) {
        c.record(&json!({"type": "user", "cwd": "/repo", "message": {"content": content}}));
    }

    fn call(c: &mut Context, id: &str, name: &str, input: Value) {
        c.calls(&[Call {
            id: id.into(),
            name: name.into(),
            input,
        }]);
    }

    /// The blocks added by `add`, as (owner, bytes).
    fn added(c: &mut Context, add: impl FnOnce(&mut Context)) -> Vec<(Owner, u64)> {
        let before = c.pending().len();
        add(c);
        c.pending()[before..]
            .iter()
            .map(|b| (b.owner.clone(), b.step.bytes))
            .collect()
    }

    fn owners(c: &mut Context, add: impl FnOnce(&mut Context)) -> Vec<Owner> {
        added(c, add).into_iter().map(|(o, _)| o).collect()
    }

    fn result(c: &mut Context, id: &str, content: Value) -> Vec<Owner> {
        owners(c, |c| {
            user(
                c,
                json!([{"type": "tool_result", "tool_use_id": id, "content": content}]),
            );
        })
    }

    #[test]
    fn launch_pieces_are_the_conversations_and_not_a_subagents() {
        let c = context(None);
        assert_eq!(c.pending()[0].owner.part, PartKind::RolePrompt);
        assert!(context(Some("x")).pending().is_empty());
    }

    #[test]
    fn a_system_prompt_is_claude_codes_beside_the_pieces_and_a_subagents_is_its_agents() {
        let snapshot =
            |bytes: usize| json!({"type": "prompt_snapshot", "systemPrompt": ["x".repeat(bytes)]});
        let mut c = context(None);
        let own = added(&mut c, |c| attach(c, snapshot(5000)));
        assert_eq!(own, vec![(own_instructions(), 480)]);
        // Less than the pieces: nothing below 0.
        let mut c = context(None);
        assert_eq!(added(&mut c, |c| attach(c, snapshot(10)))[0].1, 0);
        // The subagent example of §3.
        let mut c = context(Some("general-purpose"));
        attach(&mut c, snapshot(3155));
        assert_eq!(c.pending()[0].tokens, 1397);
        assert_eq!(c.pending()[0].owner, own_instructions());
        let mut c = context(Some("reviewer"));
        let agent = owner(Source::Harness, PartKind::Agent, Thing::Agent, "reviewer");
        assert_eq!(owners(&mut c, |c| attach(c, snapshot(30))), vec![agent]);
    }

    #[test]
    fn tools_and_deferred_names_are_their_servers() {
        let tool = |name: &str| json!({"name": name, "description": "d"});
        let names = [
            "Bash",
            "mcp__micold__report",
            "mcp__gh__pr",
            "mcp__micold-up__x",
            "mcp__mine__y",
        ];
        let expected = vec![
            owner(Source::ClaudeCode, PartKind::Tool, Thing::Tool, "Bash"),
            owner(Source::Micold, PartKind::Tool, Thing::Tool, "report"),
            owner(Source::Harness, PartKind::McpServer, Thing::Server, "gh"),
            owner(
                Source::Harness,
                PartKind::McpServer,
                Thing::Server,
                "micold-up",
            ),
            owner(
                Source::ClaudeCode,
                PartKind::UserConfiguration,
                Thing::Server,
                "mine",
            ),
        ];
        let mut c = context(None);
        let tools: Vec<Value> = names.iter().map(|n| tool(n)).collect();
        let got = owners(&mut c, |c| {
            attach(c, json!({"type": "prompt_snapshot", "tools": tools}));
        });
        assert_eq!(got, expected);
        let mut c = context(None);
        let got = owners(&mut c, |c| {
            attach(
                c,
                json!({"type": "deferred_tools_delta", "addedNames": names, "addedLines": names}),
            );
        });
        assert_eq!(got, expected);
    }

    #[test]
    fn instruction_files_are_the_users_or_the_projects() {
        let mut c = context(None);
        let got = owners(&mut c, |c| {
            attach(
                c,
                json!({"type": "instructions", "files": [
                {"path": "/repo/CLAUDE.md", "type": "Project", "content": "a"},
                {"path": "/home/u/.claude/CLAUDE.md", "type": "User", "content": "b"},
                {"path": "/etc/CLAUDE.md", "type": "Project", "content": "c"}]}),
            );
        });
        let user = |name| {
            owner(
                Source::ClaudeCode,
                PartKind::UserConfiguration,
                Thing::File,
                name,
            )
        };
        let project = owner(
            Source::Harness,
            PartKind::Instructions,
            Thing::File,
            "CLAUDE.md",
        );
        assert_eq!(
            got,
            vec![project, user("~/.claude/CLAUDE.md"), user("/etc/CLAUDE.md")]
        );
    }

    #[test]
    fn skills_and_agents_are_whose_their_names_and_places_say() {
        let mut c = context(None);
        let listing = "- micold-flow:plan: a\n- project-additions:x: b\n- deploy: c\n more\n- notes: d\n- built: e";
        let got = added(&mut c, |c| {
            attach(c, json!({"type": "skill_listing", "content": listing}))
        });
        let skill = |source, part, name| owner(source, part, Thing::Skill, name);
        let expected = [
            skill(
                Source::Micold,
                PartKind::FlowInstructions,
                "micold-flow:plan",
            ),
            skill(Source::Harness, PartKind::Skill, "project-additions:x"),
            skill(Source::Harness, PartKind::Skill, "deploy"),
            skill(Source::ClaudeCode, PartKind::UserConfiguration, "notes"),
            skill(Source::ClaudeCode, PartKind::OwnInstructions, "built"),
        ];
        assert_eq!(
            got.iter().map(|(o, _)| o.clone()).collect::<Vec<_>>(),
            expected
        );
        // A line that does not begin an item belongs to the one before.
        assert_eq!(got[2].1, "- deploy: c\n more".len() as u64);
        let got = owners(&mut c, |c| {
            attach(
                c,
                json!({"type": "agent_listing_delta", "addedTypes": ["reviewer"], "addedLines": ["- reviewer: r"]}),
            );
        });
        assert_eq!(
            got,
            vec![owner(
                Source::Harness,
                PartKind::Agent,
                Thing::Agent,
                "reviewer"
            )]
        );
    }

    #[test]
    fn a_loaded_tool_is_its_owners_with_the_noted_size_or_400() {
        // contracts/analysis.md §2: a `tool_reference` of a foreign server, noted or not.
        let mut c = context(None);
        call(&mut c, "t", "ToolSearch", json!({}));
        let reference = |name: &str| json!([{"type": "tool_reference", "tool_name": name}]);
        let got = result(&mut c, "t", reference("mcp__mine__y"));
        let server = |name| {
            owner(
                Source::ClaudeCode,
                PartKind::UserConfiguration,
                Thing::Server,
                name,
            )
        };
        assert_eq!(got, vec![server("mine")]);
        assert_eq!(c.pending().last().unwrap().tokens, 400);
        result(&mut c, "t", reference("mcp__other__search"));
        assert_eq!(c.pending().last().unwrap().tokens, 100);
    }

    #[test]
    fn a_skills_text_is_the_skills() {
        let mut c = context(None);
        call(&mut c, "s", "Skill", json!({"skill": "deploy"}));
        let deploy = owner(Source::Harness, PartKind::Skill, Thing::Skill, "deploy");
        let got = owners(&mut c, |c| {
            c.record(
                &json!({"type": "user", "isMeta": true, "sourceToolUseID": "s",
                "message": {"content": [{"type": "text", "text": "do it"}]}}),
            );
            attach(
                c,
                json!({"type": "invoked_skills", "skills": [{"name": "deploy", "content": "do it"}]}),
            );
        });
        assert_eq!(got, vec![deploy.clone(), deploy]);
    }

    #[test]
    fn a_hooks_text_is_the_hooks() {
        let mut c = context(None);
        let got = owners(&mut c, |c| {
            attach(
                c,
                json!({"type": "hook_additional_context", "hookName": "Stop", "content": ["a"]}),
            );
            attach(
                c,
                json!({"type": "hook_success", "hookName": "Pre", "content": "b"}),
            );
        });
        let hook = |source, name| owner(source, PartKind::Hook, Thing::Hook, name);
        assert_eq!(
            got,
            vec![hook(Source::Micold, "Stop"), hook(Source::Harness, "Pre")]
        );
    }

    #[test]
    fn a_read_of_an_owned_file_has_its_owner() {
        let mut c = context(None);
        attach(
            &mut c,
            json!({"type": "instructions", "files": [{"path": "/repo/CLAUDE.md", "type": "Project", "content": "a"}]}),
        );
        let cases = [
            (
                "/repo/CLAUDE.md",
                owner(
                    Source::Harness,
                    PartKind::Instructions,
                    Thing::File,
                    "CLAUDE.md",
                ),
            ),
            (
                "/repo/.claude/skills/deploy/SKILL.md",
                owner(Source::Harness, PartKind::Skill, Thing::Skill, "deploy"),
            ),
            (
                "/repo/.micold/flow/plan/instructions.md",
                owner(Source::Harness, PartKind::FlowStep, Thing::Step, "plan"),
            ),
            (
                "/repo/.micold/additions.md",
                owner(
                    Source::Harness,
                    PartKind::Instructions,
                    Thing::File,
                    ".micold/additions.md",
                ),
            ),
            (
                "/repo/src/main.rs",
                conversation(PartKind::ToolOutputs, "Read"),
            ),
        ];
        for (path, expected) in cases {
            call(&mut c, "r", "Read", json!({"file_path": path}));
            assert_eq!(result(&mut c, "r", json!("text")), vec![expected], "{path}");
        }
    }

    #[test]
    fn a_flow_call_is_the_projects_as_far_as_it_prints_its_step_files() {
        let mut c = context(None);
        call(
            &mut c,
            "b",
            "Bash",
            json!({"command": "micold-flow step plan"}),
        );
        let text = "Step: plan\nWrite the plan.\nDone";
        let got = added(&mut c, |c| {
            user(
                c,
                json!([{"type": "tool_result", "tool_use_id": "b", "content": text}]),
            );
        });
        let step = |source, name| owner(source, PartKind::FlowStep, Thing::Step, name);
        let harness = "Write the plan.".len() as u64;
        assert_eq!(
            got,
            vec![
                (step(Source::Harness, "plan"), harness),
                (step(Source::Micold, ""), text.len() as u64 - harness)
            ]
        );
    }

    #[test]
    fn any_other_result_is_a_tool_output_and_the_launch_of_a_background_agent_no_return() {
        let mut c = context(None);
        call(&mut c, "a", "Agent", json!({"subagent_type": "reviewer"}));
        assert_eq!(
            result(&mut c, "a", json!("r")),
            vec![conversation(PartKind::ToolOutputs, "Agent")]
        );
        assert!(
            c.pending()
                .last()
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .is_return
        );
        c.record(&json!({"type": "user", "toolUseResult": {"isAsync": true},
            "message": {"content": [{"type": "tool_result", "tool_use_id": "a", "content": "launched"}]}}));
        assert!(
            !c.pending()
                .last()
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .is_return
        );
        user(&mut c, json!("<task-notification>\n<tool-use-id>a</tool-use-id>\n<result>ok</result>\n</task-notification>"));
        assert!(
            c.pending()
                .last()
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .is_return
        );
    }

    #[test]
    fn micolds_fixed_texts_in_a_user_text_are_micolds_and_the_rest_the_conversations() {
        let micold = owner(Source::Micold, PartKind::RuntimeMessages, Thing::Other, "");
        let messages = conversation(PartKind::Messages, "");
        let mut c = context(None);
        let got = added(&mut c, |c| user(c, json!("3 messages, call `read_inbox`")));
        assert_eq!(got, vec![(micold.clone(), 29)]);
        let briefing = crate::coordination::briefing::Briefing::first("Ada", Vec::new()).render();
        let got = added(&mut c, |c| user(c, json!(briefing)));
        assert_eq!(got[0].0, micold);
        assert_eq!(got[1].0, messages);
        // The rest is the name, the quote after it and the empty lines.
        assert!(got[1].1 < 20, "{got:?}");
        assert_eq!(owners(&mut c, |c| user(c, json!("hello"))), vec![messages]);
    }

    #[test]
    fn anything_else_with_a_text_is_claude_codes_and_without_one_nothing() {
        let mut c = context(None);
        let got = owners(&mut c, |c| {
            attach(c, json!({"type": "total_tokens_reminder", "text": "9"}));
            attach(
                c,
                json!({"type": "command_permissions", "allowedTools": []}),
            );
            attach(c, json!({"type": "date", "date": "2026-12-28"}));
        });
        assert_eq!(got, vec![own_instructions(), own_instructions()]);
    }

    #[test]
    fn a_startup_text_counts_once_and_another_text_replaces_it() {
        let mut c = context(None);
        let listing = |text: &str| json!({"type": "skill_listing", "content": text});
        assert_eq!(
            owners(&mut c, |c| attach(c, listing("- built: a"))).len(),
            1
        );
        assert_eq!(
            owners(&mut c, |c| attach(c, listing("- built: a"))).len(),
            0
        );
        attach(&mut c, listing("- built: bb"));
        let built: Vec<u64> = c
            .pending()
            .iter()
            .filter(|b| b.owner.name == "built")
            .map(|b| b.step.bytes)
            .collect();
        assert_eq!(built, vec![11]);
    }

    #[test]
    fn the_first_tools_behind_the_first_answer_are_of_the_first_request_and_later_ones_skipped() {
        let snapshot = |names: &[&str]| {
            let tools: Vec<Value> = names.iter().map(|n| json!({"name": n})).collect();
            json!({"type": "prompt_snapshot", "tools": tools})
        };
        let mut c = context(None);
        user(&mut c, json!("hi"));
        c.begin();
        attach(&mut c, snapshot(&["Bash"]));
        assert!(
            c.pending().is_empty(),
            "the tools belong to the open request"
        );
        c.begin();
        attach(&mut c, snapshot(&["Bash", "Late"]));
        assert!(c.pending().is_empty());
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    use crate::sessions::token_use::estimate::median_difference;
    use crate::sessions::token_use::transcript::Call;
    use crate::sessions::token_use::Piece;
    use serde_json::json;

    fn request(id: &str, read: u64, write_1h: u64, output: u64) -> Request {
        Request {
            id: id.into(),
            at: 0,
            last_at: 0,
            model: "m".into(),
            effort: None,
            usage: Kinds {
                read,
                write_1h,
                output,
                ..Kinds::default()
            },
            uuids: vec![format!("u-{id}")],
            calls: Vec::new(),
            copied: false,
            complete: true,
        }
    }

    /// Fits and asserts the invariant: the blocks' sizes sum to `T(i)`.
    fn fit(c: &mut Context, request: &Request) -> Fitted {
        let estimates: Vec<u64> = c.open.as_ref().unwrap().iter().map(|b| b.tokens).collect();
        let fitted = c.fit(request).unwrap();
        let sum: u64 = c.blocks().iter().map(|b| b.tokens).sum();
        assert_eq!(sum, fitted.context);
        // The step's estimates are those that were fitted.
        let mut step: Vec<u64> = fitted.step.blocks.iter().map(estimate).collect();
        let mut estimates = estimates;
        step.sort_unstable();
        estimates.sort_unstable();
        assert_eq!(step, estimates);
        fitted
    }

    fn attach(c: &mut Context, attachment: Value) {
        c.record(&json!({"type": "attachment", "cwd": "/repo", "attachment": attachment}));
    }

    /// A startup text of 100 tokens.
    fn startup(c: &mut Context) {
        attach(
            c,
            json!({"type": "instructions", "files": [
            {"path": "/repo/CLAUDE.md", "type": "Project", "content": "d".repeat(226)}]}),
        );
    }

    fn user(c: &mut Context, uuid: &str, bytes: usize) {
        c.record(&json!({"type": "user", "uuid": uuid, "message": {"content": "p".repeat(bytes)}}));
    }

    fn kinds_of(fitted: &Fitted, part: PartKind) -> Kinds {
        let found = fitted.sources.iter().filter(|(o, _)| o.part == part);
        let mut sum = Kinds::default();
        for (_, k) in found {
            sum.input += k.input;
            sum.write_5m += k.write_5m;
            sum.write_1h += k.write_1h;
            sum.read += k.read;
            sum.output += k.output;
        }
        sum
    }

    fn written(tokens: u64) -> Kinds {
        Kinds {
            write_1h: tokens,
            ..Kinds::default()
        }
    }

    fn size_of(c: &Context, part: PartKind) -> u64 {
        let found = c.blocks().iter().filter(|b| b.owner.part == part);
        found.map(|b| b.tokens).sum()
    }

    #[test]
    fn the_worked_example() {
        let piece = Piece {
            owner: Owner::new(Source::Micold, PartKind::RolePrompt, Thing::Other, ""),
            bytes: 4520,
            code: false,
        };
        let note = LaunchNote {
            pieces: vec![piece],
            ..LaunchNote::default()
        };
        let system = json!({"type": "prompt_snapshot", "systemPrompt": ["x".repeat(4520 + 20340)]});
        let claude = json!({"type": "instructions", "files": [
            {"path": "/repo/CLAUDE.md", "type": "Project", "content": "c".repeat(3390)}]});
        let tool = |pad: usize| json!({"name": "Bash", "description": "d".repeat(pad)});
        let pad = 12_720 - tool(0).to_string().len();
        let mut tools = system.clone();
        tools["tools"] = json!([tool(pad)]);

        let mut c = Context::new(0, None, Setup::default());
        c.launch(&note);
        user(&mut c, "p1", 1062);
        attach(&mut c, claude.clone());
        attach(&mut c, system.clone());
        c.begin();
        let call = Call {
            id: "t1".into(),
            name: "Bash".into(),
            input: json!({}),
        };
        c.calls(std::slice::from_ref(&call));
        attach(&mut c, tools.clone());
        c.record(&json!({"type": "user", "message": {"content": [
            {"type": "tool_result", "tool_use_id": "t1", "content": "r".repeat(5356)}]}}));

        let first = fit(&mut c, &request("m1", 0, 20_000, 300));
        c.begin();
        assert!(first.step.boundary);
        for (part, tokens) in [
            (PartKind::RolePrompt, 2_000),
            (PartKind::OwnInstructions, 9_000),
            (PartKind::Tool, 6_000),
            (PartKind::Instructions, 1_500),
            (PartKind::Messages, 500),
            (PartKind::NotExplained, 1_000),
        ] {
            assert_eq!(kinds_of(&first, part), written(tokens), "{part:?}");
        }
        assert_eq!(kinds_of(&first, PartKind::Answers).output, 300);
        assert!(first
            .startup
            .iter()
            .all(|(o, _)| o.part != PartKind::Messages));
        assert_eq!(first.startup.iter().map(|(_, n)| n).sum::<u64>(), 19_500);

        let second = fit(&mut c, &request("m2", 20_000, 3_000, 0));
        assert_eq!((second.room(), second.step.boundary), (3_000, false));
        assert_eq!(kinds_of(&second, PartKind::Answers), written(333));
        assert_eq!(kinds_of(&second, PartKind::ToolOutputs), written(2_667));
        let role = kinds_of(&second, PartKind::RolePrompt);
        assert_eq!(
            role,
            Kinds {
                read: 2_000,
                ..Kinds::default()
            }
        );
        assert_eq!(
            kinds_of(&first, PartKind::RolePrompt).weighted() + role.weighted(),
            4_200_000
        );
        assert!(second.startup.is_empty());

        // A compaction that keeps no message; the startup texts are written again, unchanged.
        c.compact(&[]);
        c.record(&json!({"type": "user", "isCompactSummary": true,
            "message": {"content": "s".repeat(5130)}}));
        attach(&mut c, claude);
        attach(&mut c, tools);
        user(&mut c, "p2", 158);
        c.begin();
        let third = fit(&mut c, &request("m3", 0, 22_000, 0));
        assert!(third.step.boundary);
        assert_eq!(third.room(), 2_500);
        assert_eq!(size_of(&c, PartKind::Messages), 2_400);
        assert_eq!(size_of(&c, PartKind::NotExplained), 1_100);
        assert_eq!(size_of(&c, PartKind::ToolOutputs), 0);
        let steps = [first.step, second.step, third.step];
        assert_eq!(median_difference(&steps), Some(100));
    }

    /// A context whose first request has CLAUDE.md (100 tokens) and a message of 1,030.
    fn begun(total: u64) -> Context {
        let mut c = Context::new(0, None, Setup::default());
        startup(&mut c);
        user(&mut c, "a", 2260);
        c.begin();
        fit(&mut c, &request("m1", 0, total, 0));
        c
    }

    fn next(c: &mut Context, uuid: &str, total: u64) -> Fitted {
        c.begin();
        fit(c, &request(uuid, 0, total, 0))
    }

    #[test]
    fn estimates_above_the_room_are_scaled_to_it() {
        let mut c = Context::new(0, None, Setup::default());
        user(&mut c, "a", 2260);
        next(&mut c, "m1", 515);
        assert_eq!(size_of(&c, PartKind::Messages), 515);
    }

    #[test]
    fn growth_far_above_the_estimates_is_not_explained() {
        let mut c = begun(1_130);
        user(&mut c, "b", 226);
        let second = next(&mut c, "m2", 2_130);
        assert_eq!(second.room(), 1_000);
        assert_eq!(size_of(&c, PartKind::NotExplained), 870);
        assert!(!c.blocks().last().unwrap().startup);
    }

    #[test]
    fn a_surplus_is_taken_from_what_is_not_explained_then_from_messages_then_from_startup() {
        let mut c = begun(1_500);
        assert_eq!(size_of(&c, PartKind::NotExplained), 370);
        user(&mut c, "b", 226);
        next(&mut c, "m2", 1_200);
        assert_eq!(size_of(&c, PartKind::NotExplained), 0);
        assert_eq!(size_of(&c, PartKind::Messages), 977 + 123);
        assert_eq!(size_of(&c, PartKind::Instructions), 100);
        next(&mut c, "m3", 50);
        assert_eq!(size_of(&c, PartKind::Messages), 0);
        assert_eq!(size_of(&c, PartKind::Instructions), 50);
    }

    #[test]
    fn a_compaction_keeps_startup_and_preserved_messages_only() {
        let mut c = begun(1_130);
        user(&mut c, "b", 226);
        next(&mut c, "m2", 1_260);
        user(&mut c, "c", 226);
        c.compact(&["b".to_owned()]);
        assert!(
            c.pending().is_empty(),
            "what was new before the boundary is gone too"
        );
        let uuids: Vec<&String> = c.blocks().iter().flat_map(|b| &b.uuids).collect();
        assert!(uuids.contains(&&"b".to_owned()));
        assert!(!uuids.contains(&&"a".to_owned()));
    }

    #[test]
    fn a_block_on_a_border_has_two_kinds() {
        let mut c = Context::new(0, None, Setup::default());
        startup(&mut c);
        user(&mut c, "a", 226);
        c.begin();
        let mut r = request("m1", 30, 50, 0);
        r.usage.write_5m = 40;
        r.usage.input = 110;
        let fitted = fit(&mut c, &r);
        let first = Kinds {
            read: 30,
            write_1h: 50,
            write_5m: 20,
            ..Kinds::default()
        };
        let message = Kinds {
            write_5m: 20,
            input: 110,
            ..Kinds::default()
        };
        assert_eq!(kinds_of(&fitted, PartKind::Instructions), first);
        assert_eq!(kinds_of(&fitted, PartKind::Messages), message);
    }
}
