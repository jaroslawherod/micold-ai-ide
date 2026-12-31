//! The board contract against the real orchestrator (#2814 FR-062, research R12): store and
//! `/api/ws` answer every request of `packages/protocol/tests/vectors/board-scenarios.json` as
//! written there, and the feed carries exactly the changes it lists. `client_api_vectors` checks the
//! same file against the wire types and `mockBoardContract.test.ts` against the client's fake
//! backend. `docs/development/client.md` describes the format.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use micold_core::access::auth::Role;
use micold_orchestrator::access::authn::StaticAuthenticator;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_coordinators::register;
use crate::ws_support::{Api, Ws};

const SCENARIOS: &str =
    include_str!("../../../../packages/protocol/tests/vectors/board-scenarios.json");
const PROJECT: &str = "remote:github.com/acme/a";
/// How long a step may take to push the changes it lists; the feed polls every 50 ms here.
const PUSHED_WITHIN: Duration = Duration::from_secs(10);
/// How long after a step no further change may arrive.
const QUIET: Duration = Duration::from_millis(250);

/// The values bound to the scenario's `"$name"` placeholders.
#[derive(Default)]
struct Bindings(HashMap<String, Value>);

impl Bindings {
    /// `value` with every bound placeholder replaced; an unbound one is an error of the scenario.
    fn fill(&self, value: &Value) -> Value {
        match value {
            Value::String(s) if s.starts_with('$') => self
                .0
                .get(s)
                .unwrap_or_else(|| panic!("{s} is used before anything binds it"))
                .clone(),
            Value::Array(items) => items.iter().map(|v| self.fill(v)).collect(),
            Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), self.fill(v))).collect(),
            other => other.clone(),
        }
    }

    /// Whether `got` is `want`: the first use of a placeholder binds, later uses must match. A
    /// `"$message"` is an error's text for people and matches any string.
    fn matches(&mut self, want: &Value, got: &Value) -> bool {
        match (want, got) {
            (Value::String(s), _) if s == "$message" => got.is_string(),
            (Value::String(s), _) if s.starts_with('$') => {
                self.0.entry(s.clone()).or_insert_with(|| got.clone()) == got
            }
            (Value::Array(w), Value::Array(g)) => {
                w.len() == g.len() && w.iter().zip(g).all(|(w, g)| self.matches(w, g))
            }
            (Value::Object(w), Value::Object(g)) => {
                w.len() == g.len()
                    && w.iter()
                        .all(|(k, w)| g.get(k).is_some_and(|g| self.matches(w, g)))
            }
            _ => want == got,
        }
    }
}

/// Writes the seed's pull requests as the monitor of their items keeps them: green, and each waits
/// for a review on GitHub, so that nothing goes there.
fn seed_prs(dir: &std::path::Path, coordinator: &Value, prs: &Value) {
    let handle = StoreHandle::open_sqlite(dir).unwrap();
    for pr in prs.as_array().into_iter().flatten() {
        let text = |key: &str| pr[key].as_str().map(str::to_owned);
        let unit = format!("u-{}", pr["task"].as_str().unwrap());
        let monitor = format!("{unit}-{}", pr["number"]);
        let sql = [
            "INSERT INTO pr_monitors (tenant_id, id, coordinator_id, project, repository, number, \
             state, ci, failing_checks, review, head_sha, version, created_at, facts_at, \
             review_required) VALUES ('default', $1, $2, $3, $4, $5, 'open', 'passing', '[]', \
             'none', $6, 1, 5, 6000, 1)",
            "INSERT INTO pr_monitor_units (tenant_id, monitor_id, unit_id, linked_seq) \
             VALUES ('default', $1, $2, 1)",
            "UPDATE queue_tasks SET reported_at = 5000 WHERE unit_id = $1",
        ];
        handle
            .block_on(async {
                sqlx::query(sql[0])
                    .bind(monitor.clone())
                    .bind(coordinator.as_str().map(str::to_owned))
                    .bind(PROJECT)
                    .bind(text("repository"))
                    .bind(pr["number"].as_i64())
                    .bind(text("head"))
                    .execute(handle.pool())
                    .await?;
                sqlx::query(sql[1])
                    .bind(monitor)
                    .bind(unit.clone())
                    .execute(handle.pool())
                    .await?;
                sqlx::query(sql[2])
                    .bind(unit)
                    .execute(handle.pool())
                    .await?;
                Ok::<_, sqlx::Error>(())
            })
            .unwrap()
            .unwrap();
    }
}

