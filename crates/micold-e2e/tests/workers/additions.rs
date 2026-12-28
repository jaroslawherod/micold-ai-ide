//! The start-up script, a variable and the harness additions of a project's workers (#2996, FR-035: *Delivery 2* of
//! specs/2996-coordinator-worker-tuning/quickstart.md), on kind with the pinned CLI, as far as a session shows them without a turn
//! of a model (research R12): the CLI here is signed out.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use micold_e2e::fleet::daemons::{logs, terminate};
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::{binding_files_in, on_daemon};
use serde_json::{json, Value};

use crate::crew::Crew;
use crate::proposals::Tuned;
use crate::rows::{is_back, restarts, RESUMED, STARTS};
use crate::support::{claude_sessions_lock, Api, IDENTITY};
use crate::tuning::LEFT_ALONE;

/// How long the CLI may take to load what it was started with, and the daemon to report it.
const LOADED: Duration = Duration::from_secs(60);
const INSTRUCTIONS: &str = "Name the ticket in each commit.";
/// Writes a line for each run: whether a session's CLI runs already, and the variable. The brackets keep it from finding itself.
const SCRIPT: &str = "sleep 2\n\
    if grep -qzx -e '--mcp-confi[g]' /proc/[0-9]*/cmdline 2>/dev/null; then when=late; else when=first; fi\n\
    echo \"$when $E2E_MODE\" >>\"$HOME/script-runs\"\n";
/// What the added hook and server leave in the home of the daemon, and what those of the repository and its `CLAUDE.md` leave.
const ADDED: [&str; 2] = ["added-hook", "added-server"];
const OWN: [&str; 3] = ["own-hook", "own-server", "own-instructions"];

/// Commits what a repository can have of its own: a skill, one by the name of an added one, the variable, a hook, a server that it
/// lets start, and a `CLAUDE.md`, of which the CLI tells a hook when it has read it.
fn of_the_repository() -> String {
    let begins = json!([{"hooks": [{"type": "command", "command": leaves("own-hook")}]}]);
    let read = r#"grep -qF "\"file_path\":\"$PWD/CLAUDE.md\"" && "#;
    let read = format!("{read}{}", leaves("own-instructions"));
    let settings = json!({"env": {"E2E_MODE": "repository"}, "enableAllProjectMcpServers": true, "hooks": {
        "SessionStart": begins,
        "InstructionsLoaded": [{"hooks": [{"type": "command", "command": read}]}],
    }});
    let server = format!("{}; cat >/dev/null", leaves("own-server"));
    let server = json!({"mcpServers": {"own": {"command": "/bin/sh", "args": ["-c", server]}}});
    format!(
        "mkdir -p .claude/skills/own .claude/skills/lint && \
         printf -- '---\\ndescription: own\\n---\\nx\\n' | tee .claude/skills/own/SKILL.md >.claude/skills/lint/SKILL.md && \
         printf '%s' '{settings}' >.claude/settings.json && printf '%s' '{server}' >.mcp.json && \
         echo 'Run the linter.' >CLAUDE.md && git add .claude .mcp.json CLAUDE.md && \
         git -c user.name=e2e -c user.email=e2e@example.invalid commit -qm own && echo made"
    )
}

/// A command that leaves `mark` in the home of the daemon.
fn leaves(mark: &str) -> String {
    format!("echo here >\"$HOME/{mark}\"")
}

/// The settings that the test confirms, the script first.
fn wanted() -> Vec<(&'static str, String)> {
    let command = json!({"type": "command", "command": leaves("added-hook"), "timeout": 20});
    let hook = json!({"hooks": {"SessionStart": [{"hooks": [command]}]}});
    let server = format!("{}; cat >/dev/null", leaves("added-server"));
    let server = json!({"command": "/bin/sh", "args": ["-c", server]});
    let skill = |about: &str| format!("---\ndescription: {about}\n---\nRun mise.\n");
    vec![
        ("startup_script", SCRIPT.to_owned()),
        ("env:E2E_MODE", "added".to_owned()),
        ("instructions", INSTRUCTIONS.to_owned()),
        ("skill:run-tests", skill("How the tests run")),
        ("skill:lint", skill("How the lint runs")),
        ("hook:begin", hook.to_string()),
        ("mcp_server:db", server.to_string()),
    ]
}

