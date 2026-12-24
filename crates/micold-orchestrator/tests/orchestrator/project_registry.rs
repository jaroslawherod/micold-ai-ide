//! #2126 M4 (US3, FR-005, FR-023, SC-001): the orchestrator's project registry over `/api/ws` with
//! no daemon connected. A project is mapped to a token, given a git identity and placements, and
//! all of it survives a restart of the orchestrator; the M1 mapping moves into the registry
//! without loss.

use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws};

const APP: &str = "remote:github.com/acme-org/app";
const TOOL: &str = "remote:github.com/acme-org/tool";

fn projects(reply: &Value) -> &Vec<Value> {
    assert_eq!(reply["type"], "project_registry", "{reply}");
    reply["projects"].as_array().unwrap()
}

fn project<'a>(reply: &'a Value, identity: &str) -> &'a Value {
    projects(reply)
        .iter()
        .find(|p| p["identity"] == identity)
        .unwrap_or_else(|| panic!("no {identity} in {reply}"))
}

async fn add_token(ws: &mut Ws, id: u64, name: &str, owner: Option<&str>) -> String {
    let mut request =
        json!({"id":id,"type":"add_github_token","name":name,"value":"github_pat_X1"});
    if let Some(owner) = owner {
        request["owner"] = json!(owner);
    }
    let reply = ws.ask(request).await;
    reply["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn mapping_survives_restart() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let empty = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    assert!(projects(&empty).is_empty(), "{empty}");
    let a = add_token(&mut ws, 2, "a", None).await;
    let b = add_token(&mut ws, 3, "b", Some("acme-org")).await;

    // A new project is added by its identity and mapped to "a" (US3-1).
    let mapped = ws
        .ask(json!({"id":4,"type":"update_project","project":APP,"patch":{"token":a}}))
        .await;
    let app = project(&mapped, APP);
    assert_eq!(app["token"], a.as_str());
    assert_eq!(app["token_choice"], "mapped");
    assert_eq!(app["name"], "app");
    // Changed to "b", then the explicit mapping cleared: the owner rule applies (US3-2).
    ws.ask(json!({"id":5,"type":"update_project","project":APP,"patch":{"token":b}}))
        .await;
    let cleared = ws
        .ask(json!({"id":6,"type":"update_project","project":TOOL,"patch":{"token":null}}))
        .await;
    assert!(project(&cleared, TOOL).get("token").is_none(), "{cleared}");
    assert_eq!(project(&cleared, TOOL)["token_choice"], "by_owner");
    let list = ws.ask(json!({"id":7,"type":"list_github_tokens"})).await;
    let b_row = list["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "b")
        .unwrap()
        .clone();
    assert_eq!(b_row["mapped_projects"], json!([APP]));
    drop(ws);

    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let after = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    // #2277 (data-model.md *prune_empty_unplaced*): TOOL holds nothing and is placed nowhere, so
    // the start-up sweep removes it.
    assert_eq!(projects(&after).len(), 1, "{after}");
    assert_eq!(project(&after, APP)["token"], b.as_str());
    assert_eq!(project(&after, APP)["token_choice"], "mapped");
    assert!(
        projects(&after).iter().all(|p| p["identity"] != TOOL),
        "{after}"
    );
}

#[tokio::test]
async fn an_unknown_token_or_a_bad_identity_or_git_identity_is_refused() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let id = "00000000-0000-4000-8000-000000000000";
    for (n, request, expected) in [
        (
            1,
            json!({"type":"update_project","project":APP,"patch":{"token":id}}),
            "not_found",
        ),
        (
            2,
            json!({"type":"update_project","project":"nope","patch":{}}),
            "not_found",
        ),
        (
            3,
            json!({"type":"update_project","project":APP,
                "patch":{"git_identity":{"name":"Ada","email":"no-at"}}}),
            "refused",
        ),
        (
            4,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"https://x-access-token:ghp_secret@github.com/acme-org/app.git"}}),
            "refused",
        ),
        (
            5,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"https://ada@github.com/acme-org/app.git"}}),
            "refused",
        ),
        (
            6,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"ext::sh -c touch% /tmp/pwned"}}),
            "refused",
        ),
        (
            7,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"-uhttps://github.com/acme-org/app.git"}}),
            "refused",
        ),
        (
            8,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"file:///etc"}}),
            "refused",
        ),
        (
            9,
            json!({"type":"update_project","project":APP,"patch":{"default_branch":"--upload-pack=evil"}}),
            "refused",
        ),
        (
            10,
            json!({"type":"update_project","project":APP,"patch":{"default_branch":"main\nx"}}),
            "refused",
        ),
    ] {
        let mut request = request;
        request["id"] = json!(n);
        let reply = ws.ask(request).await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], expected, "{reply}");
    }
    let empty = ws.ask(json!({"id":9,"type":"list_project_registry"})).await;
    assert!(
        projects(&empty).is_empty(),
        "a refused update added nothing: {empty}"
    );
}