/// Writes the seed's task rows and plans as the store keeps them, ids included.
pub(crate) fn seed_tasks(dir: &std::path::Path, tasks: &Value, plans: &Value) {
    let handle = StoreHandle::open_sqlite(dir).unwrap();
    for row in tasks.as_array().expect("the seed's tasks") {
        let text = |key: &str| row[key].as_str().map(str::to_owned);
        let started = row["unit"].is_string().then_some(5_i64);
        handle
            .block_on(async {
                sqlx::query(
                    "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
                     state, phase, phase_since, after_task, position, version, unit_id, created_at, \
                     updated_at, started_at) \
                     VALUES ('default', $1, $2, $3, $4, 'do it', 'queued', $5, $6, $7, $8, 1, $9, 5, 5, $10)",
                )
                .bind(text("id"))
                .bind(text("coordinator"))
                .bind(text("project"))
                .bind(text("title"))
                .bind(text("phase"))
                .bind(row["phase_since"].as_i64())
                .bind(text("after"))
                .bind(row["position"].as_i64())
                .bind(text("unit"))
                .bind(started)
                .execute(handle.pool())
                .await
            })
            .unwrap()
            .unwrap();
        for block in row["blocks"].as_array().into_iter().flatten() {
            handle
                .block_on(async {
                    sqlx::query(
                        "INSERT INTO task_blocks (tenant_id, task_id, cause, since) \
                         VALUES ('default', $1, $2, 5)",
                    )
                    .bind(text("id"))
                    .bind(block["cause"].as_str().map(str::to_owned))
                    .execute(handle.pool())
                    .await
                })
                .unwrap()
                .unwrap();
        }
    }
    for plan in plans.as_array().into_iter().flatten() {
        handle
            .block_on(async {
                sqlx::query(
                    "INSERT INTO task_plans (tenant_id, task_id, body, recorded_at) \
                     VALUES ('default', $1, $2, $3)",
                )
                .bind(plan["task"].as_str().map(str::to_owned))
                .bind(plan["body"].as_str().map(str::to_owned))
                .bind(plan["recorded_at"].as_i64())
                .execute(handle.pool())
                .await
            })
            .unwrap()
            .unwrap();
    }
}

/// The message without what belongs to the connection: its `id`, or a change's `seq`.
fn bare(mut message: Value, connection_key: &str) -> Value {
    message
        .as_object_mut()
        .expect("an object")
        .remove(connection_key);
    message
}

/// `value` without the values in force: they are derived from the project and the coordinator
/// (#3247), so the scenarios do not seed or list them.
fn underived(mut value: Value) -> Value {
    match &mut value {
        Value::Object(map) => {
            map.remove("settings");
            map.values_mut().for_each(|v| *v = underived(v.take()));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| *v = underived(v.take())),
        _ => {}
    }
    value
}

