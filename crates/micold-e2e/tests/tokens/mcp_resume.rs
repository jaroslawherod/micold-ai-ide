//! A session an agent started in a child worktree has its project's token after a daemon restart
//! (#2626). The agent's session shares its location's task in the daemon's memory only (BUG-2222),
//! and a restarted daemon is handed back the orchestrator's location tasks, not those shares: the
//! resumed child had no task socket, so its `gh` and git had no credential. A Claude Code session of
//! a project mapped to a token creates a worktree session through the micold tools; the daemon
//! restarts; the resumed child's own environment names the task socket and `git ls-remote` of the
//! project's private repository, run with it, reaches the fake GitHub with the project's token.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::json;

use crate::mcp_structured::listed;
use crate::relay::{
    binding_files, default_location, in_daemon, session_environments, start_session, Ending,
};
use crate::resume::{git_token_of_session_in, seed_script, DATA, IDENTITY, OWN, TASK_SOCK, URL};
use crate::support::tools_of;
use crate::support::{
    claude_sessions_lock, cloned_project, forget_tokens_of, map_project, ok, ready, restart_daemon,
    token_id, Api, DAEMONS,
};

/// The cwd of a session in a worktree an agent made under the project root.
const CHILD: &str = "*/.claude/worktrees/*";

/// The environment of the AI CLI running in a child worktree; empty while there is none.
const CHILD_ENVIRONMENT: &str = r#"
for p in /proc/[0-9]*; do
  if tr '\0' '\n' <$p/cmdline 2>/dev/null | grep -qx -e '--mcp-config'; then
    case "$(readlink $p/cwd)" in */.claude/worktrees/*) tr '\0' '\n' <$p/environ ;; esac
  fi
done
"#;

#[test]
fn a_child_worktree_session_resumed_after_a_daemon_restart_gets_its_projects_token() {
    let Some(cluster) = cluster_or_skip("tokens::stateless::child_worktree") else {
        return;
    };
    let _alone = claude_sessions_lock();
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));
    forget_tokens_of(&api, &mut ws, "initech");
    let list = ok(
        ws.ask(json!({"type":"add_github_token","name":"initech","value":OWN,"owner":"initech"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let project = cloned_project(&api, &mut ws, daemon, URL);
    map_project(&mut ws, IDENTITY, &token_id(&list, "initech"));
    let location = default_location(&api, &project);
    let root = start_session(&mut ws, daemon, &project, &location);
    // Ends the child too (the restart resumes it with its id) so no later test finds it running.
    let mut ending = Ending {
        api: &api,
        daemon,
        sessions: vec![root],
    };
    let files = api.until("the root session's AI CLI", Duration::from_secs(60), || {
        let files = binding_files(&cluster);
        (!files.is_empty()).then_some(files)
    });

    // The root session creates the child's worktree and session, as its MCP client would.
    let (tools, _forward) = tools_of(&cluster, &api, &files[0]);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let made = tools.call(
        "create_worktree",
        json!({"branch": format!("resume-{stamp}"), "ai_cli": "claude_code"}),
    );
    let mcp_id = made["session"].as_str().expect("a session id");
    let child_id = listed(&api, mcp_id).0;
    let record = format!("{}/sessions/{child_id}.json", *DATA);
    ending.sessions.push(child_id);
    api.until("the child's AI CLI", Duration::from_secs(60), || {
        in_daemon(&cluster, CHILD_ENVIRONMENT)
            .contains(TASK_SOCK)
            .then_some(())
    });
    api.until(
        "the daemon to record the child as running",
        Duration::from_secs(60),
        || {
            let found = in_daemon(
                &cluster,
                &format!("grep -l '\"was_running\": *true' {record}"),
            );
            (!found.trim().is_empty()).then_some(())
        },
    );
    let seeded = in_daemon(&cluster, &seed_script(CHILD, &record));
    assert!(seeded.trim().ends_with(".jsonl"), "seeded: {seeded:?}");

    // The daemon restarts; its sessions die with it, and it resumes the child on its own.
    restart_daemon(&api, daemon);
    let environment = api.until(
        "the daemon to resume the child",
        Duration::from_secs(180),
        || Some(in_daemon(&cluster, CHILD_ENVIRONMENT)).filter(|e| !e.trim().is_empty()),
    );
    assert!(
        environment.contains(TASK_SOCK),
        "the resumed child has no task socket (no token): {}",
        api.diagnostics()
    );
    assert!(
        !session_environments(&cluster).contains(OWN),
        "the token value is in a session's environment"
    );
    assert_eq!(git_token_of_session_in(&api, &cluster, CHILD), OWN);
}
