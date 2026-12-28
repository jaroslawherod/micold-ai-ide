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

/// The order in which a request after a boundary sends its blocks.
const TOOLS: u8 = 0;
const SYSTEM: u8 = 1;
const STARTUP: u8 = 2;
const MESSAGE: u8 = 3;

fn conversation(part: PartKind, name: &str) -> Owner {
        todo!()
    }

fn own_instructions() -> Owner {
        todo!()
    }

fn not_explained() -> Owner {
        todo!()
    }

fn sha(text: &str) -> [u8; 32] {
        todo!()
    }

fn text_step(kind: StepKind, text: &str) -> StepBlock {
        todo!()
    }

fn block(owner: Owner, step: StepBlock) -> Block {
        todo!()
    }

/// The text of a `content` that is a string or an array of text blocks.
fn text_of(value: &Value) -> String {
        todo!()
    }

/// The bytes of `text` that are fixed texts of Micold's.
fn runtime_bytes(text: &str) -> usize {
        todo!()
    }

/// Whether a user text is made of Micold's fixed texts alone.
pub fn is_runtime_text(text: &str) -> bool {
        todo!()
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
        todo!()
    }

    /// Takes a launch note: names and sizes for both, the prompt pieces for the conversation only.
    pub fn launch(&mut self, note: &LaunchNote) {
        todo!()
    }

    /// The new blocks that no request has sent yet.
    pub fn pending(&self) -> &[Block] {
        todo!()
    }

    /// All fitted blocks, in the order sent.
    pub fn blocks(&self) -> &[Block] {
        todo!()
    }

    /// The calls of an answer, for the owners of their results.
    pub fn calls(&mut self, calls: &[Call]) {
        todo!()
    }

    fn labels(&self) -> Labels<'_> {
        todo!()
    }

    fn remove(&mut self, identity: &str) {
        todo!()
    }

    /// A startup text: the same again is nothing, another replaces the block.
    fn startup(&mut self, identity: &str, hash: [u8; 32], mut block: Block, rank: u8) {
        todo!()
    }

    fn text(&mut self, identity: &str, owner: Owner, text: &str) {
        todo!()
    }

    /// A tool of the launch note or of the CLI.
    fn tool_owner(&self, name: &str) -> Owner {
        todo!()
    }

    /// A skill or an agent.
    fn named(&self, thing: Thing, name: &str) -> Owner {
        todo!()
    }

    fn under_root<'a>(&self, path: &'a str) -> Option<&'a str> {
        todo!()
    }

    /// The owner of a file that the agent reads, if it is one's.
    fn file_owner(&self, path: &str) -> Option<Owner> {
        todo!()
    }

    fn flow_step(&self, source: Source, step: &str) -> Owner {
        todo!()
    }

    /// A `user` or `attachment` record.
    pub fn record(&mut self, record: &Value) {
        todo!()
    }

    fn message(&mut self, owner: Owner, step: StepBlock, record: &Value) {
        todo!()
    }

    /// Text the user's record holds: what is Micold's apart from the rest.
    fn said(&mut self, text: &str, record: &Value, output: Option<ToolResult>) {
        todo!()
    }

    fn user(&mut self, record: &Value) {
        todo!()
    }

    fn tool_result(&mut self, item: &Value, record: &Value) {
        todo!()
    }

    /// Whose a tool's text is: the file's, the flow's, or the conversation's.
    fn result_parts(&self, tool: &str, input: &Value, text: &str) -> Vec<(Owner, StepBlock)> {
        todo!()
    }

    fn attachment(&mut self, record: &Value) {
        todo!()
    }

    fn instructions(&mut self, file: &Value) {
        todo!()
    }

    fn snapshot(&mut self, attachment: &Value) {
        todo!()
    }

    /// A request began: what came before it is its new blocks.
    pub fn begin(&mut self) {
        todo!()
    }

    /// Whether a request began and is not fitted.
    pub fn is_open(&self) -> bool {
        todo!()
    }

    /// The history was compacted; the open request has to be fitted before.
    pub fn compact(&mut self, preserved: &[String]) {
        todo!()
    }

    /// Fits the open request, which is complete, to its figures. `None` when none is open.
    pub fn fit(&mut self, request: &Request) -> Option<Fitted> {
        todo!()
    }

    /// Takes `surplus` off: first from what is not explained, then from messages, then from
    /// startup blocks, in proportion to size.
    fn take_off(&mut self, mut surplus: u64) {
        todo!()
    }

    /// The kinds of each block, in the order sent: what the cache holds is a prefix.
    fn sources(&self, usage: Kinds) -> Vec<(Owner, Kinds)> {
        todo!()
    }

    fn startup_of_first(&self) -> Vec<(Owner, u64)> {
        todo!()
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
            pieces: vec![
                Piece {
                    owner: owner(Source::Micold, PartKind::RolePrompt, Thing::Other, ""),
                    bytes: 4520,
                    code: false,
                },
            ],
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
        let snapshot = |bytes: usize| json!({"type": "prompt_snapshot", "systemPrompt": ["x".repeat(bytes)]});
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
        let names = ["Bash", "mcp__micold__report", "mcp__gh__pr", "mcp__micold-up__x", "mcp__mine__y"];
        let expected = vec![
            owner(Source::ClaudeCode, PartKind::Tool, Thing::Tool, "Bash"),
            owner(Source::Micold, PartKind::Tool, Thing::Tool, "report"),
            owner(Source::Harness, PartKind::McpServer, Thing::Server, "gh"),
            owner(Source::Harness, PartKind::McpServer, Thing::Server, "micold-up"),
            owner(Source::ClaudeCode, PartKind::UserConfiguration, Thing::Server, "mine"),
        ];
        let mut c = context(None);
        let tools: Vec<Value> = names.iter().map(|n| tool(n)).collect();
        let got = owners(&mut c, |c| {
            attach(c, json!({"type": "prompt_snapshot", "tools": tools}));
        });
        assert_eq!(got, expected);
        let mut c = context(None);
        let got = owners(&mut c, |c| {
            attach(c, json!({"type": "deferred_tools_delta", "addedNames": names, "addedLines": names}));
        });
        assert_eq!(got, expected);
    }

    #[test]
    fn instruction_files_are_the_users_or_the_projects() {
        let mut c = context(None);
        let got = owners(&mut c, |c| {
            attach(c, json!({"type": "instructions", "files": [
                {"path": "/repo/CLAUDE.md", "type": "Project", "content": "a"},
                {"path": "/home/u/.claude/CLAUDE.md", "type": "User", "content": "b"},
                {"path": "/etc/CLAUDE.md", "type": "Project", "content": "c"}]}));
        });
        let user = |name| owner(Source::ClaudeCode, PartKind::UserConfiguration, Thing::File, name);
        let project = owner(Source::Harness, PartKind::Instructions, Thing::File, "CLAUDE.md");
        assert_eq!(got, vec![project, user("~/.claude/CLAUDE.md"), user("/etc/CLAUDE.md")]);
    }

    #[test]
    fn skills_and_agents_are_whose_their_names_and_places_say() {
        let mut c = context(None);
        let listing = "- micold-flow:plan: a\n- project-additions:x: b\n- deploy: c\n more\n- notes: d\n- built: e";
        let got = added(&mut c, |c| attach(c, json!({"type": "skill_listing", "content": listing})));
        let skill = |source, part, name| owner(source, part, Thing::Skill, name);
        let expected = [
            skill(Source::Micold, PartKind::FlowInstructions, "micold-flow:plan"),
            skill(Source::Harness, PartKind::Skill, "project-additions:x"),
            skill(Source::Harness, PartKind::Skill, "deploy"),
            skill(Source::ClaudeCode, PartKind::UserConfiguration, "notes"),
            skill(Source::ClaudeCode, PartKind::OwnInstructions, "built"),
        ];
        assert_eq!(got.iter().map(|(o, _)| o.clone()).collect::<Vec<_>>(), expected);
        // A line that does not begin an item belongs to the one before.
        assert_eq!(got[2].1, "- deploy: c\n more".len() as u64);
        let got = owners(&mut c, |c| {
            attach(c, json!({"type": "agent_listing_delta", "addedTypes": ["reviewer"], "addedLines": ["- reviewer: r"]}));
        });
        assert_eq!(got, vec![owner(Source::Harness, PartKind::Agent, Thing::Agent, "reviewer")]);
    }

    #[test]
    fn a_loaded_tool_is_its_owners_with_the_noted_size_or_400() {
        // contracts/analysis.md §2: a `tool_reference` of a foreign server, noted or not.
        let mut c = context(None);
        call(&mut c, "t", "ToolSearch", json!({}));
        let reference = |name: &str| json!([{"type": "tool_reference", "tool_name": name}]);
        let got = result(&mut c, "t", reference("mcp__mine__y"));
        let server = |name| owner(Source::ClaudeCode, PartKind::UserConfiguration, Thing::Server, name);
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
            c.record(&json!({"type": "user", "isMeta": true, "sourceToolUseID": "s",
                "message": {"content": [{"type": "text", "text": "do it"}]}}));
            attach(c, json!({"type": "invoked_skills", "skills": [{"name": "deploy", "content": "do it"}]}));
        });
        assert_eq!(got, vec![deploy.clone(), deploy]);
    }

    #[test]
    fn a_hooks_text_is_the_hooks() {
        let mut c = context(None);
        let got = owners(&mut c, |c| {
            attach(c, json!({"type": "hook_additional_context", "hookName": "Stop", "content": ["a"]}));
            attach(c, json!({"type": "hook_success", "hookName": "Pre", "content": "b"}));
        });
        let hook = |source, name| owner(source, PartKind::Hook, Thing::Hook, name);
        assert_eq!(got, vec![hook(Source::Micold, "Stop"), hook(Source::Harness, "Pre")]);
    }

    #[test]
    fn a_read_of_an_owned_file_has_its_owner() {
        let mut c = context(None);
        attach(&mut c, json!({"type": "instructions", "files": [{"path": "/repo/CLAUDE.md", "type": "Project", "content": "a"}]}));
        let cases = [
            ("/repo/CLAUDE.md", owner(Source::Harness, PartKind::Instructions, Thing::File, "CLAUDE.md")),
            ("/repo/.claude/skills/deploy/SKILL.md", owner(Source::Harness, PartKind::Skill, Thing::Skill, "deploy")),
            ("/repo/.micold/flow/plan/instructions.md", owner(Source::Harness, PartKind::FlowStep, Thing::Step, "plan")),
            ("/repo/.micold/additions.md", owner(Source::Harness, PartKind::Instructions, Thing::File, ".micold/additions.md")),
            ("/repo/src/main.rs", conversation(PartKind::ToolOutputs, "Read")),
        ];
        for (path, expected) in cases {
            call(&mut c, "r", "Read", json!({"file_path": path}));
            assert_eq!(result(&mut c, "r", json!("text")), vec![expected], "{path}");
        }
    }

    #[test]
    fn a_flow_call_is_the_projects_as_far_as_it_prints_its_step_files() {
        let mut c = context(None);
        call(&mut c, "b", "Bash", json!({"command": "micold-flow step plan"}));
        let text = "Step: plan\nWrite the plan.\nDone";
        let got = added(&mut c, |c| {
            user(c, json!([{"type": "tool_result", "tool_use_id": "b", "content": text}]));
        });
        let step = |source, name| owner(source, PartKind::FlowStep, Thing::Step, name);
        let harness = "Write the plan.".len() as u64;
        assert_eq!(
            got,
            vec![(step(Source::Harness, "plan"), harness), (step(Source::Micold, ""), text.len() as u64 - harness)]
        );
    }

    #[test]
    fn any_other_result_is_a_tool_output_and_the_launch_of_a_background_agent_no_return() {
        let mut c = context(None);
        call(&mut c, "a", "Agent", json!({"subagent_type": "reviewer"}));
        assert_eq!(result(&mut c, "a", json!("r")), vec![conversation(PartKind::ToolOutputs, "Agent")]);
        assert!(c.pending().last().unwrap().output.as_ref().unwrap().is_return);
        c.record(&json!({"type": "user", "toolUseResult": {"isAsync": true},
            "message": {"content": [{"type": "tool_result", "tool_use_id": "a", "content": "launched"}]}}));
        assert!(!c.pending().last().unwrap().output.as_ref().unwrap().is_return);
        user(&mut c, json!("<task-notification>\n<tool-use-id>a</tool-use-id>\n<result>ok</result>\n</task-notification>"));
        assert!(c.pending().last().unwrap().output.as_ref().unwrap().is_return);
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
            attach(c, json!({"type": "command_permissions", "allowedTools": []}));
            attach(c, json!({"type": "date", "date": "2026-12-28"}));
        });
        assert_eq!(got, vec![own_instructions(), own_instructions()]);
    }

    #[test]
    fn a_startup_text_counts_once_and_another_text_replaces_it() {
        let mut c = context(None);
        let listing = |text: &str| json!({"type": "skill_listing", "content": text});
        assert_eq!(owners(&mut c, |c| attach(c, listing("- built: a"))).len(), 1);
        assert_eq!(owners(&mut c, |c| attach(c, listing("- built: a"))).len(), 0);
        attach(&mut c, listing("- built: bb"));
        let built: Vec<u64> = c.pending().iter().filter(|b| b.owner.name == "built").map(|b| b.step.bytes).collect();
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
        assert!(c.pending().is_empty(), "the tools belong to the open request");
        c.begin();
        attach(&mut c, snapshot(&["Bash", "Late"]));
        assert!(c.pending().is_empty());
    }
}
