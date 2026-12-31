//! What an agent sees of the settings (#3247, FR-007, FR-008, US3 1): it reads the value in force
//! and its source, and no tool of it writes one. The guard takes the settings from the protocol's
//! own types, so a later one is covered without a change here.

use micold_core::coordination::settings::CoordinatorSetting;
use micold_core::platform::mcp::tools::catalog;
use serde_json::{json, Value};

use super::{coordinators, settings};
use crate::board::each;
use micold_orchestrator::coordination::settings_store::Of;

/// The names of every setting a coordinator can have, from what the type takes.
fn setting_names() -> Vec<String> {
    let unknown = serde_json::from_value::<CoordinatorSetting>(json!({"setting": "?"}));
    let text = unknown.unwrap_err().to_string();
    let (_, expected) = text.split_once("expected ").expect("the names");
    let names: Vec<String> = expected
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    assert!(names.contains(&"approval".to_owned()), "{text}");
    names
}

/// Every property name and listed choice in `schema`.
fn named(schema: &Value, out: &mut Vec<String>) {
    match schema {
        Value::Object(map) => {
            if let Some(properties) = map.get("properties").and_then(Value::as_object) {
                out.extend(properties.keys().cloned());
            }
            if let Some(choices) = map.get("enum").and_then(Value::as_array) {
                out.extend(choices.iter().filter_map(Value::as_str).map(str::to_owned));
            }
            map.values().for_each(|v| named(v, out));
        }
        Value::Array(all) => all.iter().for_each(|v| named(v, out)),
        _ => {}
    }
}

#[test]
fn no_tool_schema_names_a_setting() {
    let catalog = catalog();
    let tools = catalog["tools"].as_array().unwrap();
    assert!(tools.len() > 20, "{}", tools.len());
    for tool in tools {
        let mut names = Vec::new();
        named(&tool["inputSchema"], &mut names);
        for setting in setting_names() {
            assert!(!names.contains(&setting), "{setting}: {tool}");
        }
    }
}

// unix-only: the fixtures run `git` and the POSIX stand-in CLI.
#[cfg(unix)]
mod calls {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use micold_core::coordination::unit::{CoordinatorId, NewUnit};
    use micold_core::fleet::record::TenantId;
    use micold_core::fleet::store::UnitStore;
    use micold_orchestrator::coordination::queue_store::SqlQueueStore;
    use micold_orchestrator::coordination::units_store::SqlUnitStore;
    use micold_orchestrator::platform::store::StoreHandle;
    use serde_json::{json, Value};

    use super::*;
    use crate::access_start::{coordinator_of_a_ready_project, PROJECT, SESSION, URL};
    use crate::store_support::text_rows;
    use crate::structured::fake_stream_cli;
    use crate::ws_clone_token::{daemon_with_room, stand};
    use crate::ws_session_token::with_origin;
    use crate::ws_support::{fast, Api};

    const WORKER: &str = "7b1f3a52-0000-4000-8000-000000000002";

