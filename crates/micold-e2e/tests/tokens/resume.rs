//! A session the restarted daemon resumes gets its project's token (#2614). A stateless daemon holds
//! a location's token in memory only, and since #2479 it resumes the sessions it restores once its
//! project is listed again: the orchestrator has to hand the token back before that, or the session
//! starts with no GitHub credential. The test restarts the daemon under a running Claude Code
//! session (no model call) of a project mapped to a token, and proves from the resumed CLI's own
//! environment that it names its task socket and that `git ls-remote` of the project's private
//! repository, run with that environment, reaches the fake GitHub with the token.

use std::time::Duration;

use micold_e2e::env::cluster_or_skip;
use serde_json::json;

use crate::relay::{
    binding_files, default_location, in_daemon, session_environments, start_session, Ending,
};
use crate::support::{
    claude_sessions_lock, cloned_project, forget_tokens_of, map_project, ok, ready, restart_daemon,
    token_id, Api, DAEMONS,
};

pub(crate) const OWN: &str = "fake-good-initech-0123456789";
pub(crate) const IDENTITY: &str = "remote:github.com/initech/core";
pub(crate) const URL: &str = "https://github.com/initech/core";
pub(crate) static DATA: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| micold_e2e::daemons::data_dir(DAEMONS[0]));
pub(crate) const TASK_SOCK: &str = "MICOLD_TASK_SOCK=";

/// Leaves the conversation the CLI would have recorded for the newest session record, in the
/// provider's store on the data volume: a real CLI writes none before its first prompt, and a
/// session with no conversation is not resumed.
pub(crate) const SEED_CONVERSATION: &str = r#"
f=RECORD
id=$(basename "$f" .json)
conv=$(grep -o '"conversation": *"[^"]*"' "$f" | sed 's/.*"\([^"]*\)"$/\1/')
conv=${conv:-$id}
for p in /proc/[0-9]*; do
  if tr '\0' '\n' <$p/cmdline 2>/dev/null | grep -qx -e '--mcp-config'; then
    cwd=$(readlink $p/cwd)
    case "$cwd" in CWD) break ;; esac
  fi
done
key=$(printf %s "$cwd" | sed 's/[^A-Za-z0-9]/-/g')
dir="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/projects/$key"
mkdir -p "$dir"
printf '%s\n' '{"type":"user","message":{"role":"user","content":"hello"}}' >"$dir/$conv.jsonl"
echo "$dir/$conv.jsonl"
"#;

/// `git ls-remote` of the project's repository, run with the environment of the AI CLI the daemon
/// started: its credential helper answers from the session's task socket.
const LS_REMOTE: &str = r#"
for p in /proc/[0-9]*; do
  if tr '\0' '\n' <$p/cmdline 2>/dev/null | grep -qx -e '--mcp-config'; then
    case "$(readlink $p/cwd)" in CWD) ;; *) continue ;; esac
    xargs -0 sh -c 'exec env "$@" git ls-remote http://fake-github:8080/initech/core.git' sh <$p/environ
    break
  fi
done
"#;

#[test]
fn a_session_resumed_after_a_daemon_restart_gets_its_projects_token() {
    let Some(cluster) = cluster_or_skip("tokens::resume") else {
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
    // The migration test maps this project to a daemon's token and the mapping outlives it: the
    // mapping wins over the owner's token, so the project is mapped to its own.
    map_project(&mut ws, IDENTITY, &token_id(&list, "initech"));
    let location = default_location(&api, &project);
    let session = start_session(&mut ws, daemon, &project, &location);
    // Ends the resumed session too (it has this id): it must not be resumed by a later restart.
    let _ending = Ending {
        api: &api,
        daemon,
        sessions: vec![session],
    };
    api.until("the session's AI CLI", Duration::from_secs(60), || {
        (!binding_files(&cluster).is_empty()).then_some(())
    });
    assert!(
        session_environments(&cluster).contains(TASK_SOCK),
        "a session started by the orchestrator has its task socket"
    );
    api.until(
        "the daemon to record the session as running",
        Duration::from_secs(60),
        || {
            let found = in_daemon(
                &cluster,
                &format!("grep -l '\"was_running\": *true' {}/sessions/*.json", *DATA),
            );
            (!found.trim().is_empty()).then_some(())
        },
    );
    let seeded = in_daemon(&cluster, &seed_script(CORE, NEWEST_RECORD));
    assert!(seeded.trim().ends_with(".jsonl"), "seeded: {seeded:?}");

    // The daemon restarts; its sessions die with it. The orchestrator lists the project again, and
    // the daemon resumes the session on its own.
    restart_daemon(&api, daemon);
    api.until(
        "the daemon to resume the session",
        Duration::from_secs(180),
        || (!binding_files(&cluster).is_empty()).then_some(()),
    );
    let environment = session_environments(&cluster);
    assert!(
        environment.contains(TASK_SOCK),
        "the resumed session has no task socket (no token): {}",
        api.diagnostics()
    );
    assert!(
        !environment.contains(OWN),
        "the token value is in the session's environment"
    );

    // The credential helper of that environment gets the token from the task socket.
    assert_eq!(git_token_of_session(&api, &cluster), OWN);
}

/// The `case` pattern of the project root's cwd: the session this suite's resume tests look for.
pub(crate) const CORE: &str = "*/core";

/// The record [`SEED_CONVERSATION`] seeds when the suite has no session id: the newest one.
pub(crate) const NEWEST_RECORD: &str = "$(ls -t DATA/sessions/*.json | head -n1)";

/// [`SEED_CONVERSATION`] for the session whose cwd matches `cwd`, of the record `record` (a shell
/// word naming its file).
pub(crate) fn seed_script(cwd: &str, record: &str) -> String {
    SEED_CONVERSATION
        .replace("RECORD", record)
        .replace("DATA", &DATA)
        .replace("CWD", cwd)
}

/// [`git_token_of_session_in`] for the session in the project root.
pub(crate) fn git_token_of_session(api: &Api, cluster: &micold_e2e::cluster::Cluster) -> String {
    git_token_of_session_in(api, cluster, CORE)
}

/// Runs `git ls-remote` of `initech/core` with the environment of the running session's AI CLI
/// whose cwd matches `cwd`, and returns the token the fake GitHub saw on that request.
pub(crate) fn git_token_of_session_in(
    api: &Api,
    cluster: &micold_e2e::cluster::Cluster,
    cwd: &str,
) -> String {
    let before = api.git_tokens("initech/core").len();
    let refs = in_daemon(cluster, &LS_REMOTE.replace("CWD", cwd));
    assert!(refs.contains("refs/heads/"), "git ls-remote: {refs:?}");
    let used = api.git_tokens("initech/core");
    assert!(used.len() > before, "the fake saw no request: {used:?}");
    used.last().cloned().expect("a request")
}
