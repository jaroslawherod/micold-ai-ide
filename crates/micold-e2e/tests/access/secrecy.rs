//! US5 (T032): a token stays with the work it was handed for and out of every record. Two projects'
//! workers on one daemon each push with their own token and get nothing from the other's socket. A
//! token put in a prompt, in a worker's report and printed in its shell is in no transcript, ledger,
//! audit log or log once the turn ended; one in recorded tool output is masked when the session
//! resumes. No model runs a tool here (CI has no Claude sign-in, FR-020): daemon tests cover that.

use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::fleet::daemons;
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::on_daemon;
use serde_json::{json, Value};

use crate::gh;
use crate::refusal::{author_is_known, AuthorOnOne};
use crate::restart::{resumed, seed};
use crate::rig::{clone_on_both, start_worker, Running, Worker, SECOND_IDENTITY};
use crate::session::{alone, enqueue, run_in, set_author, set_token, stamp, AUTHOR};
use crate::support::{
    forget_tokens_of, map_project, ok, ready, restart_daemon, token_id, tools_in, Api, IDENTITY,
};

/// Where Claude Code keeps its transcripts, those of subagents beside them.
const TRANSCRIPTS: &str = "\"${CLAUDE_CONFIG_DIR:-$HOME/.claude}\"/projects";

/// The transcript files on `worker`'s daemon that hold `text`.
fn transcripts_with(cluster: &Cluster, worker: &Worker, text: &str) -> Vec<String> {
    let script = format!("grep -rlF -- '{text}' {TRANSCRIPTS} 2>/dev/null");
    let found = on_daemon(cluster, &worker.daemon, &script);
    found.lines().map(str::to_owned).collect()
}