/// T034: the registry entry, its mapping, git identity and placements are intact after the
/// orchestrator process restarts.
#[tokio::test]
async fn registry_mapping_and_placements_survive_an_orchestrator_restart() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let a = add_token(&mut ws, 1, "a", None).await;
    let patch = json!({
        "token": a,
        "repository_url": "https://github.com/acme-org/app.git",
        "default_branch": "trunk",
        "git_identity": {"name": "Ada", "email": "ada@example.org"},
        "placements": [{"daemon":"d2","path":"/srv/app"},{"daemon":"d1","path":"/work/app"}],
    });
    let saved = ws
        .ask(json!({"id":2,"type":"update_project","project":APP,"patch":patch}))
        .await;
    let before = project(&saved, APP).clone();
    assert_eq!(
        before["placements"][0]["daemon"], "d1",
        "placements in daemon order: {saved}"
    );
    drop(ws);

    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let after = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    let entry = project(&after, APP);
    assert_eq!(entry, &before);
    assert_eq!(
        entry["repository_url"],
        "https://github.com/acme-org/app.git"
    );
    assert_eq!(entry["default_branch"], "trunk");
    assert_eq!(
        entry["git_identity"],
        json!({"name":"Ada","email":"ada@example.org"})
    );
    assert_eq!(
        entry["placements"],
        json!([{"daemon":"d1","path":"/work/app"},{"daemon":"d2","path":"/srv/app"}])
    );
}

/// #2175 T104a (US13-4, FR-045): the allowlist is saved trimmed and survives a restart; a reserved
/// or malformed name is refused with its own code and nothing is saved.
#[tokio::test]
async fn an_env_allowlist_is_saved_and_a_reserved_name_is_refused_saving_nothing() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let saved = ws
        .ask(json!({"id":1,"type":"update_project","project":APP,
            "patch":{"env_allowlist":[" SECRET_PROBE ","","SECRET_PROBE","OTHER"]}}))
        .await;
    assert_eq!(
        project(&saved, APP)["env_allowlist"],
        json!(["SECRET_PROBE", "OTHER"])
    );
    for (n, name, code) in [
        (2, "GH_TOKEN", "env_reserved"),
        (3, "GIT_ASKPASS", "env_reserved"),
        (4, "MICOLD_ORCHESTRATOR_SOCKET", "env_reserved"),
        (5, "bad name", "env_name_invalid"),
    ] {
        let reply = ws
            .ask(json!({"id":n,"type":"update_project","project":APP,
                "patch":{"env_allowlist":["FINE", name]}}))
            .await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], code, "{reply}");
        assert!(reply["message"].as_str().unwrap().contains(name), "{reply}");
    }
    let list = ws.ask(json!({"id":6,"type":"list_project_registry"})).await;
    assert_eq!(
        project(&list, APP)["env_allowlist"],
        json!(["SECRET_PROBE", "OTHER"]),
        "a refused save changes nothing"
    );
    drop(ws);
    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let after = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    assert_eq!(
        project(&after, APP)["env_allowlist"],
        json!(["SECRET_PROBE", "OTHER"])
    );
}

