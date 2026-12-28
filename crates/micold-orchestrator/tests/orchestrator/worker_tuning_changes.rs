//! What the users and the coordinators of a project see of its workers' settings and their changes
//! (#2996 T049), and the open proposals that no longer hold (T052), over a real orchestrator, a
//! played listener and real daemons.

use micold_core::fleet::daemon_instance::WorkerSettingsSpec;

use super::worker_tuning_proposals::{memory, question, request, roomy};
use super::worker_tuning_write::{answer, limited, listed_changes, object, removal, revert, state};
use super::*;
use crate::ws_support::Ws;

pub(super) async fn settings(ws: &mut Ws, before: Option<&str>) -> Value {
    let mut ask = json!({"id": 95, "type": "worker_settings", "project": A});
    if let Some(before) = before {
        ask["before"] = json!(before);
    }
    let answer = ws.ask(ask).await;
    assert_eq!(answer["type"], "worker_settings", "{answer}");
    answer["settings"].clone()
}

fn named(setting: &str, value: &str) -> Value {
    json!({"project": A, "setting": setting, "value": value, "reason": "r"})
}

fn setting<'a>(all: &'a Value, name: &str) -> &'a Value {
    let rows = all["settings"].as_array().unwrap();
    rows.iter().find(|row| row["setting"] == name).unwrap()
}

/// US3.4, FR-031: the values with their sources, marks and limits, the open proposals, and who
/// changed what and why, for the user and for the coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn a_projects_settings_and_changes_are_listed() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let none = settings(&mut ws, None).await;
    let limits = json!({"min": "1Gi", "max": "12Gi"});
    assert_eq!(
        setting(&none, "memory"),
        &json!({"setting": "memory", "value": "6Gi", "source": "template", "allowed": limits}),
        "{none}"
    );
    assert_eq!(setting(&none, "model")["source"], "default");
    assert_eq!(
        (&none["proposals"], &none["changes"]),
        (&json!([]), &json!([]))
    );

    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .confirmed(&office, &mut ws, memory("12Gi", &["e1"]))
        .await;
    stand
        .confirmed(&office, &mut ws, named("model", "opus"))
        .await;
    let open = stand.proposed(&office, named("effort", "high")).await;
    let all = settings(&mut ws, None).await;
    assert_eq!(all["project"], A);
    let size = setting(&all, "memory");
    assert_eq!(
        (&size["value"], &size["source"]),
        (&json!("12Gi"), &json!("project"))
    );
    assert_eq!(setting(&all, "model")["value"], "opus");
    assert_eq!(all["proposals"][0]["id"], *open, "{all}");
    assert_eq!(all["proposals"].as_array().unwrap().len(), 1);
    let changes = all["changes"].as_array().unwrap();
    let names: Vec<_> = changes.iter().map(|c| c["setting"].clone()).collect();
    assert_eq!(names, ["model", "memory"], "the newest first");
    let first = &changes[1];
    assert_eq!(first.get("old_value"), None, "{first}");
    assert_eq!(
        (&first["new_value"], &first["by"], &first["reason"]),
        (&json!("12Gi"), &json!("test"), &json!("its tests ran out"))
    );
    assert_eq!(first["coordinator"], *office.coordinator);
    assert_eq!(
        (&first["in_force"], &all["more_changes"]),
        (&json!(true), &json!(false))
    );
    assert!(first["at"].is_i64());

    let read = stand.call(&office, "list_worker_settings", json!({"project": A}));
    let read = read.await.unwrap();
    assert_eq!(&read["changes"], &all["changes"], "{read}");
    let unknown = ws
        .ask(json!({"id": 1, "type": "worker_settings", "project": "remote:x/none"}))
        .await;
    assert_eq!(unknown["reason"], "not_found", "{unknown}");
}