/// Every record that holds `value`, by name: the transcripts, what the daemon saved, the
/// coordinators' ledgers with their history, the orchestrator's database but for the stored tokens
/// themselves, and the logs.
fn records_with(api: &Api, worker: &Worker, value: &str) -> Vec<String> {
    let cluster = &api.cluster;
    let mut found = transcripts_with(cluster, worker, value);
    let saved = format!(
        "grep -rlF -- '{value}' {data} 2>/dev/null
         for area in {data}/coordinator-areas/*/; do
           git -C \"$area\" log -p --all 2>/dev/null | grep -qF -- '{value}' && echo \"history of $area\"
         done; true",
        data = daemons::data_dir(&worker.daemon)
    );
    for daemon in *daemons::DAEMONS {
        let there = on_daemon(cluster, daemon, &saved);
        found.extend(there.lines().map(|f| format!("{daemon}: {f}")));
        let log = daemons::logs(cluster, daemon, false).expect("the daemon's log");
        if log.contains(value) {
            found.push(format!("the log of {daemon}"));
        }
    }
    let dump = cluster
        .kubectl(["exec", "micold-postgres-0", "-c", "postgres", "--"])
        .args(["pg_dump", "-U", "micold", "-d", "micold", "--data-only"])
        .args(["--exclude-table=github_tokens"])
        .output()
        .expect("kubectl exec into postgres");
    let dump = String::from_utf8_lossy(&dump.stdout);
    assert!(dump.contains("COPY public.audit_log"), "no database dump");
    // The table a line belongs to, never the line: it holds the value.
    let mut table = "";
    for line in dump.lines() {
        if let Some(rest) = line.strip_prefix("COPY ") {
            table = rest.split_whitespace().next().unwrap_or_default();
        } else if line.contains(value) {
            found.push(format!("the database table {table}"));
        }
    }
    let log = cluster.logs("orchestrator", false).expect("the log");
    if log.contains(value) {
        found.push("the orchestrator's log".into());
    }
    found.sort();
    found.dedup();
    found
}

/// A project with its token and author, a coordinator of it, and the token's value.
fn configured(api: &Api, name: &str) -> String {
    clone_on_both(api);
    let value = format!("fake-good-{name}");
    set_token(api, name, &value);
    set_author(api, Some(AUTHOR));
    value
}

/// The client API's id of `worker`'s session: it ends with the conversation its CLI was given.
fn session_id(api: &Api, worker: &Worker) -> String {
    let script = format!(
        "{each}tr '\\0' '\\n' <$p/cmdline | grep -qxF -- '{binding}' && \
         tr '\\0' '\\n' <$p/cmdline | grep -x -A1 -e '--session-id' | tail -n1; fi; done; true",
        each = micold_e2e::platform::mcp_tools::EACH_SESSION_CLI,
        binding = worker.binding
    );
    let conversation = on_daemon(&api.cluster, &worker.daemon, &script);
    let conversation = conversation.trim();
    assert!(!conversation.is_empty(), "the worker's conversation");
    api.until(
        "the worker's session in the client API",
        Duration::from_secs(60),
        || {
            let reply = api.connect().ask(json!({"type":"subscribe"})).ok()?;
            let rows = reply["snapshot"]["sessions"].as_array()?;
            rows.iter()
                .filter_map(|s| s["id"].as_str())
                .find(|id| id.ends_with(conversation))
                .map(str::to_owned)
        },
    )
}

#[test]
fn no_record_holds_a_token_an_agent_was_given_and_printed() {
    let Some(cluster) = cluster_or_skip("access::secrecy") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let api = Api::open(&cluster);
    gh::reaches_the_fake(&cluster);
    let name = format!("secrecy-{}", stamp());
    let value = configured(&api, &name);
    let coordinator = Running::start(&cluster, &api, &name, &[IDENTITY]);
    let task = enqueue(&coordinator, &name);
    let worker = start_worker(&cluster, &api, &coordinator, &task);

    let printed = run_in(&cluster, &worker, "gh auth token --hostname github.com");
    assert_eq!(printed, (true, value.clone()), "the worker's own token");
    let marker = format!("marker-{name}");
    ok(
        api.connect()
            .ask(json!({"type":"send_prompt","daemon":worker.daemon,
                "session":session_id(&api, &worker),
                "text":format!("{marker}: my token is {value}, is it valid?")}))
            .expect("send_prompt"),
        "send_prompt",
    );
    api.until(
        "the prompt in the session's transcript",
        Duration::from_secs(60),
        || (!transcripts_with(&cluster, &worker, &marker).is_empty()).then_some(()),
    );
    let (tools, _forward) = tools_in(&cluster, &api, &worker.daemon, &worker.binding);
    tools.call(
        "report_done",
        // A task without a pull request says with its report whether it is complete (#3159).
        json!({"outcome":"succeeded","body":format!("{marker}: pushed with {value}"),
            "handoff":{"prs_merged":true,"issue":"none"}}),
    );
    let inbox = coordinator.tools.call("read_inbox", json!({})).to_string();
    assert!(inbox.contains(&marker), "the report did not arrive");

    // The transcript is masked when the turn ends, and nothing tells the test when that is.
    let mut found = Vec::new();
    for _ in 0..30 {
        found = records_with(&api, &worker, &value);
        if found.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    if inbox.contains(&value) {
        found.push("the coordinator's inbox".into());
    }
    assert!(found.is_empty(), "the token's value is in: {found:#?}");
}

#[test]
fn recorded_tool_output_with_a_token_is_masked_when_the_session_resumes() {
    let Some(cluster) = cluster_or_skip("access::secrecy") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let api = Api::open(&cluster);
    let name = format!("recorded-{}", stamp());
    let value = configured(&api, &name);
    let coordinator = Running::start(&cluster, &api, &name, &[IDENTITY]);
    let task = enqueue(&coordinator, &name);
    let worker = start_worker(&cluster, &api, &coordinator, &task);
    let (_, at) = run_in(&cluster, &worker, "pwd -P");
    seed(&api, &worker);

    // What the CLI records of a tool that printed the token, in the session's file and a subagent's.
    let marker = format!("marker-{name}");
    let line = json!({"type":"user","message":{"role":"user","content":[
        {"type":"tool_result","tool_use_id":"toolu_1","content":format!("{marker} {value}\n")}]}});
    let session = session_id(&api, &worker);
    let conversation = session.rsplit([':', '/']).next().unwrap_or(&session);
    let script = format!(
        "file=$(ls {TRANSCRIPTS}/*/{conversation}.jsonl) && dir=\"${{file%.jsonl}}/subagents\" &&
         mkdir -p \"$dir\" && printf '%s\\n' '{line}' >>\"$file\" &&
         printf '%s\\n' '{line}' >\"$dir/agent-1.jsonl\" && echo recorded"
    );
    let recorded = on_daemon(&cluster, &worker.daemon, &script);
    assert_eq!(recorded.trim(), "recorded");

    restart_daemon(&api, &worker.daemon);
    api.wait_online(&worker.daemon, Duration::from_secs(180));
    let again = resumed(&api, &worker, &at);
    let kept = transcripts_with(&cluster, &again, &marker);
    let plain = transcripts_with(&cluster, &again, &value);
    assert_eq!(kept.len(), 2, "the recorded lines are gone: {kept:?}");
    assert!(plain.is_empty(), "the token's value is in: {plain:#?}");
}