/// #2277 T007 (data-model.md *Rules*): the store's `ensure`, `drop_placement`, `reconcile`,
/// `prune_empty_unplaced` and `delete`, each idempotent.
#[test]
fn the_store_follows_placements() {
    use micold_core::fleet::record::TenantId;
    use micold_orchestrator::platform::store::StoreHandle;
    use micold_orchestrator::workspaces::projects_store::{
        Reconcile, RowChange, RowDelete, SqlProjectStore,
    };

    let dir = tempfile::tempdir().unwrap();
    let store = SqlProjectStore::new(
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        TenantId::default(),
    );
    let placed = |identity: &str| {
        store
            .list()
            .unwrap()
            .into_iter()
            .find(|r| r.identity == identity)
            .map(|r| r.placements)
    };
    let pair = |d: &str, p: &str| (d.to_owned(), p.to_owned());

    assert!(store.ensure(APP, "d1", "/a").unwrap(), "a new row");
    assert!(!store.ensure(APP, "d1", "/a").unwrap(), "idempotent");
    store.ensure(APP, "d2", "/a").unwrap();
    assert_eq!(placed(APP).unwrap(), [pair("d1", "/a"), pair("d2", "/a")]);
    assert!(
        !store.drop_placement(APP, "d1", "/a").unwrap(),
        "placed on d2"
    );
    assert!(
        store.drop_placement(APP, "d2", "/a").unwrap(),
        "empty and unplaced: gone"
    );
    assert!(placed(APP).is_none());
    assert!(
        !store.drop_placement(APP, "d2", "/a").unwrap(),
        "unknown: a no-op"
    );

    // A row with a stored setting stays, placed nowhere.
    store.ensure(TOOL, "d1", "/t").unwrap();
    let change = RowChange {
        default_branch: Some("main".to_owned()),
        ..RowChange::default()
    };
    store.update(TOOL, &change).unwrap();
    assert!(!store.drop_placement(TOOL, "d1", "/t").unwrap());
    assert_eq!(placed(TOOL).unwrap(), []);

    // So does one whose only setting is its board's (#2814).
    let limited = "remote:github.com/acme/limited";
    store.ensure(limited, "d1", "/l").unwrap();
    let kanban = |text: Option<&str>| RowChange {
        kanban: Some(text.map(str::to_owned)),
        ..RowChange::default()
    };
    store
        .update(limited, &kanban(Some(r#"{"limits":{"plan":1}}"#)))
        .unwrap();
    assert!(!store.drop_placement(limited, "d1", "/l").unwrap());
    assert_eq!(store.prune_empty_unplaced().unwrap(), 0);
    assert_eq!(placed(limited).unwrap(), []);
    store.update(limited, &kanban(None)).unwrap();
    assert_eq!(store.prune_empty_unplaced().unwrap(), 1, "nothing is left");

    // Full drops what the daemon no longer lists; add-only keeps it.
    store.ensure(APP, "d1", "/a").unwrap();
    store
        .reconcile(
            "d1",
            &[(TOOL.to_owned(), "/t".to_owned())],
            Reconcile::AddOnly,
        )
        .unwrap();
    assert_eq!(placed(APP).unwrap(), [pair("d1", "/a")]);
    store
        .reconcile("d1", &[(TOOL.to_owned(), "/t".to_owned())], Reconcile::Full)
        .unwrap();
    assert!(placed(APP).is_none(), "pruned");
    assert_eq!(placed(TOOL).unwrap(), [pair("d1", "/t")]);

    // The sweep goes for empty unplaced rows only.
    let empty = "remote:github.com/acme/empty";
    let unplaced = RowChange {
        placements: Some(Vec::new()),
        ..RowChange::default()
    };
    store.update(empty, &unplaced).unwrap();
    assert_eq!(store.prune_empty_unplaced().unwrap(), 1);
    assert_eq!(store.prune_empty_unplaced().unwrap(), 0, "idempotent");
    assert!(placed(empty).is_none());

    assert_eq!(store.delete(TOOL).unwrap(), RowDelete::StillPlaced);
    store.drop_placement(TOOL, "d1", "/t").unwrap();
    assert_eq!(store.delete(TOOL).unwrap(), RowDelete::Done);
    assert_eq!(store.delete(TOOL).unwrap(), RowDelete::Unknown);
}

/// #2277 review B: a Full reconcile reads the placements it drops inside its own write
/// transaction, so adds racing it on another daemon, or after it, survive.
#[test]
fn a_full_reconcile_keeps_placements_added_beside_it() {
    use micold_core::fleet::record::TenantId;
    use micold_orchestrator::platform::store::StoreHandle;
    use micold_orchestrator::workspaces::projects_store::{Reconcile, SqlProjectStore};
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(SqlProjectStore::new(
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        TenantId::default(),
    ));
    let listed = [(APP.to_owned(), "/a".to_owned())];
    let reconciling = {
        let store = Arc::clone(&store);
        let listed = listed.clone();
        std::thread::spawn(move || {
            for _ in 0..50 {
                store.reconcile("d1", &listed, Reconcile::Full).unwrap();
            }
        })
    };
    let added: Vec<String> = (0..50)
        .map(|i| {
            let identity = format!("local:/srv/p{i}");
            store.ensure(&identity, "d2", "/p").unwrap();
            identity
        })
        .collect();
    reconciling.join().unwrap();
    store.ensure("local:/srv/late", "d1", "/late").unwrap();
    let rows = store.list().unwrap();
    for identity in added.iter().map(String::as_str).chain(["local:/srv/late"]) {
        assert!(
            rows.iter()
                .any(|r| r.identity == identity && !r.placements.is_empty()),
            "{identity} kept"
        );
    }
    let app = rows.iter().find(|r| r.identity == APP).unwrap();
    assert_eq!(app.placements, [("d1".to_owned(), "/a".to_owned())]);
}

/// #2341 T009 (FR-014, FR-015, research R6): the issue tracker setting is read and written with
/// the Jira settings; a project registered by a placement or saved without a tracker (the step 1
/// migration import's path) keeps it unset; a row holding only a tracker is not empty.
#[test]
fn the_tracker_is_stored_whole_with_the_jira_settings_and_unset_on_new_projects() {
    use micold_core::fleet::record::TenantId;
    use micold_core::workspaces::project_registry::{ProjectJira, ProjectTracker};
    use micold_orchestrator::platform::store::StoreHandle;
    use micold_orchestrator::workspaces::projects_store::{RowChange, SqlProjectStore};

    let dir = tempfile::tempdir().unwrap();
    let store = SqlProjectStore::new(
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        TenantId::default(),
    );
    let row = |identity: &str| {
        store
            .list()
            .unwrap()
            .into_iter()
            .find(|r| r.identity == identity)
            .unwrap()
    };
    let jira = |key: &str| -> ProjectJira {
        serde_json::from_value(json!({"connection":{"site":"https://acme.atlassian.net",
            "project_key":key,"email":"ada@example.org"}}))
        .unwrap()
    };
    let tracker = |kind: &str| -> ProjectTracker {
        serde_json::from_value(json!({"kind":kind,"github":{},"origin":"user"})).unwrap()
    };

    store.ensure(APP, "d1", "/a").unwrap();
    assert_eq!(row(APP).tracker, None, "registered: not set yet");
    let imported = RowChange {
        placements: Some(vec![("d1".to_owned(), "/t".to_owned())]),
        jira: Some(jira("TOOL")),
        ..RowChange::default()
    };
    store.update(TOOL, &imported).unwrap();
    assert_eq!(row(TOOL).tracker, None, "imported: not set yet");
    assert_eq!(row(TOOL).jira, Some(jira("TOOL")));

    let save = RowChange {
        jira: Some(jira("APP")),
        tracker: Some(tracker("jira")),
        ..RowChange::default()
    };
    store.update(APP, &save).unwrap();
    assert_eq!(row(APP).tracker, Some(tracker("jira")));
    assert_eq!(row(APP).jira, Some(jira("APP")));
    let switched = RowChange {
        jira: Some(jira("APP")),
        tracker: Some(tracker("none")),
        ..RowChange::default()
    };
    store.update(APP, &switched).unwrap();
    assert_eq!(row(APP).tracker, Some(tracker("none")));
    assert_eq!(row(APP).jira, Some(jira("APP")), "the connection is kept");
    assert_eq!(row(TOOL).tracker, None, "another project is unchanged");

    let only = "remote:github.com/acme-org/only";
    let tracked = RowChange {
        placements: Some(Vec::new()),
        tracker: Some(tracker("githubIssues")),
        ..RowChange::default()
    };
    store.update(only, &tracked).unwrap();
    assert_eq!(
        store.prune_empty_unplaced().unwrap(),
        0,
        "a tracker is a setting"
    );
    assert_eq!(row(only).tracker, Some(tracker("githubIssues")));
}

#[test]
fn a_row_that_holds_a_credential_outside_the_database_is_neither_pruned_nor_dropped() {
    use micold_core::fleet::record::TenantId;
    use micold_orchestrator::platform::store::StoreHandle;
    use micold_orchestrator::workspaces::projects_store::{Reconcile, RowChange, SqlProjectStore};

    // #2341 (FR-015): a saved Jira token lives in a file, so the store asks before removing a row.
    let held = "remote:github.com/acme-org/held";
    let dir = tempfile::tempdir().unwrap();
    let store = SqlProjectStore::new(
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        TenantId::default(),
    )
    .holding(move |identity| identity == held);
    let listed = |identity: &str| store.list().unwrap().iter().any(|r| r.identity == identity);
    let unplaced = RowChange {
        placements: Some(Vec::new()),
        ..RowChange::default()
    };
    store.update(held, &unplaced).unwrap();
    store.update(TOOL, &unplaced).unwrap();
    assert_eq!(
        store.prune_empty_unplaced().unwrap(),
        1,
        "only the empty one"
    );
    assert!(listed(held) && !listed(TOOL));

    store.ensure(held, "d1", "/h").unwrap();
    assert!(!store.drop_placement(held, "d1", "/h").unwrap(), "kept");
    store.ensure(held, "d1", "/h").unwrap();
    store.reconcile("d1", &[], Reconcile::Full).unwrap();
    assert!(listed(held), "a full reconcile keeps it too");
}
