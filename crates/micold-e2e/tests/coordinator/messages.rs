//! #2778 M3 (T034, US8, FR-030 to FR-039): a worker and its coordinator message through the
//! orchestrator as their MCP clients would. The worker asks; the coordinator reads it once,
//! escalates it, and the user answers over the client API; the asker reads the answer once, and a
//! second answer is refused `already_answered` naming the first. A replayed ask keeps its id; the
//! same id with other input is `request_mismatch`. `report_done` reaches the coordinator; deleting
//! the worker closes its open question `asker gone`. No result names a daemon. The restart cases
//! (kept, not redelivered) run on the SQL store in `crates/micold-orchestrator/tests/orchestrator/`.

use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::fleet::cluster::PortForward;
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::{binding_files, Tools};
use serde_json::{json, Value};

use crate::rig::{assert_no_daemon_names, end_workers, placed_on, ready_on_both, refusal, Running};
use crate::support::{claude_sessions_lock, tools_of, Api, DAEMONS, IDENTITY};

/// A worker of `coordinator` whose session runs on the daemon this suite can read the binding
/// files of, with its tool server; and the worker's ref.
///
/// The tool takes no daemon (FR-007): placement picks the least loaded, ties by id. The coordinator
/// runs on the first daemon, so the first start lands on the second; that worker is kept running
/// until one lands on the first (its load then ties or passes the first's, and the tie goes to the
/// first), and only then ended, so its load does not skew a later case's placement. Ending it at
/// once put the second daemon back to the lighter one and every start landed there.
pub(crate) fn worker_on_first_daemon(
    cluster: &micold_e2e::fleet::cluster::Cluster,
    api: &Api,
    coordinator: &Running<'_>,
    stamp: u64,
) -> (Tools, PortForward, String) {
    let mut elsewhere: Vec<String> = Vec::new();
    let mut landed: Vec<(String, &str)> = Vec::new();
    for n in 0..6 {
        let before: BTreeSet<String> = binding_files(cluster).into_iter().collect();
        let branch = format!("msg-{n}-{stamp}");
        let made = coordinator
            .tools
            .call("create_worktree", json!({"project":"repo","branch":branch}));
        let unit = made["ref"].as_str().expect("a ref").to_owned();
        let daemon = api.until(
            "the worker's location in the client API",
            Duration::from_secs(30),
            || placed_on(api, &branch),
        );
        landed.push((branch, daemon));
        if daemon != DAEMONS[0] {
            elsewhere.push(unit);
            continue;
        }
        let file = api.until(
            "the worker's MCP binding file on the first daemon",
            Duration::from_secs(60),
            || {
                binding_files(cluster)
                    .into_iter()
                    .find(|f| !before.contains(f))
            },
        );
        end_workers(coordinator, &elsewhere);
        let (tools, forward) = tools_of(cluster, api, &file);
        return (tools, forward, unit);
    }
    end_workers(coordinator, &elsewhere);
    panic!("no worker landed on the first daemon in six starts: {landed:?}");
}

fn questions(inbox: &Value) -> Vec<Value> {
    inbox["questions"].as_array().cloned().unwrap_or_default()
}

fn ids(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_question_is_answered_once_and_the_first_answer_wins() {
    let Some(cluster) = cluster_or_skip("coordinator::messages") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    ready_on_both(&api);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let coordinator = Running::start(&cluster, &api, &format!("msg-{stamp}"), &[IDENTITY]);
    let (worker, _forward, unit) = worker_on_first_daemon(&cluster, &api, &coordinator, stamp);

    // Role rows: a coordinator does not ask; a worker does not answer.
    let own = coordinator
        .tools
        .result("ask_coordinator", json!({"subject":"s","body":"b"}));
    assert_eq!(refusal(&own).0, "coordinator_ask", "{own}");
    let theirs = worker.result("answer_question", json!({"request_id":"x","text":"y"}));
    assert_eq!(refusal(&theirs).0, "worker_answer", "{theirs}");

    // The worker asks; a replay keeps the id; the same id with other input is refused.
    let request = format!("q-{stamp}");
    let ask = json!({"subject":"Which database?","body":"sqlite or postgres",
        "options":["sqlite","postgres"],"request_id":request});
    let asked = worker.call("ask_coordinator", ask.clone());
    assert_eq!(asked["request_id"], json!(request), "{asked}");
    let replayed = worker.call("ask_coordinator", ask);
    assert_eq!(replayed["request_id"], json!(request), "{replayed}");
    let mismatch = worker.result(
        "ask_coordinator",
        json!({"subject":"Other","body":"b","request_id":request}),
    );
    assert_eq!(refusal(&mismatch).0, "request_mismatch", "{mismatch}");

    // The coordinator reads it once: acknowledged, it is not listed again.
    let inbox = coordinator.tools.call("read_inbox", json!({}));
    assert_no_daemon_names("read_inbox", &inbox);
    let listed = questions(&inbox);
    assert_eq!(listed.len(), 1, "one question, not its replay: {inbox}");
    let acked = coordinator
        .tools
        .call("read_inbox", json!({"ack": ids(&listed)}));
    assert!(questions(&acked).is_empty(), "{acked}");

    // Escalated, the user answers over the client API; the coordinator's answer is then refused,
    // naming who answered first and what.
    coordinator
        .tools
        .call("escalate_question", json!({"request_id":request}));
    let answered = api
        .connect()
        .ask(json!({"type":"answer_question","request_id":request,"option":"postgres"}))
        .expect("answer_question");
    assert_eq!(answered["type"], "question", "{answered}");
    let late = coordinator.tools.result(
        "answer_question",
        json!({"request_id":request,"text":"sqlite"}),
    );
    let (code, message) = refusal(&late);
    assert_eq!(code, "already_answered", "{late}");
    assert!(message.contains("postgres"), "{message}");

    // The asker reads the answer once.
    let mail = api.until(
        "the answer in the worker's inbox",
        Duration::from_secs(30),
        || {
            let inbox = worker.call("read_inbox", json!({}));
            let answers = inbox["answers"].as_array().cloned().unwrap_or_default();
            (!answers.is_empty()).then_some(answers)
        },
    );
    assert_eq!(mail.len(), 1, "{mail:?}");
    assert!(mail[0].to_string().contains("postgres"), "{mail:?}");
    let again = worker.call("read_inbox", json!({"ack": ids(&mail)}));
    assert!(
        again["answers"].as_array().is_none_or(Vec::is_empty),
        "{again}"
    );

    // report_done reaches the coordinator, the unit stays its own until closed.
    let done = worker.call(
        "report_done",
        json!({"outcome":"succeeded","body":"migrated"}),
    );
    assert_no_daemon_names("report_done", &done);
    let inbox = coordinator.tools.call("read_inbox", json!({}));
    assert!(
        inbox["dones"].to_string().contains("migrated"),
        "the done is listed: {inbox}"
    );

    // A second question left open closes `asker gone` when the worker is deleted.
    let open = format!("q2-{stamp}");
    worker.call(
        "ask_coordinator",
        json!({"subject":"Still there?","body":"b","request_id":open}),
    );
    coordinator
        .tools
        .call("delete_worktree", json!({"ref":unit}));
    let closed = coordinator
        .tools
        .result("answer_question", json!({"request_id":open,"text":"yes"}));
    assert_eq!(refusal(&closed).0, "question_closed", "{closed}");
}