/// The names of the commands and skills in the one session on `daemon`, which the CLI answers to `initialize`, once `name` is one of
/// them.
fn commands(crew: &Crew<'_>, daemon: &str, name: &str) -> BTreeSet<String> {
    let cluster = &crew.api.cluster;
    // The file is named after the session.
    let binding = binding_files_in(cluster, daemon).remove(0);
    let session = Path::new(&binding).file_stem().and_then(|s| s.to_str());
    // The client API's id of a project begins with its daemon.
    let project = format!("{daemon}:{IDENTITY}");
    let open = json!({"type": "open_transcript", "daemon": daemon, "project": project,
        "session": session});
    let last = RefCell::new("no connection".to_owned());
    let saw = || {
        let log = logs(cluster, daemon, false).unwrap_or_else(|e| format!("unavailable: {e}"));
        let from = log.lines().count().saturating_sub(40);
        let log: Vec<&str> = log.lines().skip(from).collect();
        format!(
            "the last reply to {open}: {}\n--- {daemon} log (tail) ---\n{}",
            last.borrow(),
            log.join("\n")
        )
    };
    let what = format!("the skill {name} on {daemon}");
    crew.api.until_explained(&what, LOADED, saw, || {
        let reply = crew.api.try_connect()?.ask(open.clone());
        *last.borrow_mut() = format!("{reply:?}");
        let opened = reply.ok()?;
        let all = opened["commands"].as_array()?.iter();
        let names: BTreeSet<String> = all
            .filter_map(|one| one["name"].as_str().map(str::to_owned))
            .collect();
        names.contains(name).then_some(names)
    })
}

/// What the script left on `daemon`, a line for each run.
fn runs(crew: &Crew<'_>, daemon: &str) -> Vec<String> {
    let said = on_daemon(
        &crew.api.cluster,
        daemon,
        "cat \"$HOME/script-runs\" 2>/dev/null",
    );
    said.lines().map(str::to_owned).collect()
}

/// The settings of `unit` that are not in effect.
fn not_in_effect(crew: &Crew<'_>, unit: &str) -> BTreeSet<String> {
    let shown = crew.diagnostics(unit);
    let all = shown["settings"].as_array().expect("its settings").iter();
    all.filter(|one| one["mark"] == "not_in_effect")
        .filter_map(|one| one["setting"].as_str().map(str::to_owned))
        .collect()
}

/// Waits until each of `marks` is in the home of `daemon`.
fn left(crew: &Crew<'_>, daemon: &str, marks: &[&str]) {
    for mark in marks {
        let look = format!("cat \"$HOME/{mark}\" 2>/dev/null");
        crew.api.until(mark, LOADED, || {
            (on_daemon(&crew.api.cluster, daemon, &look).trim() == "here").then_some(())
        });
    }
}

/// The one session on `daemon` has the variable, the instructions, the hook and the server, and its worktree has no file of them.
fn has_what_was_confirmed(crew: &Crew<'_>, daemon: &str) {
    left(crew, daemon, &ADDED);
    let environment = crew.in_worktree(daemon, "tr '\\0' '\\n' <$p/environ");
    assert!(environment.lines().any(|line| line == "E2E_MODE=added"));
    let arguments = crew.in_worktree(daemon, "tr '\\0' '\\n' <$p/cmdline");
    let given = arguments.split("--append-system-prompt\n").nth(1);
    let given = given.unwrap_or_else(|| panic!("no instructions: {arguments}"));
    assert!(given.contains(INSTRUCTIONS), "{arguments}");
    let changed = crew.in_worktree(daemon, "git status --porcelain; echo end");
    assert_eq!(changed.trim(), "end", "the worktree is clean");
}

