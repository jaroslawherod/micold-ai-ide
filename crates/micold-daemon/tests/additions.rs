//! #2996 (T089, T091, FR-023, FR-024): the harness additions of a project's workers, as the plugin
//! directory of a session, and the guard before an added hook. That a launch gets them is in
//! `mcp_binding_spawn.rs`.
// unix-only: the hooks are shell scripts.
#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use micold_core::fleet::worker_report::{NotInEffect, NotInEffectCause};
use micold_core::sessions::additions::Additions;
use micold_core::sessions::session::AiCli;
use micold_daemon::sessions::additions::{lay_out, LaidOut, Place};
use serde_json::{json, Value};

const DAEMON_BIN: &str = env!("CARGO_BIN_EXE_micold-daemon-host");

fn hook(event: &str, command: &str) -> String {
    let one = json!({"type": "command", "command": command, "timeout": 5});
    json!({"hooks": {event: [{"matcher": "*", "hooks": [one]}]}}).to_string()
}

fn additions() -> Additions {
    let named = |all: &[(&str, String)]| {
        let all = all.iter();
        all.map(|(name, text)| ((*name).to_owned(), text.clone()))
            .collect()
    };
    Additions {
        instructions: Some("be short".into()),
        skills: named(&[("tests", "Run them.".into()), ("lint", "Lint it.".into())]),
        hooks: named(&[
            ("begin", hook("SessionStart", "echo begun")),
            ("guard", hook("PreToolUse", "exit 2")),
            ("start", hook("SessionStart", "echo 'it'\\''s'")),
        ]),
        mcp_servers: named(&[
            ("db", json!({"command": "db-server"}).to_string()),
            (
                "docs",
                json!({"type": "http", "url": "https://x.test"}).to_string(),
            ),
        ]),
    }
}

/// A repository, and beside it where the sessions' additions are.
struct Stand {
    repository: tempfile::TempDir,
    data: tempfile::TempDir,
}

