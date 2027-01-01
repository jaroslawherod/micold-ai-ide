//! The default permission rules of a coordinator's session (#2888).
//!
//! A coordinator runs in its state area and does routine work there: reads the queue, messages
//! workers, keeps its notes, reads GitHub. Without rules each of those prompts the user, who
//! cannot open `/permissions` in the session. The daemon writes these rules into the session's
//! `--settings` file. `ask` rules win over `allow` rules in Claude Code, so the destructive
//! tools stay on a prompt even when a broader rule allows them. Pure: no I/O.

use std::path::Path;

/// The rules for one session's role: Claude Code `permissions.allow` and `permissions.ask`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub allow: Vec<String>,
    pub ask: Vec<String>,
}

impl Rules {
    /// Whether an `ask` rule covers Micold's `tool`, in every permission mode. A rule with a
    /// condition in parentheses counts for the whole tool.
    pub fn always_asks(&self, tool: &str) -> bool {
        let tool = format!("mcp__micold__{tool}");
        self.ask.iter().any(|rule| {
            let name = rule.split('(').next().unwrap_or_default().trim();
            name == "mcp__micold" || matches(name, &tool)
        })
    }
}

/// Whether `text` is `pattern`, in which each `*` stands for any text.
fn matches(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((start, rest)) => text.strip_prefix(start).is_some_and(|text| {
            (0..=text.len())
                .filter(|at| text.is_char_boundary(*at))
                .any(|at| matches(rest, &text[at..]))
        }),
    }
}

/// Micold tools that only read.
const READ_TOOLS: [&str; 16] = [
    "get_issue",
    "get_pr",
    "get_session",
    "get_worker_diagnostics",
    "list_branches",
    "list_issues",
    "list_prs",
    "list_queue",
    "list_resumable_sessions",
    "list_sessions",
    "list_worker_settings",
    "list_worktrees",
    "neighbourhood",
    "read_inbox",
    "read_session_output",
    "whoami",
];

/// Micold tools that queue or message, which the coordinator does all day. The two that write to
/// GitHub issues ask the user themselves, once per session and repository (#2816): a rule that asked
/// on every call would undo that.
const QUEUE_TOOLS: [&str; 16] = [
    "create_issue",
    "comment_on_issue",
    "enqueue_task",
    "start_task",
    "answer_question",
    "send_session_input",
    "reorder_task",
    "set_task_after",
    "hold_task",
    "resume_task",
    "run_task_first",
    "clear_task_first",
    "record_plan",
    "watch_pr",
    "propose_worker_setting",
    "withdraw_worker_proposal",
];

/// Micold tools that stop or remove work: the user is asked every time.
const ASK_TOOLS: [&str; 6] = [
    "stop_session",
    "interrupt_session",
    "delete_session",
    "delete_worktree",
    "close_unit",
    "cancel_task",
];

/// Shell commands that read; `git add` and `git commit` act inside the session's directory, the
/// state area.
const BASH_ALLOW: [&str; 25] = [
    "cat",
    "jq",
    "df",
    "du",
    "pwd",
    "ls",
    "grep",
    "head",
    "tail",
    "wc",
    "git status",
    "git log",
    "git diff",
    "git ls-remote",
    "git add",
    "git commit",
    "gh issue view",
    "gh issue list",
    "gh pr view",
    "gh pr list",
    "gh pr diff",
    "gh pr checks",
    "gh run view",
    "gh run list",
    "gh repo view",
];

/// The state files the coordinator writes itself; the runtime commits them. Paths are relative to
/// the session's directory, the state area. `ledger.md` is runtime-owned and not among them.
const STATE_FILES: [&str; 2] = ["memory.md", "decisions.md"];
const STATE_DIR: &str = "notes";

/// Shell writes to the state files: appends to the two files, writes under `notes/`.
fn state_write_bash() -> Vec<String> {
    let mut rules = Vec::new();
    for file in STATE_FILES {
        for cmd in ["echo", "printf"] {
            rules.push(format!("Bash({cmd} * >> {file})"));
        }
        rules.push(format!("Bash(cat >> {file} <<*)"));
    }
    for cmd in ["echo", "printf"] {
        for op in [">", ">>"] {
            rules.push(format!("Bash({cmd} * {op} {STATE_DIR}/*)"));
        }
    }
    for op in [">", ">>"] {
        rules.push(format!("Bash(cat {op} {STATE_DIR}/* <<*)"));
    }
    rules.push(format!("Bash(mkdir -p {STATE_DIR}/*)"));
    rules
}

/// Writes to GitHub or a request body sent by `curl` always prompt.
const BASH_ASK: [&str; 11] = [
    "gh issue create",
    "gh issue edit",
    "gh issue comment",
    "gh issue close",
    "gh pr create",
    "gh pr merge",
    "gh pr close",
    "gh pr comment",
    "gh pr review",
    "gh api",
    "git push",
];