    /// Runs `work` on the store in `data`, off the runtime's thread.
    async fn in_store<R: Send + 'static>(
        data: &Path,
        work: impl FnOnce(Arc<StoreHandle>) -> R + Send + 'static,
    ) -> R {
        let data = data.to_path_buf();
        tokio::task::spawn_blocking(move || work(StoreHandle::open_sqlite(&data).unwrap()))
            .await
            .unwrap()
    }

    /// Every stored value of the settings.
    async fn values(data: &Path) -> Vec<Vec<String>> {
        in_store(data, |db| {
            [
                "SELECT 'coordinator', coordinator, setting, value FROM coordinator_settings \
                 ORDER BY 2, 3",
                "SELECT 'task', task, setting, value FROM task_settings ORDER BY 2, 3",
                "SELECT 'project', identity, 'approval', CAST(require_approval AS TEXT) \
                 FROM project_registry ORDER BY 2",
            ]
            .into_iter()
            .flat_map(|sql| text_rows(&db, sql))
            .collect()
        })
        .await
    }

    /// Arguments that `tool` takes, with every setting added in each form a call could give it.
    fn arguments(tool: &Value, coordinator: &str, task: &str) -> Value {
        let schema = &tool["inputSchema"];
        let mut args = json!({});
        for name in schema["required"].as_array().into_iter().flatten() {
            let name = name.as_str().unwrap();
            args[name] = match (name, schema["properties"][name]["type"].as_str()) {
                ("project", _) => json!(PROJECT),
                ("task", _) => json!(task),
                ("coordinator", _) => json!(coordinator),
                (_, Some("integer" | "number")) => json!(1),
                (_, Some("boolean")) => json!(false),
                (_, Some("array")) => json!([]),
                (_, Some("object")) => json!({}),
                _ => json!("x"),
            };
        }
        for setting in setting_names() {
            args[&setting] = json!("not_required");
            args["settings"][&setting] = json!("not_required");
            args["setting"] = json!(setting);
            args["value"] = json!("not_required");
        }
        args
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_tool_called_with_a_setting_changes_no_value() {
        fake_stream_cli();
        let s = stand();
        with_origin(s.home.path(), URL);
        let api = Api::start_with_tokens(fast(), |_, _| {}).await;
        let d = daemon_with_room(&api, &s).await;
        let coordinator = coordinator_of_a_ready_project(&api, PROJECT).await;
        let gateway = d.state.peer_gateway().expect("a linked daemon");
        let call = |session: &str, tool: &str, args: Value| {
            gateway.coordinator_call(session.to_owned(), tool.to_owned(), args.to_string())
        };
        let new = json!({"project": PROJECT, "title": "one", "brief": "go"});
        let made = call(SESSION, "enqueue_task", new).await.unwrap();
        let made: Value = serde_json::from_str(&made).unwrap();
        let task = made["id"].as_str().unwrap().to_owned();

        // The task has a worker, and it and the coordinator have values a call could change.
        let data = api.orchestrator.dir.path().to_owned();
        let (of, id) = (coordinator.clone(), task.clone());
        in_store(&data, move |db| {
            let units = SqlUnitStore::new(db.clone(), TenantId::default());
            let unit = NewUnit::new(PROJECT, "w", "d1")
                .unwrap()
                .for_coordinator(CoordinatorId::new(&of))
                .with_session(WORKER);
            let unit = units.start_unit(unit).unwrap();
            SqlQueueStore::new(db.clone(), TenantId::default())
                .link_unit(&id, unit.record.id.as_str())
                .unwrap();
            let store = settings(&db);
            store
                .set(Of::Coordinator(&of), "approval", Some("required"))
                .unwrap();
            store
                .set(Of::Task(&id), "approval", Some("required"))
                .unwrap();
        })
        .await;
        let before = values(&data).await;
        assert_eq!(before.len(), 3, "{before:?}");

        let catalog = catalog();
        for tool in catalog["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            for session in [WORKER, SESSION] {
                let asked = call(session, name, arguments(tool, &coordinator, &task));
                // Refused or served: only what is stored counts.
                let answered = tokio::time::timeout(Duration::from_secs(60), asked).await;
                assert!(answered.is_ok(), "{name} did not answer");
                assert_eq!(values(&data).await, before, "{name} by {session}");
            }
        }
        // The setters of the user's requests are no tool of an agent.
        for name in ["set_task_setting", "set_coordinator_setting"] {
            for session in [WORKER, SESSION] {
                let args = json!({"task": task, "coordinator": coordinator,
                    "setting": "approval", "value": "not_required"});
                let asked = call(session, name, args).await;
                assert!(asked.is_err(), "{name} by {session}: {asked:?}");
            }
        }
        assert_eq!(values(&data).await, before);
    }
}

#[test]
fn list_queue_shows_the_approval_in_force_and_its_source() {
    each(|w| {
        coordinators(&w, &["c1"]);
        let task = w.add("a", "one", None);
        // The boards of projects "a" and "b", and the task.
        let shown = || {
            let listed = w.call("c1", "list_queue", json!({})).unwrap();
            let of = |list: &str, key: &str, value: &str| {
                let rows = listed[list].as_array().unwrap();
                let row = rows.iter().find(|r| r[key] == value);
                // The approval alone: the pace has its own test.
                let approval = row.map(|r| &r["settings"]["approval"]);
                approval.map_or(Value::Null, Value::clone)
            };
            [
                of("boards", "project", "a"),
                of("boards", "project", "b"),
                of("tasks", "id", &task),
            ]
        };
        let approval =
            |in_force: &str, source: Value| json!({"in_force": in_force, "source": source});
        let installation = approval("required", json!({"level": "installation"}));
        let project = approval("not_required", json!({"level": "project", "id": "a"}));
        let own = approval("required", json!({"level": "coordinator"}));

        assert_eq!(shown(), [&installation; 3].map(Value::clone));
        w.require(false);
        assert_eq!(
            shown(),
            [&project, &installation, &project].map(Value::clone)
        );
        let store = settings(&w.db);
        let c1 = Of::Coordinator("c1");
        store.set(c1, "approval", Some("required")).unwrap();
        assert_eq!(shown(), [&own; 3].map(Value::clone));
        store.set(c1, "approval", None).unwrap();
        assert_eq!(
            shown(),
            [&project, &installation, &project].map(Value::clone)
        );

        w.call("c1", "cancel_task", json!({"task": task})).unwrap();
        assert_eq!(shown()[2], Value::Null, "not on an ended task");
    });
}
