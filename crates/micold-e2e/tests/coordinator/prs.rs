//! #2778 M6 (T068, US11, FR-070 to FR-079): PR monitors on kind against the fake GitHub's scripted
//! PR state (`POST /__pr`, T072). A worker reports a PR and the coordinator watches the same one:
//! one monitor. CI turns failing: one durable message to the worker naming the failing check and
//! one notice to the coordinator, and nothing more while the state is unchanged; GitHub reads go
//! by PR, batched. A merge marks the unit ready to close within 30 s (the client API's child row
//! too) and the unit stays not `done`. Refusals: `unknown_repository`, `pr_watched_elsewhere` (a
//! second coordinator), `worker_pr`, `coordinator_report_pr`. No result names a daemon. The
//! restart reconcile, three-repository readiness, ended-session and token-notice cases run on the
//! SQL store in `crates/micold-daemon/tests/orchestrator/pr_monitors.rs`.

use std::time::Duration;

use micold_e2e::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::messages::worker_on_first_daemon;
use crate::support::{claude_sessions_lock, map_project, ok, token_id, Api, IDENTITY};
use crate::tools::{assert_no_daemon_names, clone_on_both, end_workers, refusal, Running};

/// The fake GitHub repository behind `IDENTITY`.
const REPO: &str = "octo/repo";