/// FR-026: a value that is not what the last change wrote shows as changed in the cluster, also one
/// that has the same value without the change, and one that was taken away.
#[tokio::test(flavor = "multi_thread")]
async fn a_value_that_was_changed_in_the_cluster_says_so() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand
        .confirmed(&office, &mut ws, named("model", "opus"))
        .await;
    let written = stand.values().unwrap();
    type Edit = (&'static str, fn(&mut WorkerSettingsSpec));
    let edits: [Edit; 3] = [
        ("another value", |spec| {
            spec.model.as_mut().unwrap().value = "haiku".into();
        }),
        ("another entry", |spec| spec.changes[0].id = "older".into()),
        ("no value", |spec| spec.model = None),
    ];
    for (what, edit) in edits {
        let mut spec = written.clone();
        edit(&mut spec);
        stand.listener.settings.put(&object(), spec);
        let all = settings(&mut ws, None).await;
        assert_eq!(setting(&all, "model")["source"], "cluster", "{what}: {all}");
        assert_eq!(all["changes"][0]["in_force"], false, "{what}: {all}");
    }
    stand.listener.settings.put(&object(), written);
    let all = settings(&mut ws, None).await;
    assert_eq!(setting(&all, "model")["source"], "project");
}

/// FR-031: 50 changes per page, for the user and for the coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn older_changes_come_in_pages_of_fifty() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    // Two at a time, so that the time alone does not order them.
    stand
        .run(format!(
            "INSERT INTO worker_changes (tenant_id, id, project, setting, new_value, by_user, \
             reason, at) WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE \
             i < 119) SELECT 'default', printf('h%03d', i), '{A}', 'cpu', '2', 'u', 'r', \
             1000 + i / 2 FROM n"
        ))
        .await;
    let ids = |page: &Value| {
        let changes = page["changes"].as_array().unwrap().iter();
        changes
            .map(|c| c["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let mut seen = Vec::new();
    for (count, more) in [(50, true), (50, true), (20, false)] {
        let last = seen.last().cloned();
        let page = settings(&mut ws, last.as_deref()).await;
        assert_eq!(
            (ids(&page).len(), &page["more_changes"]),
            (count, &json!(more))
        );
        let mut args = json!({ "project": A });
        if let Some(last) = &last {
            args["before"] = json!(last);
        }
        let read = stand.call(&office, "list_worker_settings", args).await;
        let read = read.unwrap();
        assert_eq!(
            (ids(&read), &read["more_changes"]),
            (ids(&page), &json!(more))
        );
        seen.extend(ids(&page));
    }
    let wanted: Vec<_> = (0..120).rev().map(|i| format!("h{i:03}")).collect();
    assert_eq!(seen, wanted);
}

/// FR-031, contracts/client-api.md: another window hears of a change, of a revert and of what an
/// administrator did in the cluster.
#[tokio::test(flavor = "multi_thread")]
async fn another_window_hears_that_the_settings_changed() {
    let (stand, office) = Stand::proposing().await;
    let (mut ws, mut other) = (stand.api.client().await, stand.api.client().await);
    let subscribed = other.ask(json!({"id": 1, "type": "subscribe"})).await;
    assert_eq!(subscribed["type"], "subscribed", "{subscribed}");
    // The next word for the project after `count` changes.
    async fn hears(other: &mut Ws, count: u32) -> Value {
        let begins = format!("{count}.");
        within("the window hears it", async {
            loop {
                for change in other.changes().await {
                    let entity = &change["entity"];
                    if entity["type"] == "worker_settings" && change["kind"] == "upsert" {
                        assert_eq!(entity["value"]["project"], A, "{change}");
                        let revision = &entity["value"]["revision"];
                        if revision.as_str().unwrap().starts_with(&begins) {
                            return revision.clone();
                        }
                    }
                }
            }
        })
        .await
    }
    stand
        .confirmed(&office, &mut ws, named("model", "opus"))
        .await;
    hears(&mut other, 1).await;
    let change = listed_changes(&mut ws).await[0]["id"].clone();
    let done = revert(&mut ws, change.as_str().unwrap()).await;
    assert_eq!(done["outcome"], json!({"outcome": "reverted"}), "{done}");
    hears(&mut other, 2).await;
    // #3110 FR-015: a memory request is news like any other.
    let less = stand.proposed(&office, request(Some("4Gi"), &[])).await;
    answer(&mut ws, &less, "confirm").await;
    hears(&mut other, 3).await;

    // A window that comes later has all of it, and hears only of the edit.
    settings(&mut ws, None).await;
    tokio::time::sleep(LOOK * 10).await;
    let mut late = stand.api.client().await;
    let subscribed = late.ask(json!({"id": 1, "type": "subscribe"})).await;
    let known = subscribed["snapshot"]["worker_settings"][0]["revision"].clone();
    assert!(known.as_str().unwrap().starts_with("3."), "{subscribed}");
    let mut edited = stand.values().unwrap();
    edited.memory = serde_json::from_value(json!({"value": "7Gi"})).unwrap();
    stand.listener.settings.put(&object(), edited);
    assert_ne!(hears(&mut late, 3).await, known, "a pass sees the edit");
}

/// FR-016: what a proposal was made for no longer holds, because of a revert, a new limit, another
/// template or an edit in the cluster: it ends without a confirmation, and its coordinator is told
/// once. One that still holds stays open.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_proposal_that_no_longer_holds_is_outdated() {
    for by in ["revert", "limit", "template", "cluster"] {
        let (stand, office) = Stand::proposing().await;
        let mut ws = stand.api.client().await;
        stand.ran_out("e1", stand.now() - 10).await;
        let holds = stand.proposed(&office, named("effort", "high")).await;
        let id = if by == "revert" {
            stand
                .confirmed(&office, &mut ws, memory("8Gi", &["e1"]))
                .await;
            stand.proposed(&office, removal()).await
        } else {
            stand.proposed(&office, memory("12Gi", &["e1"])).await
        };
        // While nothing changed, a look changes nothing, nor does one that reads nothing.
        stand.listener.settings.set_down(true);
        tokio::time::sleep(LOOK * 10).await;
        stand.listener.settings.set_down(false);
        tokio::time::sleep(LOOK * 10).await;
        assert_eq!(state(&mut ws, &id).await, "open", "{by}");
        let why = match by {
            "revert" => {
                let changes = listed_changes(&mut ws).await;
                let done = revert(&mut ws, changes[0]["id"].as_str().unwrap()).await;
                assert_eq!(done["outcome"], json!({"outcome": "reverted"}), "{done}");
                assert_eq!(state(&mut ws, &id).await, "outdated", "at once");
                "6Gi"
            }
            "limit" => {
                stand.templates.put(TEMPLATE, limited("8Gi"));
                "8Gi"
            }
            "template" => {
                let mut spec = roomy();
                spec.roles.worker.memory =
                    serde_json::from_value(json!({"requests": "7Gi"})).unwrap();
                stand.templates.put(TEMPLATE, spec);
                "7Gi"
            }
            _ => {
                let spec = json!({"project": A, "memory": {"value": "9Gi"}});
                let spec = serde_json::from_value(spec).unwrap();
                stand.listener.settings.put(&object(), spec);
                "9Gi"
            }
        };
        within("it is outdated", async {
            while state(&mut ws, &id).await != "outdated" {
                tokio::time::sleep(LOOK).await;
            }
        })
        .await;
        let asked = question(&mut ws, &id).await;
        assert_eq!(asked["status"], "dismissed", "{by}: {asked}");
        let note = asked["proposal"]["note"].as_str().unwrap().to_owned();
        assert!(note.contains(why), "{by}: {note}");
        tokio::time::sleep(LOOK * 10).await;
        let told = stand.answered(&office).await.into_iter();
        let told: Vec<_> = told.filter(|body| body["outcome"] == "outdated").collect();
        assert_eq!(told.len(), 1, "{by}: {told:?}");
        assert_eq!(
            (&told[0]["proposal"], &told[0]["why"]),
            (&json!(id), &json!(note))
        );
        assert_eq!(state(&mut ws, &holds).await, "open", "{by}");
    }
}

/// What was seen of a project goes with it: one that is added again under its name has no mark until
/// somebody looks at it.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_seen_of_a_removed_project_is_forgotten() {
    let (stand, _office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let marks = async || {
        let mut new = stand.api.client().await;
        let subscribed = new.ask(json!({"id": 1, "type": "subscribe"})).await;
        assert_eq!(subscribed["type"], "subscribed", "{subscribed}");
        let marks = subscribed["snapshot"]["worker_settings"].as_array();
        marks.map_or(0, Vec::len)
    };
    settings(&mut ws, None).await;
    assert_eq!(marks().await, 1);
    stand.sql("DELETE FROM project_placements").await;
    let gone = json!({"id": 1, "type": "delete_project", "project": A});
    let gone = ws.ask(gone).await;
    assert_eq!(gone["type"], "project_registry", "{gone}");
    // A pass comes every 15 looks.
    tokio::time::sleep(LOOK * 40).await;
    let again = json!({"id": 2, "type": "update_project", "project": A,
        "patch": {"default_branch": "main"}});
    let again = ws.ask(again).await;
    assert_eq!(again["type"], "project_registry", "{again}");
    assert_eq!(marks().await, 0);
}