/// `curl` with a method, body or form: the only `curl` the allow rule must not cover.
const CURL_ASK: [&str; 5] = [
    "Bash(curl * -X *)",
    "Bash(curl * --request *)",
    "Bash(curl * -d *)",
    "Bash(curl * --data*)",
    "Bash(curl * -F *)",
];

/// The default rules for a session whose state area is `area`.
pub fn defaults(area: &Path) -> Rules {
    // `//` marks an absolute path in Claude Code's file rules.
    let scope = format!("/{}/**", area.display());
    let mut allow: Vec<String> = READ_TOOLS
        .iter()
        .chain(&QUEUE_TOOLS)
        .map(|tool| format!("mcp__micold__{tool}"))
        .collect();
    allow.push(format!("Read({scope})"));
    for tool in ["Edit", "Write"] {
        for file in STATE_FILES {
            allow.push(format!("{tool}(/{}/{file})", area.display()));
        }
        allow.push(format!("{tool}(/{}/{STATE_DIR}/**)", area.display()));
    }
    allow.extend(state_write_bash());
    allow.extend(BASH_ALLOW.map(|cmd| format!("Bash({cmd}:*)")));
    allow.push("Bash(curl -s https://api.github.com/:*)".to_owned());
    allow.extend(["WebSearch", "WebFetch"].map(str::to_owned));
    let mut ask: Vec<String> = ASK_TOOLS
        .iter()
        .map(|tool| format!("mcp__micold__{tool}"))
        .collect();
    ask.extend(BASH_ASK.map(|cmd| format!("Bash({cmd}:*)")));
    ask.extend(CURL_ASK.map(str::to_owned));
    // `ledger.md` is the runtime's: a coordinator write to it always prompts, whatever allows it.
    ask.extend(["Edit", "Write"].map(|tool| format!("{tool}(/{}/ledger.md)", area.display())));
    ask.push("Bash(*ledger.md*)".to_owned());
    Rules { allow, ask }
}

/// The rules in force: a list the daemon config sets (`[coordinator] allow` / `ask`) replaces
/// that list of the defaults; an unset one keeps it.
pub fn resolve(area: &Path, allow: Option<&[String]>, ask: Option<&[String]>) -> Rules {
    let mut rules = defaults(area);
    if let Some(allow) = allow {
        rules.allow = allow.to_vec();
    }
    if let Some(ask) = ask {
        rules.ask = ask.to_vec();
    }
    rules
}

/// The publish commands of a worker (#3360): its branch and its pull request.
const WORKER_PUBLISH: [&str; 3] = [
    "Bash(git push -u origin HEAD)",
    "Bash(git push origin HEAD)",
    "Bash(gh pr create:*)",
];

/// The default rules for a worker's session in a worktree (#3360). Without them auto mode's
/// classifier judges each publish, and may refuse one that no message from the user can lift. An
/// allow rule is decided before the classifier, for each part of a chained command too. The two
/// pushes are exact, so a force push, another refspec and a merge are judged as before; a
/// project's `deny` and `ask` rules still win.
pub fn worker() -> Rules {
    Rules {
        allow: WORKER_PUBLISH.map(str::to_owned).to_vec(),
        ask: Vec::new(),
    }
}