/// Sends the step and returns its answer and the changes pushed until the feed is quiet.
async fn play(ws: &mut Ws, id: u64, send: Value, expected_changes: usize) -> (Value, Vec<Value>) {
    let mut send = send;
    send["id"] = json!(id);
    ws.send(send).await;
    let (mut answer, mut changes) = (None, Vec::new());
    loop {
        let done = answer.is_some() && changes.len() >= expected_changes;
        let wait = if done { QUIET } else { PUSHED_WITHIN };
        let Ok(message) = tokio::time::timeout(wait, ws.next()).await else {
            assert!(
                done,
                "after {PUSHED_WITHIN:?}: answer {answer:?}, changes {changes:?}"
            );
            break;
        };
        if message["id"] == id {
            answer = Some(underived(bare(message, "id")));
        } else if message["type"] == "changes" {
            let pushed = message["changes"].as_array().cloned().unwrap_or_default();
            changes.extend(pushed.into_iter().map(|c| underived(bare(c, "seq"))));
        }
    }
    (answer.expect("an answer"), changes)
}

/// Removes each expected change from `got`; the order of changes to different rows is free.
fn check_changes(bound: &mut Bindings, at: &str, want: &Value, mut got: Vec<Value>) {
    for change in want.as_array().expect("changes") {
        let found = got.iter().position(|g| bound.matches(change, g));
        let found = found.unwrap_or_else(|| panic!("{at}: no change {change}; left: {got:?}"));
        got.remove(found);
    }
    assert!(
        got.is_empty(),
        "{at}: changes the scenario does not list: {got:?}"
    );
}

async fn run(scenario: &Value) {
    let auth = StaticAuthenticator::new(Role::Owner);
    let options = ApiOptions {
        authenticator: Some(Arc::clone(&auth) as _),
        poll: Duration::from_millis(50),
        ..ApiOptions::default()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let mut ws = api.client().await;
    register(&mut ws, &[PROJECT]).await;
    let made = ws
        .ask(json!({"id":1,"type":"create_coordinator","name":"api","projects":[PROJECT]}))
        .await;
    let mut bound = Bindings::default();
    bound.0.insert("$project".into(), json!(PROJECT));
    bound
        .0
        .insert("$coordinator".into(), made["coordinator"]["id"].clone());
    let plans = scenario["seed"]["plans"].clone();
    let dir = api.orchestrator.dir.path().to_path_buf();
    let tasks = bound.fill(&scenario["seed"]["tasks"]);
    let prs = scenario["seed"]["prs"].clone();
    let coordinator = bound.0["$coordinator"].clone();
    let seed = move || {
        seed_tasks(&dir, &tasks, &plans);
        seed_prs(&dir, &coordinator, &prs);
    };
    tokio::task::spawn_blocking(seed).await.unwrap();
    // A connection of its own: it sees no change of the set-up.
    let mut ws = api.client().await;
    let first = ws.ask(json!({"id":1,"type":"subscribe"})).await;
    let mut fed = bound.fill(&scenario["seed"]["tasks"]);
    for row in fed.as_array_mut().unwrap() {
        let listed = underived(first["snapshot"]["tasks"].clone());
        let listed = listed.as_array().unwrap();
        assert!(
            listed.contains(row),
            "{row} is not in the snapshot: {listed:?}"
        );
    }
    for (step, id) in scenario["steps"].as_array().unwrap().iter().zip(2u64..) {
        let Some(send) = step.get("send") else {
            continue; // A push: what the runtime does without a request.
        };
        let at = format!("{}: {send}", scenario["name"]);
        let role = Role::parse(step["role"].as_str().unwrap()).expect("a role");
        auth.set_role(role);
        let count = step["changes"].as_array().expect("changes").len();
        let (answer, changes) = play(&mut ws, id, bound.fill(send), count).await;
        assert!(
            bound.matches(&step["answer"], &answer),
            "{at}:\n want {}\n got  {answer}",
            step["answer"]
        );
        check_changes(&mut bound, &at, &step["changes"], changes);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_orchestrator_answers_every_board_scenario_as_written() {
    let scenarios: Vec<Value> = serde_json::from_str(SCENARIOS).expect("the scenarios are JSON");
    assert!(!scenarios.is_empty());
    for scenario in &scenarios {
        run(scenario).await;
    }
}
