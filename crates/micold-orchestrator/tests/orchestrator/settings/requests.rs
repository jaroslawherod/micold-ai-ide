//! The client requests of a coordinator's approval over `/api/ws` (#3247, FR-009, FR-011 to
//! FR-014; US1 5, US3 2 to 5): only an owner loosens it, after naming what it reaches.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use futures_util::future::{BoxFuture, FutureExt as _};
use micold_core::access::auth::{Role, UserId};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::access::authn::{AuthEvent, Authenticator, Principal, Snapshot};
use micold_orchestrator::coordination::settings_store::{Of, SqlSettingsStore};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::ws_board_contract::seed_tasks;
use crate::ws_coordinators::{audited, coordinators, create, made, register, set};
use crate::ws_support::{fast, Api, Ws, ALLOWED};

pub(super) const A: &str = "remote:github.com/acme/a";
pub(super) const B: &str = "remote:github.com/acme/b";
const C: &str = "remote:github.com/acme/c";

/// Signs the token `owner` in as an owner and `operator` as an operator, two users at once.
#[derive(Debug)]
struct Both(broadcast::Sender<AuthEvent>);

fn role_of(name: &str) -> Option<Role> {
    match name {
        "owner" => Some(Role::Owner),
        "operator" => Some(Role::Operator),
        _ => None,
    }
}

impl Authenticator for Both {
    fn authenticate<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Option<Principal>> {
        async move {
            Some(Principal {
                role: role_of(token)?,
                user: UserId::new(token).ok()?,
                name: token.to_owned(),
                token_exp: u64::MAX,
            })
        }
        .boxed()
    }

    fn current<'a>(&'a self, user: &'a UserId) -> BoxFuture<'a, Option<Snapshot>> {
        async move {
            let name = user.as_str().to_owned();
            Some(Snapshot {
                role: role_of(&name)?,
                name,
            })
        }
        .boxed()
    }

    fn subscribe(&self) -> broadcast::Receiver<AuthEvent> {
        self.0.subscribe()
    }

    fn now(&self) -> u64 {
        0
    }
}

/// An orchestrator with the projects `A`, `B` and `C` and a coordinator over `A`.
pub(super) struct Rig {
    pub(super) api: Api,
    pub(super) owner: Ws,
    pub(super) operator: Ws,
    pub(super) coordinator: String,
}

pub(super) async fn ask(ws: &mut Ws, mut request: Value) -> Value {
    static ID: AtomicU64 = AtomicU64::new(1);
    request["id"] = json!(ID.fetch_add(1, Ordering::SeqCst));
    ws.ask(request).await
}

pub(super) async fn rig() -> Rig {
    let options = ApiOptions {
        authenticator: Some(Arc::new(Both(broadcast::channel(4).0))),
        ..fast()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let connect = async |token| {
        Ws::connect_with_token(api.addr, Some(ALLOWED), token)
            .await
            .unwrap()
    };
    let (mut owner, operator) = (connect("owner").await, connect("operator").await);
    register(&mut owner, &[A, B, C]).await;
    let coordinator = made(&ask(&mut owner, create(0, "api", &[A])).await).to_owned();
    Rig {
        api,
        owner,
        operator,
        coordinator,
    }
}

fn approval(coordinator: &str, value: Option<&str>, confirm: Option<&[&str]>) -> Value {
    let mut request = json!({"type": "set_coordinator_setting", "coordinator": coordinator,
        "setting": "approval"});
    if let Some(value) = value {
        request["value"] = json!(value);
    }
    if let Some(projects) = confirm {
        request["confirm"] = json!({"projects": projects, "tasks": []});
    }
    request
}

fn selection(coordinator: &str, projects: &[&str], confirm: Option<&[&str]>) -> Value {
    let mut request = set(0, coordinator, projects);
    if let Some(projects) = confirm {
        request["confirm"] = json!({"projects": projects, "tasks": []});
    }
    request
}

fn refused_as_owner_only(reply: &Value) {
    assert_eq!(
        (reply["code"].as_str(), reply["reason"].as_str()),
        (Some("refused"), Some("owner_only")),
        "{reply}"
    );
}

fn outdated(reply: &Value, projects: &[&str]) {
    assert_eq!(reply["type"], "confirmation_outdated", "{reply}");
    assert_eq!(reply["preview"]["projects"], json!(projects), "{reply}");
}

fn accepted(reply: &Value) {
    assert_eq!(reply["type"], "coordinator", "{reply}");
}

/// Runs `work` on the settings in `data`, off the runtime's thread.
async fn in_store<R: Send + 'static>(
    data: &Path,
    work: impl FnOnce(SqlSettingsStore) -> R + Send + 'static,
) -> R {
    let data = data.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&data).unwrap();
        work(SqlSettingsStore::new(db, TenantId::default()))
    })
    .await
    .unwrap()
}