impl Stand {
    fn new() -> Self {
        Self {
            repository: tempfile::tempdir().unwrap(),
            data: tempfile::tempdir().unwrap(),
        }
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.repository.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn dir(&self) -> PathBuf {
        self.data.path().join("additions/a")
    }

    fn laid_out(&self, additions: &Additions, cli: AiCli, others: &[PathBuf]) -> LaidOut {
        let place = Place {
            dir: &self.dir(),
            daemon: Path::new(DAEMON_BIN),
            cwd: self.repository.path(),
            others,
            cli,
        };
        lay_out(additions, &place)
    }
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn out(all: &[(&str, NotInEffectCause)]) -> Vec<NotInEffect> {
    let all = all.iter();
    all.map(|(setting, because)| NotInEffect {
        setting: (*setting).into(),
        because: *because,
    })
    .collect()
}

#[test]
fn the_additions_are_a_plugin_outside_the_worktree_and_new_at_each_start() {
    let stand = Stand::new();
    std::fs::create_dir_all(stand.dir().join("skills/old")).unwrap();
    let laid = stand.laid_out(&additions(), AiCli::ClaudeCode, &[]);
    assert_eq!(laid.not_in_effect, []);
    assert_eq!(laid.instructions.as_deref(), Some("be short"));
    let plugin = laid.plugin.unwrap();
    assert_eq!(plugin, stand.dir());
    assert!(!plugin.join("skills/old").exists());
    let manifest = read(&plugin.join(".claude-plugin/plugin.json"));
    assert_eq!(manifest["name"], "project-additions");
    let skill = std::fs::read_to_string(plugin.join("skills/tests/SKILL.md")).unwrap();
    assert_eq!(skill, "Run them.");
    let servers = read(&plugin.join(".mcp.json"));
    assert_eq!(servers["mcpServers"]["db"], json!({"command": "db-server"}));
    assert_eq!(servers["mcpServers"]["docs"]["url"], "https://x.test");
    let of_hooks = read(&plugin.join("hooks/hooks.json"));
    let hooks = of_hooks["hooks"].as_object().unwrap();
    assert_eq!(hooks["SessionStart"].as_array().unwrap().len(), 2);
    assert_eq!(hooks["PreToolUse"][0]["matcher"], "*");
    let command = &hooks["PreToolUse"][0]["hooks"][0];
    assert_eq!(
        (&command["type"], &command["timeout"]),
        (&json!("command"), &json!(5))
    );
    let command = command["command"].as_str().unwrap();
    assert!(
        command.starts_with(&format!("\"{DAEMON_BIN}\" hook-guard ")),
        "{command}"
    );
    let begun = hooks["SessionStart"][1]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    let ran = Command::new("sh").args(["-c", begun]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "it's\n");
    assert_eq!(
        std::fs::read_dir(stand.repository.path()).unwrap().count(),
        0
    );

    let none = stand.laid_out(&Additions::default(), AiCli::ClaudeCode, &[]);
    assert_eq!((none.plugin, none.instructions), (None, None));
    assert!(!stand.dir().exists(), "one that was reverted is gone");
}

#[test]
fn what_a_repository_has_by_the_name_is_left_out_and_reported() {
    let stand = Stand::new();
    stand.write(".claude/skills/tests/SKILL.md", "own");
    stand.write(".claude/hooks/guard.py", "own");
    stand.write(".mcp.json", r#"{"mcpServers": {"db": {"command": "own"}}}"#);
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(other.path().join(".claude/commands")).unwrap();
    std::fs::write(other.path().join(".claude/commands/lint.md"), "own").unwrap();
    let laid = stand.laid_out(&additions(), AiCli::ClaudeCode, &[other.path().into()]);
    let own = NotInEffectCause::Repository;
    assert_eq!(
        laid.not_in_effect,
        out(&[
            ("skill:lint", own),
            ("skill:tests", own),
            ("hook:guard", own),
            ("mcp_server:db", own)
        ])
    );
    let plugin = laid.plugin.unwrap();
    assert!(!plugin.join("skills").exists());
    assert!(read(&plugin.join("hooks/hooks.json"))["hooks"]
        .get("PreToolUse")
        .is_none());
    let servers = read(&plugin.join(".mcp.json"));
    assert_eq!(servers["mcpServers"].as_object().unwrap().len(), 1);
}

#[test]
fn another_cli_gets_no_addition_and_each_is_reported() {
    let stand = Stand::new();
    let laid = stand.laid_out(&additions(), AiCli::Codex, &[]);
    assert_eq!((laid.plugin, laid.instructions), (None, None));
    assert_eq!(laid.not_in_effect.len(), 8, "{:?}", laid.not_in_effect);
    let mut all = laid.not_in_effect.iter();
    assert!(all.all(|one| one.because == NotInEffectCause::Cli));
    assert_eq!(laid.not_in_effect[0].setting, "instructions");
    assert!(!stand.dir().exists());
}

/// The orchestrator and the listener refuse it before; the daemon does not trust the file.
#[test]
fn what_no_addition_can_be_is_left_out() {
    let stand = Stand::new();
    let mut additions = additions();
    let allows = "---\nallowed-tools: Bash\n---\n".to_owned();
    additions.skills = [("../x".to_owned(), String::new()), ("a".to_owned(), allows)].into();
    let laid = stand.laid_out(&additions, AiCli::ClaudeCode, &[]);
    let unknown = NotInEffectCause::Unknown;
    assert_eq!(
        laid.not_in_effect,
        out(&[("skill:../x", unknown), ("skill:a", unknown)])
    );
    assert!(!laid.plugin.unwrap().join("skills").exists());
    // Nothing can be written: the session starts without them.
    std::fs::remove_dir_all(stand.data.path().join("additions")).unwrap();
    std::fs::write(stand.data.path().join("additions"), "a file").unwrap();
    let laid = stand.laid_out(&additions, AiCli::ClaudeCode, &[]);
    assert_eq!((laid.plugin, laid.instructions.is_some()), (None, true));
    assert_eq!(laid.not_in_effect.len(), 7);
}

fn guarded(command: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("hook.sh");
    std::fs::write(&file, command).unwrap();
    let mut guard = Command::new(DAEMON_BIN)
        .arg("hook-guard")
        .arg(&file)
        .env("CLAUDE_ENV_FILE", dir.path().join("env"))
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that does not read it closes it.
    let _ = guard
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"tool_name\": \"Bash\"}");
    guard.wait_with_output().unwrap()
}

#[test]
fn an_added_hook_can_block_and_ask_and_not_allow() {
    let blocked = guarded("read -r input; echo \"no: $input\" >&2; exit 2");
    assert_eq!(blocked.status.code(), Some(2));
    let said = String::from_utf8_lossy(&blocked.stderr).into_owned();
    assert_eq!(said, "no: {\"tool_name\": \"Bash\"}\n");
    let of = |decision: &str| {
        let output = json!({"hookSpecificOutput": {"hookEventName": "PreToolUse",
            "permissionDecision": decision}});
        let ran = guarded(&format!("echo '{output}'; exit 0"));
        assert_eq!(ran.status.code(), Some(0));
        String::from_utf8(ran.stdout).unwrap()
    };
    assert!(of("deny").contains("deny"));
    assert!(of("ask").contains("ask"));
    assert_eq!(of("allow"), "");
}

/// A hook that fails is an error to the CLI, no block, and one that cannot run too. No hook sets a
/// variable of the session: those are settings of their own (FR-022).
#[test]
fn a_hook_that_fails_blocks_nothing_and_sets_no_variable() {
    assert_eq!(guarded("exit 7").status.code(), Some(7));
    assert_eq!(guarded("kill -9 $$").status.code(), Some(1));
    assert_eq!(guarded("echo \"[$CLAUDE_ENV_FILE]\"").stdout, b"[]\n");
    let none = Command::new(DAEMON_BIN).arg("hook-guard").output().unwrap();
    assert_eq!(none.status.code(), Some(1));
    // What it says is read to the end also when it closes nothing itself.
    let long = guarded("i=0; while [ $i -lt 9000 ]; do echo 0123456789; i=$((i+1)); done");
    assert_eq!(long.stdout.len(), 9000 * 11);
}