fn events(inbox: &Value, kind: &str) -> Vec<Value> {
    inbox["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.to_string().contains(kind))
        .collect()
}

fn script(api: &Api, number: u64, state: &str, checks: Value, head: &str) {
    api.fake_control(
        "/__pr",
        Some(
            &json!({"repo": REPO, "number": number, "state": state, "checks": checks,
            "head": head}),
        ),
    );
}

#[test]
fn one_monitor_per_pr_tells_each_party_once_and_a_merge_is_ready_to_close() {
    let Some(cluster) = cluster_or_skip("coordinator::prs") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    clone_on_both(&api);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    // A token the fake accepts, mapped to the project, so the poller reads the PR (FR-078).
    let mut ws = api.connect();
    let name = format!("prs-{stamp}");
    ok(
        ws.ask(
            json!({"type":"add_github_token","name":name,"value":format!("fake-good-prs-{stamp}"),
            "owner":"octo"}),
        )
        .expect("add_github_token"),
        "add_github_token",
    );
    let listed = ok(
        ws.ask(json!({"type":"list_github_tokens"}))
            .expect("list_github_tokens"),
        "list_github_tokens",
    );
    map_project(&mut ws, IDENTITY, &token_id(&listed, &name));

    let coordinator = Running::start(&cluster, &api, &format!("prs-{stamp}"), &[IDENTITY]);
    let (worker, _forward, unit) = worker_on_first_daemon(&cluster, &api, &coordinator, stamp);
    // A number no earlier run used on this fake.
    let number = 1000 + stamp % 100_000;
    script(
        &api,
        number,
        "OPEN",
        json!([{"name":"build","conclusion":"SUCCESS"}]),
        "h1",
    );

    // Role and repository refusals.
    let theirs = coordinator
        .tools
        .result("report_pr", json!({"number": number}));
    assert_eq!(refusal(&theirs).0, "coordinator_report_pr", "{theirs}");
    let mine = worker.result("list_prs", json!({}));
    assert_eq!(refusal(&mine).0, "worker_pr", "{mine}");
    let unknown = worker.result(
        "report_pr",
        json!({"number": number, "repository": "no-such-repository"}),
    );
    assert_eq!(refusal(&unknown).0, "unknown_repository", "{unknown}");

    // FR-070: the worker reports it and the coordinator watches it: one monitor, linked to the unit.
    let reported = worker.call("report_pr", json!({"number": number}));
    assert_no_daemon_names("report_pr", &reported);
    coordinator
        .tools
        .call("watch_pr", json!({"project": IDENTITY, "number": number}));
    let listed = coordinator.tools.call("list_prs", json!({}));
    assert_no_daemon_names("list_prs", &listed);
    let rows: Vec<&Value> = listed["prs"]
        .as_array()
        .expect("prs")
        .iter()
        .filter(|p| p["number"] == json!(number))
        .collect();
    assert_eq!(rows.len(), 1, "one monitor: {listed}");

    // FR-070: another coordinator cannot watch it.
    let other = Running::start(&cluster, &api, &format!("prs-other-{stamp}"), &[IDENTITY]);
    let elsewhere = other
        .tools
        .result("watch_pr", json!({"project": IDENTITY, "number": number}));
    assert_eq!(refusal(&elsewhere).0, "pr_watched_elsewhere", "{elsewhere}");
    drop(other);

    // The first read: passing, nothing sent.
    api.until("the PR read passing", Duration::from_secs(60), || {
        let got = coordinator
            .tools
            .call("get_pr", json!({"project": IDENTITY, "number": number}));
        (got["ci"] == json!("passing")).then_some(())
    });

    // FR-073: CI fails: one message to the worker naming the check, one notice to the coordinator.
    script(
        &api,
        number,
        "OPEN",
        json!([{"name":"build","conclusion":"FAILURE"}]),
        "h2",
    );
    let failed = api.until("ci_failed to the worker", Duration::from_secs(60), || {
        let inbox = worker.call("read_inbox", json!({}));
        let failed = events(&inbox, "ci_failed");
        (!failed.is_empty()).then_some(failed)
    });
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].to_string().contains("build"), "{failed:?}");
    assert_no_daemon_names("ci_failed", &failed[0]);
    let notice = api.until(
        "ci_failed to the coordinator",
        Duration::from_secs(30),
        || {
            let inbox = coordinator.tools.call("read_inbox", json!({}));
            let failed = events(&inbox, "ci_failed");
            (!failed.is_empty()).then_some(failed)
        },
    );
    assert_eq!(notice.len(), 1, "{notice:?}");

    // SC-011: the same failing state read again sends nothing; reads are batched by PR.
    let before = api.fake_control("/__pr_reads", None);
    std::thread::sleep(Duration::from_secs(25));
    let after = api.fake_control("/__pr_reads", None);
    let requests = after["requests"].as_u64().unwrap() - before["requests"].as_u64().unwrap();
    let prs = after["prs"].as_u64().unwrap() - before["prs"].as_u64().unwrap();
    assert!(requests >= 1, "the poller read again: {before} {after}");
    assert!(
        prs <= requests * 50,
        "at most 50 PRs per request: {before} {after}"
    );
    let inbox = worker.call("read_inbox", json!({}));
    assert_eq!(events(&inbox, "ci_failed").len(), 1, "not resent: {inbox}");

    // SC-012: merged; the unit is ready to close within 30 s, on the tool and the client API, and
    // not done until close_unit.
    script(
        &api,
        number,
        "MERGED",
        json!([{"name":"build","conclusion":"SUCCESS"}]),
        "h3",
    );
    let merged_at = std::time::Instant::now();
    {
        // On a timeout: the last get_pr, and list_children and list_prs on the client API and the
        // tool, so a red run names what was missing.
        let last = std::cell::RefCell::new(Value::Null);
        let client = std::cell::RefCell::new(&mut ws);
        let explain = || {
            let mut ws = client.borrow_mut();
            let children =
                ws.ask(json!({"type":"list_children","coordinator":coordinator.made.id}));
            let prs_of = ws.ask(json!({"type":"list_prs","coordinator":coordinator.made.id}));
            let listed = coordinator.tools.call("list_prs", json!({}));
            format!(
                "unit {unit}\nlast get_pr: {}\nlist_children: {children:?}\nlist_prs (client): \
                 {prs_of:?}\nlist_prs (tool): {listed}",
                last.borrow()
            )
        };
        api.until_explained(
            "ready to close after the merge",
            Duration::from_secs(40),
            explain,
            || {
                let got = coordinator
                    .tools
                    .call("get_pr", json!({"project": IDENTITY, "number": number}));
                let ready = got["units"].as_array().is_some_and(|u| {
                    u.iter()
                        .any(|l| l["unit"] == json!(unit) && l["ready_to_close"] == json!(true))
                });
                let done = got["state"] == json!("merged") && ready;
                *last.borrow_mut() = got;
                done.then_some(())
            },
        );
    }
    assert!(merged_at.elapsed() <= Duration::from_secs(40));
    // The first connection sat idle through the 25 s wait and the polls, and the port-forward
    // dropped it (UnexpectedEof on the next ask): read the client API over a fresh one.
    let mut ws = api.connect();
    let children = ok(
        ws.ask(json!({"type":"list_children","coordinator":coordinator.made.id}))
            .expect("list_children"),
        "list_children",
    );
    let row = children["children"]
        .as_array()
        .and_then(|rows| rows.iter().find(|c| c["ready_to_close"] == json!(true)))
        .unwrap_or_else(|| panic!("a child ready to close: {children}"));
    assert_ne!(row["state"], json!("done"), "{row}");
    assert!(
        row["prs"].to_string().contains(&number.to_string()),
        "{row}"
    );
    let prs_of = ok(
        ws.ask(json!({"type":"list_prs","coordinator":coordinator.made.id}))
            .expect("list_prs"),
        "list_prs",
    );
    assert!(prs_of["prs"].to_string().contains("\"merged\""), "{prs_of}");
    assert_no_daemon_names("list_prs (client)", &prs_of);
    let merged = api.until(
        "pr_merged to the coordinator",
        Duration::from_secs(30),
        || {
            let inbox = coordinator.tools.call("read_inbox", json!({}));
            let merged = events(&inbox, "pr_merged");
            (!merged.is_empty()).then_some(merged)
        },
    );
    assert_eq!(merged.len(), 1, "{merged:?}");
    end_workers(&coordinator, &[unit]);
}