/// The stored approval of `coordinator`.
async fn stored(data: &Path, coordinator: &str) -> Option<String> {
    let id = coordinator.to_owned();
    let rows = in_store(data, move |s| s.rows(Of::Coordinator(&id)).unwrap()).await;
    rows.into_iter()
        .find(|(setting, _)| setting == "approval")
        .map(|(_, value)| value)
}

async fn store_approval(data: &Path, coordinator: &str, value: Option<&'static str>) {
    let id = coordinator.to_owned();
    in_store(data, move |s| {
        s.set(Of::Coordinator(&id), "approval", value).unwrap();
    })
    .await;
}

async fn selected(data: &Path, coordinator: &str) -> Vec<String> {
    let all = coordinators(data).await;
    let record = all.into_iter().find(|c| c.id.as_str() == coordinator);
    record.unwrap().projects.into_iter().collect()
}

/// The `coordinator.setting_set` entries, as `(actor, target, detail)`.
async fn audit(data: &Path) -> Vec<(String, String, String)> {
    let entries = audited(data, |action| action == "coordinator.setting_set").await;
    entries
        .into_iter()
        .map(|(actor, _, target, detail)| (actor, target, detail))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_sets_the_approval_and_each_change_is_audited_once() {
    let mut r = rig().await;
    let (data, c) = (r.api.orchestrator.dir.path().to_owned(), r.coordinator);
    assert_eq!(stored(&data, &c).await, None, "US3 5: none at creation");

    for value in [Some("not_required"), Some("required"), None] {
        refused_as_owner_only(&ask(&mut r.operator, approval(&c, value, Some(&[A]))).await);
    }
    let preview = json!({"type": "preview_approval",
        "change": {"kind": "coordinator", "coordinator": c, "value": "not_required"}});
    let refused = ask(&mut r.operator, preview.clone()).await;
    assert_eq!(refused["code"], "forbidden", "{refused}");

    let shown = ask(&mut r.owner, preview).await;
    assert_eq!(shown["type"], "approval_preview", "{shown}");
    assert_eq!(
        shown["preview"],
        json!({"projects": [A], "tasks": [], "no_checks_green": [], "needs_confirm": true})
    );
    outdated(
        &ask(&mut r.owner, approval(&c, Some("not_required"), None)).await,
        &[A],
    );
    outdated(
        &ask(&mut r.owner, approval(&c, Some("not_required"), Some(&[B]))).await,
        &[A],
    );
    // What the owner was shown holds no longer once the coordinator has another project.
    accepted(&ask(&mut r.operator, selection(&c, &[A, B], None)).await);
    outdated(
        &ask(&mut r.owner, approval(&c, Some("not_required"), Some(&[A]))).await,
        &[A, B],
    );
    let invalid = ask(&mut r.owner, approval(&c, Some("sometimes"), Some(&[A, B]))).await;
    assert_eq!(invalid["type"], "invalid_setting", "{invalid}");
    assert_eq!(invalid["setting"], "approval", "{invalid}");
    assert_eq!(
        invalid["choices"],
        json!(["required", "not_required"]),
        "{invalid}"
    );
    assert_eq!(stored(&data, &c).await, None);
    assert_eq!(audit(&data).await, []);

    let not_required = approval(&c, Some("not_required"), Some(&[A, B]));
    accepted(&ask(&mut r.owner, not_required).await);
    assert_eq!(stored(&data, &c).await.as_deref(), Some("not_required"));
    // The same value again: nothing to confirm, nothing to audit.
    accepted(&ask(&mut r.owner, approval(&c, Some("not_required"), None)).await);
    accepted(&ask(&mut r.owner, approval(&c, None, None)).await);
    accepted(&ask(&mut r.owner, approval(&c, None, None)).await);
    assert_eq!(stored(&data, &c).await, None);
    accepted(&ask(&mut r.owner, approval(&c, Some("required"), None)).await);
    let entry = |detail: &str| ("owner".to_owned(), c.clone(), detail.to_owned());
    assert_eq!(
        audit(&data).await,
        [
            entry("setting=approval before=none after=not_required"),
            entry("setting=approval before=not_required after=none"),
            entry("setting=approval before=none after=required"),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_adds_a_project_to_a_coordinator_that_merges_without_approval() {
    let mut r = rig().await;
    let (data, c) = (r.api.orchestrator.dir.path().to_owned(), r.coordinator);
    // The added project's own value does not matter (FR-012).
    let off = json!({"type": "update_project", "project": B, "patch": {"require_approval": false}});
    let saved = ask(&mut r.owner, off).await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    store_approval(&data, &c, Some("not_required")).await;
    let sets = async || {
        audited(&data, |action| action == "coordinator.projects_set")
            .await
            .len()
    };

    for request in [
        selection(&c, &[A, B], None),
        selection(&c, &[A, B], Some(&[B])),
        // A removal with an addition is refused whole.
        selection(&c, &[B], None),
    ] {
        refused_as_owner_only(&ask(&mut r.operator, request).await);
        assert_eq!(selected(&data, &c).await, [A]);
    }
    accepted(&ask(&mut r.operator, selection(&c, &[A], None)).await);
    assert_eq!(sets().await, 0);

    outdated(&ask(&mut r.owner, selection(&c, &[A, B], None)).await, &[B]);
    outdated(
        &ask(&mut r.owner, selection(&c, &[A, B], Some(&[C]))).await,
        &[B],
    );
    assert_eq!(selected(&data, &c).await, [A]);
    assert_eq!(sets().await, 0);
    accepted(&ask(&mut r.owner, selection(&c, &[A, B], Some(&[B]))).await);
    assert_eq!(selected(&data, &c).await, [A, B]);
    accepted(&ask(&mut r.operator, selection(&c, &[B], None)).await);
    assert_eq!(selected(&data, &c).await, [B]);
    assert_eq!(sets().await, 2);
}

/// An operator adds a project while the owner switches to "not required": whichever is first, the
/// other is turned down.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_added_during_the_switch_never_ends_up_unconfirmed() {
    let mut r = rig().await;
    let (data, c) = (r.api.orchestrator.dir.path().to_owned(), r.coordinator);
    for round in 0..10 {
        store_approval(&data, &c, None).await;
        accepted(&ask(&mut r.operator, selection(&c, &[A], None)).await);
        let switch = ask(&mut r.owner, approval(&c, Some("not_required"), Some(&[A])));
        let add = ask(&mut r.operator, selection(&c, &[A, B], None));
        let (switched, added) = if round % 2 == 0 {
            tokio::join!(switch, add)
        } else {
            let (added, switched) = tokio::join!(add, switch);
            (switched, added)
        };
        if switched["type"] == "coordinator" {
            refused_as_owner_only(&added);
            assert_eq!(selected(&data, &c).await, [A]);
        } else {
            outdated(&switched, &[A, B]);
            accepted(&added);
            assert_eq!(stored(&data, &c).await, None);
        }
    }
}

/// Tasks of the rig's coordinator in TODO of project `A`, each titled "task <id>", and those of
/// them that `linked` names on one pull request.
pub(super) async fn tasks(data: &Path, coordinator: &str, ids: &[&str], linked: &[&str]) {
    let rows: Vec<Value> = ids
        .iter()
        .zip(0..)
        .map(|(id, position)| {
            json!({"id": id, "coordinator": coordinator, "project": A, "phase": if id.starts_with("ended") { "done" } else { "todo" },
                "title": format!("task {id}"), "phase_since": 5, "position": position})
        })
        .collect();
    let linked: Vec<String> = linked.iter().map(|id| (*id).to_owned()).collect();
    let data = data.to_path_buf();
    tokio::task::spawn_blocking(move || {
        seed_tasks(&data, &Value::Array(rows), &Value::Null);
        let db = StoreHandle::open_sqlite(&data).unwrap();
        for task in &linked {
            let insert = sqlx::query(
                "INSERT INTO task_prs (tenant_id, task, pr) VALUES ('default', $1, $2)",
            )
            .bind(task)
            .bind("acme/a#1");
            db.block_on(async { insert.execute(db.pool()).await.map(drop) })
                .unwrap()
                .unwrap();
        }
    })
    .await
    .unwrap();
}

fn choose(task: &str, value: Option<&str>, confirm: Option<(&[&str], &[&str])>) -> Value {
    let mut request = json!({"type": "set_task_setting", "task": task, "setting": "approval"});
    if let Some(value) = value {
        request["value"] = json!(value);
    }
    if let Some((projects, tasks)) = confirm {
        request["confirm"] = json!({"projects": projects, "tasks": tasks});
    }
    request
}

fn task_preview(task: &str, value: Option<&str>) -> Value {
    let mut change = json!({"kind": "task", "task": task});
    if let Some(value) = value {
        change["value"] = json!(value);
    }
    json!({"type": "preview_approval", "change": change})
}

/// The approval of the row in an answer `task`.
fn answered(reply: &Value) -> &Value {
    assert_eq!(reply["type"], "task", "{reply}");
    &reply["task"]["settings"]["approval"]
}

fn of_project(value: &str) -> Value {
    json!({"in_force": value, "source": {"level": "project", "id": A}})
}

/// The approval of `task` as the feed of `ws` pushes it next with `source`.
async fn pushed(ws: &mut Ws, task: &str, source: &str) -> Value {
    let wait = async {
        loop {
            let message = ws.next().await;
            for change in message["changes"].as_array().into_iter().flatten() {
                let row = &change["entity"]["value"];
                let approval = &row["settings"]["approval"];
                if row["id"] == task && approval["source"]["level"] == source {
                    return approval.clone();
                }
            }
        }
    };
    let waited = tokio::time::timeout(std::time::Duration::from_secs(20), wait).await;
    waited.unwrap_or_else(|_| panic!("no row of {task} from {source}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_chooses_the_approval_of_a_task() {
    let mut r = rig().await;
    let (data, c) = (r.api.orchestrator.dir.path().to_owned(), r.coordinator);
    tasks(&data, &c, &["t1", "ended"], &[]).await;
    let coordinators = ask(&mut r.operator, approval(&c, Some("required"), None)).await;

    for value in [Some("not_required"), Some("required"), None] {
        let confirm: (&[&str], &[&str]) = (&[A], &[]);
        let refused = ask(&mut r.operator, choose("t1", value, Some(confirm))).await;
        refused_as_owner_only(&refused);
        assert_eq!(refused["message"], coordinators["message"]);
    }
    let preview = task_preview("t1", Some("not_required"));
    let refused = ask(&mut r.operator, preview.clone()).await;
    assert_eq!(refused["code"], "forbidden", "{refused}");
    let shown = ask(&mut r.owner, preview).await;
    assert_eq!(
        shown["preview"],
        json!({"projects": [A], "tasks": [], "no_checks_green": [], "needs_confirm": true}),
        "{shown}"
    );
    outdated(
        &ask(&mut r.owner, choose("t1", Some("not_required"), None)).await,
        &[A],
    );
    let invalid = ask(&mut r.owner, choose("t1", Some("sometimes"), None)).await;
    assert_eq!(invalid["type"], "invalid_setting", "{invalid}");
    assert_eq!(invalid["choices"], json!(["required", "not_required"]));
    let entries = || audited(&data, |action| action == "task.setting_set");
    assert_eq!(entries().await.len(), 0);

    let confirmed = choose("t1", Some("not_required"), Some((&[A], &[])));
    assert_eq!(
        answered(&ask(&mut r.owner, confirmed).await),
        &json!({"choice": "not_required", "in_force": "not_required",
            "source": {"level": "task"}, "default": of_project("required")})
    );
    // Back to "default": nothing is loosened, so nothing is confirmed.
    assert_eq!(
        answered(&ask(&mut r.owner, choose("t1", None, None)).await),
        &json!({"in_force": "required", "source": {"level": "project", "id": A},
            "default": of_project("required")})
    );
    assert_eq!(entries().await.len(), 2);

    let unknown = ask(&mut r.owner, choose("none", Some("required"), None)).await;
    assert_eq!(unknown["reason"], "not_found", "{unknown}");
    let unknown = ask(&mut r.owner, task_preview("none", None)).await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
    for request in [
        choose("ended", Some("required"), None),
        task_preview("ended", None),
    ] {
        let over = ask(&mut r.owner, request).await;
        assert_eq!(over["reason"], "task_finished", "{over}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lift_is_confirmed_with_its_tasks_and_linked_rows_reach_a_subscriber() {
    let mut r = rig().await;
    let (data, c) = (r.api.orchestrator.dir.path().to_owned(), r.coordinator);
    tasks(&data, &c, &["t1", "t2"], &["t1", "t2"]).await;
    accepted(&ask(&mut r.owner, approval(&c, Some("not_required"), Some(&[A]))).await);
    let own = json!({"in_force": "not_required", "source": {"level": "coordinator"}});
    ask(&mut r.operator, json!({"type": "subscribe"})).await;

    answered(&ask(&mut r.owner, choose("t1", Some("required"), None)).await);
    assert_eq!(
        pushed(&mut r.operator, "t2", "linked_task").await,
        json!({"choice": "required", "in_force": "required",
            "source": {"level": "linked_task", "id": "t1", "name": "task t1"}, "default": own})
    );

    let shown = ask(&mut r.owner, task_preview("t2", None)).await;
    let lift = json!({"projects": [A], "tasks": ["t1", "t2"], "no_checks_green": [],
        "needs_confirm": true, "lift": true});
    assert_eq!(shown["preview"], lift, "{shown}");
    for confirm in [None, Some((&[A] as &[&str], &[] as &[&str]))] {
        let reply = ask(&mut r.owner, choose("t2", None, confirm)).await;
        assert_eq!(reply["type"], "confirmation_outdated", "{reply}");
        assert_eq!(reply["preview"], lift, "{reply}");
    }
    let confirmed = choose("t2", None, Some((&[A], &["t1", "t2"])));
    answered(&ask(&mut r.owner, confirmed).await);
    let lifted = json!({"in_force": "not_required", "source": {"level": "coordinator"},
        "default": own});
    assert_eq!(pushed(&mut r.operator, "t1", "coordinator").await, lifted);
}