impl crate::platform::daemon_config::Coordinator {
    /// The permission rules of a coordinator's session in `area` by this configuration.
    pub fn rules(&self, area: &Path) -> Rules {
        resolve(area, self.allow.as_deref(), self.ask.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> &'static Path {
        Path::new("/data/coordinator-areas/c1/.claude/worktrees/state")
    }

    #[test]
    fn a_worker_may_publish_its_branch_and_nothing_wider() {
        let rules = worker();
        assert_eq!(
            rules.allow,
            [
                "Bash(git push -u origin HEAD)",
                "Bash(git push origin HEAD)",
                "Bash(gh pr create:*)",
            ]
        );
        assert!(rules.ask.is_empty());
    }

    #[test]
    fn routine_tools_are_allowed_and_file_rules_stay_in_the_area() {
        let rules = defaults(area());
        for rule in [
            "mcp__micold__list_sessions",
            "mcp__micold__read_inbox",
            "mcp__micold__enqueue_task",
            "mcp__micold__record_plan",
            "Bash(git status:*)",
            "Bash(git commit:*)",
            "WebFetch",
            "Read(//data/coordinator-areas/c1/.claude/worktrees/state/**)",
            "Edit(//data/coordinator-areas/c1/.claude/worktrees/state/memory.md)",
            "Write(//data/coordinator-areas/c1/.claude/worktrees/state/notes/**)",
            "Bash(jq:*)",
        ] {
            assert!(rules.allow.iter().any(|r| r == rule), "{rule}");
        }
        for rule in rules.allow.iter().filter(|r| r.contains('(')) {
            if ["Read(", "Edit(", "Write("]
                .iter()
                .any(|p| rule.starts_with(p))
            {
                assert!(rule.contains("(//data/coordinator-areas/c1/"), "{rule}");
            }
        }
        assert!(!rules.allow.iter().any(|r| r == "Read" || r == "Edit"));
    }

    #[test]
    fn state_writes_are_allowed_narrowly_and_the_ledger_is_not() {
        let rules = defaults(area());
        for rule in [
            "Bash(echo * >> memory.md)",
            "Bash(cat >> decisions.md <<*)",
            "Bash(cat > notes/* <<*)",
            "Bash(echo * > notes/*)",
            "Edit(//data/coordinator-areas/c1/.claude/worktrees/state/decisions.md)",
            "Write(//data/coordinator-areas/c1/.claude/worktrees/state/memory.md)",
        ] {
            assert!(rules.allow.iter().any(|r| r == rule), "{rule}");
        }
        for bare in ["Bash", "Bash(*)", "Bash(*:*)", "Edit", "Write", "Read"] {
            assert!(!rules.allow.iter().any(|r| r == bare), "{bare}");
        }
        assert!(!rules.allow.iter().any(|r| r.contains("ledger.md")));
        assert!(rules.ask.iter().any(|r| r == "Bash(*ledger.md*)"));
        assert!(rules
            .ask
            .iter()
            .any(|r| r.starts_with("Edit(") && r.ends_with("/ledger.md)")));
        assert!(rules
            .ask
            .iter()
            .any(|r| r.starts_with("Write(") && r.ends_with("/ledger.md)")));
        let prefix = "(//data/coordinator-areas/c1/.claude/worktrees/state/";
        for rule in rules
            .allow
            .iter()
            .filter(|r| r.starts_with("Edit(") || r.starts_with("Write("))
        {
            let path = rule.split_once(prefix).expect(rule).1;
            assert!(
                ["memory.md)", "decisions.md)", "notes/**)"].contains(&path),
                "{rule}"
            );
        }
        for rule in rules.allow.iter().filter(|r| r.contains(">")) {
            assert!(
                ["memory.md", "decisions.md", " notes/"]
                    .iter()
                    .any(|p| rule.contains(p)),
                "{rule}"
            );
        }
    }

    #[test]
    fn destructive_tools_ask_and_are_never_allowed() {
        let rules = defaults(area());
        for tool in ASK_TOOLS {
            let rule = format!("mcp__micold__{tool}");
            assert!(rules.ask.contains(&rule), "{rule}");
            assert!(!rules.allow.contains(&rule), "{rule}");
        }
        assert!(rules.ask.iter().any(|r| r == "Bash(gh pr merge:*)"));
        assert!(rules.ask.iter().any(|r| r == "Bash(curl * -X *)"));
        for write in ["gh pr merge", "gh issue create", "git push", "gh api"] {
            assert!(!rules.allow.iter().any(|r| r.contains(write)), "{write}");
        }
    }

    #[test]
    fn a_configured_list_replaces_only_its_own_default() {
        let mine = vec!["Bash(ls:*)".to_owned()];
        let rules = resolve(area(), Some(&mine), None);
        assert_eq!(rules.allow, mine);
        assert_eq!(rules.ask, defaults(area()).ask);
        let rules = resolve(area(), None, Some(&[]));
        assert!(rules.ask.is_empty());
        assert_eq!(rules.allow, defaults(area()).allow);
    }

    /// #3180 (research R4): what the `micold` command counts as a tool that always asks.
    #[test]
    fn a_tool_always_asks_when_an_ask_rule_covers_it() {
        let rules = defaults(area());
        for tool in ASK_TOOLS {
            assert!(rules.always_asks(tool), "{tool}");
        }
        for tool in READ_TOOLS.iter().chain(&QUEUE_TOOLS) {
            assert!(!rules.always_asks(tool), "{tool}");
        }
        let ask = |rule: &str| resolve(area(), None, Some(&[rule.to_owned()]));
        for rule in [
            "mcp__micold",
            "mcp__micold__*",
            "mcp__micold__close_unit",
            "mcp__micold__close_*",
            "mcp__micold__*_unit",
            "mcp__micold__c*s*_unit",
            "mcp__micold__close_unit(unit:x)",
            "mcp__*",
        ] {
            assert!(ask(rule).always_asks("close_unit"), "{rule}");
        }
        for rule in [
            "mcp__micold__close",
            "mcp__micold__close_unit_x",
            "mcp__micold__*_session",
            "mcp__micold-metrics",
            "mcp__other__close_unit",
            "Bash(micold:*)",
            "close_unit",
            "",
        ] {
            assert!(!ask(rule).always_asks("close_unit"), "{rule}");
        }
        assert!(!resolve(area(), None, Some(&[])).always_asks("close_unit"));
    }
}