/// T093 and T097, US5.2, US5.3, US6.1 and US6.2: nothing changes before the user confirms. The next worker's script then runs before its
/// session, and again when its container starts again in the same pod; its session has the variable and each addition beside what
/// its repository has. A script that fails stops no session and is told once, and a skill that was taken back is not in the
/// next worker.
#[test]
fn a1_a_worker_has_what_was_confirmed_beside_what_its_repository_has() {
    let Some(cluster) = cluster_or_skip("workers::a1") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    // Takes the project's values away at its end.
    let _tuned = Tuned::with_largest(&api, &cluster, "3Gi");
    let crew = Crew::start(&api, "e2e-a1");
    api.until("the coordinator's pod", LOADED, || crew.pod(&crew.daemon));

    let before = crew.in_the_cluster();
    let propose = |(setting, value): (&str, String)| {
        crew.propose(json!({"setting": setting, "value": value}))
    };
    let made: Vec<Value> = wanted().into_iter().map(propose).collect();
    assert_eq!(crew.asked().len(), made.len());
    std::thread::sleep(LEFT_ALONE);
    assert_eq!(crew.in_the_cluster(), before, "before the user confirmed");
    made.iter().for_each(|made| crew.confirm(made));

    let (unit, first) = crew.run_task(&crew.enqueue("one"), STARTS);
    assert_eq!(runs(&crew, &first), ["first added"]);
    let known = commands(&crew, &first, "project-additions:run-tests");
    assert!(known.contains("project-additions:lint"), "{known:?}");
    has_what_was_confirmed(&crew, &first);
    api.until("the end of the script told", LOADED, || {
        (crew.diagnostics(&unit)["startup_script"]["result"] == "ok").then_some(())
    });
    assert_eq!(not_in_effect(&crew, &unit), BTreeSet::new());

    // The container starts again in the same pod, over a commit with what a repository has of its own.
    let talk = crew.conversation(&first);
    let own = crew.in_worktree(&first, &of_the_repository());
    assert!(own.contains("made"), "{own}");
    // The home outlives the container, so what the first start left there is no proof of the second.
    let forget = format!("cd \"$HOME\" && rm -f {} && ls", ADDED.join(" "));
    let there = on_daemon(&cluster, &first, &forget);
    let stale = |mark: &&str| there.lines().any(|line| line == *mark);
    assert!(there.contains("script-runs"), "{there}");
    assert!(!ADDED.iter().chain(&OWN).any(stale), "{there}");
    let pod = crew.pod(&first).expect("the worker's pod");
    terminate(&cluster, &first);
    api.until("the session after a restart", RESUMED, || {
        (restarts(&crew, &first) > 0 && is_back(&crew, &first, &talk)).then_some(())
    });
    assert_eq!(runs(&crew, &first), ["first added", "first added"]);
    api.until("its pod", LOADED, || {
        (crew.pod(&first)? == pod).then_some(())
    });
    let known = commands(&crew, &first, "own");
    assert!(known.contains("lint"), "the repository's: {known:?}");
    assert!(
        known.contains("project-additions:run-tests"),
        "beside it: {known:?}"
    );
    assert!(!known.contains("project-additions:lint"), "{known:?}");
    // The hook, the server and the instructions of both, in the session that came back.
    left(&crew, &first, &OWN);
    has_what_was_confirmed(&crew, &first);
    let of_repository = BTreeSet::from(["env:E2E_MODE".to_owned(), "skill:lint".to_owned()]);
    api.until("what the repository sets itself", LOADED, || {
        (not_in_effect(&crew, &unit) == of_repository).then_some(())
    });

    fails_and_is_taken_back(&crew);
}

/// A second worker, after a script that fails was confirmed and the skill `run-tests` was reverted.
fn fails_and_is_taken_back(crew: &Crew<'_>) {
    let api = crew.api;
    let mut changes = crew.changes().into_iter();
    let skill = changes.find(|c| c["setting"] == "skill:run-tests");
    crew.revert(&skill.expect("the change of the skill")["id"]);
    let failing = json!({"setting": "startup_script", "value": "echo no such tool\nexit 3\n"});
    crew.confirm(&crew.propose(failing));
    assert_eq!(crew.events("worker_script_failed"), 0);

    let (unit, second) = crew.run_task(&crew.enqueue("two"), STARTS);
    let shown = api.until("the failure in its diagnostics", LOADED, || {
        let shown = crew.diagnostics(&unit)["startup_script"].clone();
        shown["result"].is_string().then_some(shown)
    });
    assert_eq!(
        (&shown["result"], &shown["exit_code"]),
        (&json!("failed"), &json!(3)),
        "{shown}"
    );
    assert!(shown["tail"].to_string().contains("no such tool"));
    api.until("the coordinator told", LOADED, || {
        (crew.events("worker_script_failed") > 0).then_some(())
    });
    let known = commands(crew, &second, "project-additions:lint");
    assert!(
        !known.contains("project-additions:run-tests"),
        "it was taken back: {known:?}"
    );
    has_what_was_confirmed(crew, &second);
    std::thread::sleep(LEFT_ALONE);
    assert_eq!(crew.events("worker_script_failed"), 1, "told once");
}