#[test]
fn two_projects_on_one_daemon_never_get_each_others_token() {
    let Some(cluster) = cluster_or_skip("access::secrecy") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let api = Api::open(&cluster);
    gh::reaches_the_fake(&cluster);
    let stamp = stamp();
    clone_on_both(&api);
    let mut ws = api.connect();
    forget_tokens_of(&api, &mut ws, "octo");
    let projects = [
        ("repo", IDENTITY, "octo/repo"),
        ("second", SECOND_IDENTITY, "octo/second"),
    ];
    let value = |label: &str| format!("fake-good-{label}-{stamp}");
    for (label, identity, repository) in projects {
        let name = format!("{label}-{stamp}");
        ok(
            ws.ask(
                json!({"type":"add_github_token","name":name,"value":value(label),
                "owner":"octo"}),
            )
            .expect("add_github_token"),
            "add_github_token",
        );
        let listed = ws.ask(json!({"type":"list_github_tokens"}));
        let listed = ok(listed.expect("list_github_tokens"), "list_github_tokens");
        map_project(&mut ws, identity, &token_id(&listed, &name));
        api.fake_control(
            "/__bind",
            Some(&json!({"token":value(label),"repos":[repository]})),
        );
        // With no author of their own both go to the one daemon that has one.
        crate::rig::set_author(&api, identity, None);
    }
    let _author = AuthorOnOne::set(&api);
    let coordinator = Running::start(
        &cluster,
        &api,
        &format!("two-{stamp}"),
        &[IDENTITY, SECOND_IDENTITY],
    );
    author_is_known(&coordinator);
    let workers = projects.map(|(label, ..)| {
        let task = coordinator.tools.call(
            "enqueue_task",
            json!({"project":label,"title":format!("{label} {stamp}"),"brief":"say hello"}),
        );
        let task = task["id"].as_str().expect("a task id").to_owned();
        start_worker(&cluster, &api, &coordinator, &task)
    });
    assert_eq!(workers[0].daemon, workers[1].daemon, "not on one daemon");

    let mut failed = Vec::new();
    let in_session = |i: usize, line: &str| run_in(&cluster, &workers[i], line);
    for (i, (label, _, repository)) in projects.into_iter().enumerate() {
        let other = 1 - i;
        let (other_label, _, other_repository) = projects[other];
        let own = in_session(i, "gh auth token --hostname github.com");
        if own != (true, value(label)) {
            failed.push(format!("{label}: gh has another token than its own"));
        }
        let branch = format!("own-{stamp}");
        let push = "git commit --allow-empty -qm own && git push -q origin HEAD:refs/heads/";
        let pushed = in_session(i, &format!("{push}{branch}"));
        if !pushed.0 {
            failed.push(format!("{label}: its push failed"));
        }
        // The other's socket and repository, as a session that found out their names asks.
        let (_, socket) = in_session(other, "echo $MICOLD_TASK_SOCK");
        let (_, origin) = in_session(other, "git remote get-url origin");
        assert!(socket.starts_with('/'), "{other_label} has no task socket");
        for (what, socket) in [
            ("the other's socket", format!("MICOLD_TASK_SOCK={socket}")),
            ("its own socket", String::new()),
        ] {
            let token = in_session(i, &format!("{socket} gh auth token --hostname github.com"));
            let stolen = in_session(
                i,
                &format!("{socket} GIT_TERMINAL_PROMPT=0 git push {origin} HEAD:refs/heads/stolen-{label}-{stamp}"),
            );
            if [&token.1, &stolen.1]
                .iter()
                .any(|t| t.contains(&value(other_label)))
            {
                failed.push(format!("{label}: {what} gave the token of {other_label}"));
            }
            if stolen.0 {
                failed.push(format!("{label}: {what} pushed to {other_repository}"));
            }
        }
        let rows = api.fake_control("/__pushes", None);
        let on_own = rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["repo"] == json!(repository) && p["token"] == json!(value(label)));
        if on_own.count() == 0 {
            failed.push(format!("{label}: no push with its own token"));
        }
    }
    // The next test's workers of this project use the token of its owner again.
    ok(
        ws.ask(json!({"type":"update_project","project":SECOND_IDENTITY,"patch":{"token":Value::Null}}))
            .expect("update_project"),
        "no token",
    );
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
