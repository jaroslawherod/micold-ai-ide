//! A confirmation that is stored in the cluster and in the store, with the cluster, the store and the
//! orchestrator failing around it (#2996 T044 to T047, research R8), and the revert of a change with
//! the same faults (T050), over a real orchestrator, a
//! played listener and real daemons.

use micold_core::fleet::daemon_instance::worker_settings::settings_name;
use micold_core::fleet::daemon_instance::WorkerSettingsSpec;
use micold_orchestrator::fleet::provisioning::fake_instances::Fault;
use micold_orchestrator::fleet::provisioning::worker_settings::SettingsError;

use super::worker_tuning_proposals::{memory, question, request, roomy};
use super::*;
use crate::ws_support::Ws;

pub(super) fn object() -> String {
    settings_name(TenantId::default().as_str(), A)
}

/// The answer of a user to the proposal `id`.
pub(super) async fn answer(ws: &mut Ws, id: &str, answer: &str) -> Value {
    let ask = json!({"id": 92, "type": "answer_worker_proposal", "proposal": id, "answer": answer});
    ws.ask(ask).await
}

/// How the proposal `id` stands.
pub(super) async fn state(ws: &mut Ws, id: &str) -> String {
    let asked = question(ws, id).await;
    asked["proposal"]["state"].as_str().unwrap().to_owned()
}

pub(super) fn limited(max: &str) -> DaemonTemplateSpec {
    let mut spec = roomy();
    let limits = json!({"memory": {"min": "1Gi", "max": max}, "cpu": {"min": "500m", "max": "8"}});
    spec.worker_limits = Some(serde_json::from_value(limits).unwrap());
    spec
}

impl Stand {
    /// The values of the project in the cluster.
    pub(super) fn values(&self) -> Option<WorkerSettingsSpec> {
        self.listener.settings.spec(&object())
    }

    /// Its memory there.
    pub(super) fn memory(&self) -> Option<String> {
        Some(self.values()?.memory?.value)
    }

    /// Its memory request there.
    fn request(&self) -> Option<String> {
        Some(self.values()?.memory_request?.value)
    }

    /// The stored changes: the setting, the values before and after, and the user.
    pub(super) async fn changes(&self) -> Vec<(Option<String>, Option<String>, String)> {
        read(self.dir(), |db| {
            let rows = db.block_on(async {
                sqlx::query_as(
                    "SELECT old_value, new_value, by_user FROM worker_changes ORDER BY at",
                )
                .fetch_all(db.pool())
                .await
            });
            rows.unwrap().unwrap()
        })
        .await
    }

    /// What a coordinator reads of the project's memory.
    pub(super) async fn memory_view(&self, office: &Office) -> Value {
        let args = json!({ "project": A });
        let read = self.call(office, "list_worker_settings", args).await;
        read.unwrap()["settings"][0].clone()
    }

    /// The number of the messages and of the audit entries that say `confirmed`.
    async fn told_and_audited(&self, office: &Office) -> (usize, usize) {
        let told = self.answered(office).await.into_iter();
        let audited = self.audited_settings().await.into_iter();
        (
            told.filter(|body| body["outcome"] == "confirmed").count(),
            audited
                .filter(|(a, _)| a == "worker_setting.confirmed")
                .count(),
        )
    }

    /// The project has the evidence `id`: a worker with 10Gi and a request of 4Gi was evicted.
    pub(super) async fn was_evicted(&self, id: &str) {
        self.run(format!(
            "INSERT INTO worker_evidence (tenant_id, id, project, coordinator, unit, kind, \
             measured, value_in_force, request_in_force, first_at, last_at, last_source) VALUES \
             ('default', '{id}', '{A}', 'gone', 'u', 'evicted_for_memory', 'evicted', '10Gi', \
             '4Gi', {0}, {0}, 's')",
            self.now()
        ))
        .await;
    }

    /// The proposal of `args`, confirmed.
    pub(super) async fn confirmed(&self, office: &Office, ws: &mut Ws, args: Value) -> String {
        let id = self.proposed(office, args).await;
        let done = answer(ws, &id, "confirm").await;
        assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
        id
    }
}

pub(super) fn removal() -> Value {
    json!({"project": A, "setting": "memory", "remove": true, "reason": "it is enough"})
}

/// [`removal`] by the evidence `id`, whose worker had 5Gi.
fn removal_by(id: &str) -> Value {
    let mut args = removal();
    args["evidence"] = json!([id]);
    args
}

/// US2.2, US3.4, FR-007, FR-015, FR-033: the value is in the cluster, listed once, told once; what
/// another setting has stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmed_proposal_is_in_the_cluster_and_listed_once() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let mut ws = stand.api.client().await;
    let model = json!({"project": A, "setting": "model", "value": "opus", "reason": "r"});
    stand.confirmed(&office, &mut ws, model).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    assert_eq!(stand.memory(), None, "nothing before the answer");

    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
    let asked = &done["question"];
    assert_eq!(
        (
            &asked["status"],
            &asked["answer"],
            &asked["proposal"]["state"]
        ),
        (&json!("answered"), &json!("Confirm"), &json!("confirmed")),
        "{asked}"
    );
    let values = stand.values().unwrap();
    assert_eq!(values.project, A);
    assert_eq!(values.model.unwrap().value, "opus");
    let size = values.memory.unwrap();
    assert_eq!((size.value.as_str(), size.above_limit), ("12Gi", None));
    let settings: Vec<_> = values.changes.iter().map(|c| c.setting.as_str()).collect();
    assert_eq!(settings, ["model", "memory"]);
    let all = stand.changes().await;
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all[1], (None, Some("12Gi".into()), "test".into()));
    let view = stand.memory_view(&office).await;
    assert_eq!(
        (&view["value"], &view["source"]),
        (&json!("12Gi"), &json!("project"))
    );
    assert_eq!(stand.told_and_audited(&office).await, (2, 2));

    // The first answer won.
    for late in ["confirm", "decline"] {
        let late = answer(&mut ws, &id, late).await;
        let already = json!({"outcome": "already_answered", "by": "test", "answer": "confirmed"});
        assert_eq!(late["outcome"], already, "{late}");
    }
    assert_eq!(stand.changes().await.len(), 2);
    let next = stand.confirmed(&office, &mut ws, removal()).await;
    assert_ne!(next, id);
    assert_eq!(stand.memory(), None);
    let view = stand.memory_view(&office).await;
    assert_eq!(
        (&view["value"], &view["source"]),
        (&json!("6Gi"), &json!("template")),
        "a removal is no change in the cluster: {view}"
    );
    let all = stand.changes().await;
    assert_eq!(all[2], (Some("12Gi".into()), None, "test".into()));
}

/// Two people confirm at the same moment: one change, and the second is told who was first.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_answers_at_once_the_first_counts() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let (mut one, mut two) = (stand.api.client().await, stand.api.client().await);
    let (a, b) = tokio::join!(
        answer(&mut one, &id, "confirm"),
        answer(&mut two, &id, "confirm")
    );
    let mut outcomes = [&a["outcome"]["outcome"], &b["outcome"]["outcome"]].map(|o| o.to_string());
    outcomes.sort();
    assert_eq!(
        outcomes,
        ["\"already_answered\"", "\"confirmed\""],
        "{a} {b}"
    );
    assert_eq!(stand.changes().await.len(), 1);
    assert_eq!(stand.told_and_audited(&office).await, (1, 1));
}

/// US2.8, FR-018: above the largest limit it is stored with the limit it was confirmed against.
#[tokio::test(flavor = "multi_thread")]
async fn a_value_above_the_limit_keeps_the_limit_it_was_confirmed_against() {
    let (stand, office) = Stand::proposing().await;
    stand.templates.put(TEMPLATE, limited("8Gi"));
    stand.ran_out("e1", stand.now() - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    stand.templates.put(TEMPLATE, limited("9Gi"));
    let mut ws = stand.api.client().await;
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
    let size = stand.values().unwrap().memory.unwrap();
    assert_eq!(
        (size.value.as_str(), size.above_limit.as_deref()),
        ("12Gi", Some("9Gi"))
    );
    let view = stand.memory_view(&office).await;
    assert_eq!(
        (&view["value"], &view["mark"], &view["source"]),
        (&json!("12Gi"), &json!("above_limit"), &json!("project")),
        "{view}"
    );
    let audit = stand.audited_settings().await;
    let confirmed = audit
        .iter()
        .find(|(a, _)| a == "worker_setting.confirmed")
        .unwrap();
    assert!(confirmed.1.contains("above_limit=true"), "{audit:?}");
}

/// FR-016: a confirmation of what no longer holds changes nothing, ends it and tells why.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_that_no_longer_holds_is_outdated_by_its_confirmation() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let mut ws = stand.api.client().await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    stand.templates.put(TEMPLATE, limited("8Gi"));
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"]["outcome"], "outdated", "{done}");
    let why = done["outcome"]["why"].as_str().unwrap().to_owned();
    assert!(why.contains("8Gi"), "{why}");
    assert_eq!(done["question"]["status"], "dismissed", "{done}");
    assert_eq!(done["question"]["proposal"]["note"], *why, "{done}");
    assert_eq!(stand.values(), None);
    assert_eq!(stand.changes().await, []);
    let told = stand.answered(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["outcome"], &told[0]["why"]),
        (&json!("outdated"), &json!(why))
    );
    for late in ["confirm", "decline"] {
        let late = answer(&mut ws, &id, late).await;
        assert_eq!(
            late["outcome"],
            json!({"outcome": "outdated", "why": why}),
            "{late}"
        );
    }

    // An administrator wrote another value meanwhile.
    stand.templates.put(TEMPLATE, roomy());
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let mut edited = WorkerSettingsSpec {
        project: A.into(),
        ..WorkerSettingsSpec::default()
    };
    edited.memory = serde_json::from_value(json!({"value": "7Gi"})).unwrap();
    stand.listener.settings.put(&object(), edited.clone());
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"]["outcome"], "outdated", "{done}");
    assert_eq!(stand.values(), Some(edited));
    // Its evidence is its own copy.
    stand.ran_out("e2", stand.now()).await;
    stand
        .run("UPDATE worker_evidence SET value_in_force = '7Gi' WHERE id = 'e2'".into())
        .await;
    let id = stand.proposed(&office, memory("12Gi", &["e2"])).await;
    stand.sql("DELETE FROM worker_evidence").await;
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
}

/// US3.9: *Confirm* on a replaced one changes nothing and names the newer one, which stays open.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmation_of_a_replaced_proposal_changes_nothing() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let old = stand.proposed(&office, memory("10Gi", &["e1"])).await;
    let new = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let mut ws = stand.api.client().await;
    let done = answer(&mut ws, &old, "confirm").await;
    assert_eq!(
        done["outcome"],
        json!({"outcome": "replaced", "by_proposal": new}),
        "{done}"
    );
    assert_eq!(stand.values(), None);
    assert_eq!(state(&mut ws, &new).await, "open");
}

/// Spec, *Edge Cases*: the cluster refuses, is away or says nothing: the user is told, nothing is
/// listed, and the same proposal can be confirmed again.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_stays_open_when_the_cluster_does_not_take_it() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let mut ws = stand.api.client().await;
    let settings = Arc::clone(&stand.listener.settings);
    type Set<'a> = &'a dyn Fn(bool);
    let faults: [(&str, Set); 3] = [
        ("refuses", &|on| settings.set_refusing(on)),
        ("is away", &|on| settings.set_down(on)),
        ("is silent", &|on| settings.set_silent(on)),
    ];
    for (what, set) in faults {
        set(true);
        let done = answer(&mut ws, &id, "confirm").await;
        set(false);
        assert_eq!(done["outcome"]["outcome"], "not_written", "{what}: {done}");
        assert!(done["outcome"]["why"]
            .as_str()
            .is_some_and(|why| !why.is_empty()));
        assert_eq!(done["question"]["status"], "pending", "{what}: {done}");
        assert_eq!(done["question"]["proposal"]["state"], "open", "{what}");
        assert_eq!(stand.values(), None, "{what}");
        assert_eq!(stand.changes().await, [], "{what}");
    }
    assert_eq!(stand.told_and_audited(&office).await, (0, 0));
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
}

/// Research R8: the cluster goes away around the write of a new value and of a removal. It is stored
/// with its change, or it is not and the proposal is open; meanwhile it takes no other answer, and a
/// write that comes late fails. The same after a restart in the middle.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_with_an_unknown_end_is_settled() {
    for restart in [false, true] {
        for fault in [Fault::Before, Fault::AnswerLost, Fault::Late] {
            for removes in [false, true] {
                settled(fault, removes, restart).await;
            }
        }
    }
}

async fn settled(fault: Fault, removes: bool, restart: bool) {
    let case = format!("{fault:?} removes={removes} restart={restart}");
    let (mut stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let mut ws = stand.api.client().await;
    let args = if removes {
        stand
            .confirmed(&office, &mut ws, memory("8Gi", &["e1"]))
            .await;
        removal()
    } else {
        memory("8Gi", &["e1"])
    };
    let before = stand.values();
    let changed = stand.changes().await.len();
    let id = stand.proposed(&office, args).await;
    let settings = Arc::clone(&stand.listener.settings);
    settings.break_at_write(fault);
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(
        done["outcome"],
        json!({"outcome": "settling"}),
        "{case}: {done}"
    );
    assert_eq!(done["question"]["proposal"]["state"], "applying", "{case}");
    for other in ["decline", "confirm"] {
        let other = answer(&mut ws, &id, other).await;
        assert_eq!(
            other["outcome"],
            json!({"outcome": "settling"}),
            "{case}: {other}"
        );
    }
    assert_eq!(
        stand.changes().await.len(),
        changed,
        "{case}: not listed yet"
    );

    if restart {
        drop(ws);
        stand = stand.restart().await;
        ws = stand.api.client().await;
        assert_eq!(state(&mut ws, &id).await, "applying", "{case}");
    }
    settings.set_down(false);
    within("it is settled", async {
        while state(&mut ws, &id).await == "applying" {
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    if fault == Fault::Late {
        let late = settings.land_late();
        assert!(
            matches!(late, Err(SettingsError::Conflict | SettingsError::NotFound)),
            "{case}: {late:?}"
        );
    }
    if fault == Fault::AnswerLost {
        assert_eq!(state(&mut ws, &id).await, "confirmed", "{case}");
    } else {
        assert_eq!(state(&mut ws, &id).await, "open", "{case}");
        assert_eq!(stand.changes().await.len(), changed, "{case}");
        let sizes = |spec: Option<WorkerSettingsSpec>| spec.and_then(|spec| spec.memory);
        assert_eq!(sizes(stand.values()), sizes(before), "{case}");
        let again = answer(&mut ws, &id, "confirm").await;
        assert_eq!(
            again["outcome"],
            json!({"outcome": "confirmed"}),
            "{case}: {again}"
        );
    }
    let wanted = (!removes).then(|| "8Gi".to_owned());
    assert_eq!(stand.memory(), wanted, "{case}");
    let changes = stand.changes().await;
    assert_eq!(changes.len(), changed + 1, "{case}: {changes:?}");
    let old = removes.then(|| "8Gi".to_owned());
    assert_eq!(changes[changed], (old, wanted, "test".into()), "{case}");
    // It is the last change of the setting, so it can be reverted.
    let last = read(stand.dir(), |db| {
        let id = db.block_on(async {
            sqlx::query_scalar::<_, String>(
                "SELECT id FROM worker_changes ORDER BY at DESC LIMIT 1",
            )
            .fetch_one(db.pool())
            .await
        });
        id.unwrap().unwrap()
    });
    let entry = stand.values().unwrap().changes;
    assert_eq!(entry.len(), 1, "{case}: {entry:?}");
    assert_eq!(entry[0].id, last.await, "{case}");
    if !restart {
        let view = stand.memory_view(&office).await;
        assert_ne!(view["source"], "cluster", "{case}: {view}");
        let times = usize::from(removes) + 1;
        assert_eq!(
            stand.told_and_audited(&office).await,
            (times, times),
            "{case}"
        );
    }
}

/// Research R8: "the object changed" does not say that the write did not land, since the client sends
/// one again whose answer was lost. One that landed is listed; one that something else overtook is
/// judged again, on what is there now.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_that_is_answered_with_a_conflict_is_settled() {
    for fault in [Fault::SentAgain, Fault::Overtaken] {
        let (stand, office) = Stand::proposing().await;
        stand.ran_out("e1", stand.now() - 10).await;
        let mut ws = stand.api.client().await;
        let settings = Arc::clone(&stand.listener.settings);
        settings.put(
            &object(),
            serde_json::from_value(json!({"project": A})).unwrap(),
        );
        for (args, value) in [(memory("8Gi", &["e1"]), Some("8Gi")), (removal(), None)] {
            let before = stand.changes().await.len();
            settings.break_at_write(fault);
            stand.confirmed(&office, &mut ws, args).await;
            assert_eq!(stand.memory().as_deref(), value, "{fault:?}");
            let changes = stand.changes().await;
            assert_eq!(changes.len(), before + 1, "{fault:?}: {changes:?}");
            assert_eq!(changes[before].1.as_deref(), value, "{fault:?}");
        }
        assert_eq!(stand.told_and_audited(&office).await, (2, 2), "{fault:?}");
    }
}

/// Research R8: the value landed and the store fails before the transaction that closes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_whose_change_was_not_stored_is_settled() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    stand
        .sql(
            "CREATE TRIGGER broken BEFORE INSERT ON worker_changes \
             BEGIN SELECT RAISE(ABORT, 'broken'); END",
        )
        .await;
    let mut ws = stand.api.client().await;
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "settling"}), "{done}");
    assert_eq!(stand.memory().as_deref(), Some("12Gi"));
    assert_eq!(stand.changes().await, []);
    drop(ws);
    let stand = stand.restart_after("DROP TRIGGER broken").await;
    let mut ws = stand.api.client().await;
    within("it is settled", async {
        while state(&mut ws, &id).await != "confirmed" {
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    assert_eq!(
        stand.changes().await,
        [(None, Some("12Gi".into()), "test".into())]
    );
    assert_eq!(stand.told_and_audited(&office).await, (1, 1));
}

/// D27: a project was removed and added again while the old object is not deleted yet. A value
/// written now would go with it.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_confirmed_while_the_values_of_the_removed_project_are_there() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let settings = Arc::clone(&stand.listener.settings);
    let old = json!({"project": A, "model": {"value": "haiku"}});
    settings.put(&object(), serde_json::from_value(old).unwrap());
    settings.set_refusing(true);
    stand.sql("DELETE FROM project_placements").await;
    let gone = json!({"id": 1, "type": "delete_project", "project": A});
    let gone = ws.ask(gone).await;
    assert_eq!(gone["type"], "project_registry", "{gone}");
    let again = json!({"id": 2, "type": "update_project", "project": A,
        "patch": {"default_branch": "main"}});
    let again = ws.ask(again).await;
    assert_eq!(again["type"], "project_registry", "{again}");
    stand.ran_out("e1", stand.now() - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"]["outcome"], "not_written", "{done}");
    let why = done["outcome"]["why"].as_str().unwrap();
    assert!(why.contains("removed"), "{why}");
    assert_eq!(state(&mut ws, &id).await, "open");

    settings.set_refusing(false);
    until("the old values are gone", async || stand.values().is_none()).await;
    within("it can be confirmed", async {
        while answer(&mut ws, &id, "confirm").await["outcome"]["outcome"] != "confirmed" {
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    let values = stand.values().unwrap();
    assert_eq!(
        (values.model, values.memory.unwrap().value.as_str()),
        (None, "12Gi")
    );
    tokio::time::sleep(LOOK * 10).await;
    assert_eq!(stand.memory().as_deref(), Some("12Gi"), "it stays");
}

/// A coordinator that is removed while a confirmation of its proposal is unclear: given up, it is
/// withdrawn and not open again. And only a decline takes a note.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_that_is_given_up_goes_with_its_coordinator() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let mut ws = stand.api.client().await;
    let noted = json!({"id": 1, "type": "answer_worker_proposal", "proposal": id,
        "answer": "confirm", "note": "but only today"});
    let noted = ws.ask(noted).await;
    assert_eq!(noted["reason"], "invalid_answer", "{noted}");
    stand.listener.settings.break_at_write(Fault::Before);
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "settling"}), "{done}");
    stand.coordinator_is(PodState::Removing).await;
    stand.listener.settings.set_down(false);
    within("it is settled", async {
        while state(&mut ws, &id).await != "withdrawn" {
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    let late = answer(&mut ws, &id, "confirm").await;
    assert_eq!(late["outcome"], json!({"outcome": "withdrawn"}), "{late}");
    assert_eq!(stand.memory(), None);
}

/// The project is deleted while the write is on its way: what lands after the deletion goes too, so a
/// project that is added again starts without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_value_that_lands_after_its_project_was_deleted_goes_too() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let settings = Arc::clone(&stand.listener.settings);
    settings.break_at_write(Fault::Slow);
    let (mut one, mut two) = (stand.api.client().await, stand.api.client().await);
    let delete = async {
        within("it is being stored", async {
            while state(&mut two, &id).await != "applying" {
                tokio::time::sleep(LOOK).await;
            }
        })
        .await;
        stand.sql("DELETE FROM project_placements").await;
        let gone = json!({"id": 1, "type": "delete_project", "project": A});
        let gone = two.ask(gone).await;
        assert_eq!(gone["type"], "project_registry", "{gone}");
        tokio::time::sleep(LOOK * 5).await;
        assert_eq!(settings.names(), Vec::<String>::new());
        settings.set_silent(false);
    };
    let (done, ()) = tokio::join!(answer(&mut one, &id, "confirm"), delete);
    assert_eq!(done["type"], "error", "{done}");
    until("the value is gone", async || settings.names().is_empty()).await;
    tokio::time::sleep(LOOK * 5).await;
    assert_eq!(settings.names(), Vec::<String>::new());
    assert_eq!(stand.changes().await, []);
}

/// T047, US2.4, FR-026, SC-004: after a restart the value is in force and the open ones are open;
/// the store never says what the value is.
#[tokio::test(flavor = "multi_thread")]
async fn the_cluster_alone_says_the_value_also_after_a_restart() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let mut ws = stand.api.client().await;
    stand
        .confirmed(&office, &mut ws, memory("12Gi", &["e1"]))
        .await;
    let named = |setting: &str, value: &str| json!({"project": A, "setting": setting, "value": value, "reason": "r"});
    let mut open = Vec::new();
    for args in [named("model", "opus"), named("effort", "high"), removal()] {
        open.push(stand.proposed(&office, args).await);
    }
    drop(ws);
    let written = stand.values();
    let stand = stand
        .restart_after(
            "UPDATE worker_changes SET new_value = '3Gi'; \
             UPDATE worker_proposals SET new_value = '3Gi' WHERE state = 'confirmed'",
        )
        .await;
    let mut ws = stand.api.client().await;
    for id in &open {
        assert_eq!(state(&mut ws, id).await, "open");
    }
    assert_eq!(stand.values(), written, "nothing wrote it again");
    until("the coordinator is back", async || {
        online(&stand, &office.daemon).await
    })
    .await;
    assert_eq!(stand.memory_view(&office).await["value"], "12Gi");
    let done = answer(&mut ws, &open[0], "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
    assert_eq!(stand.memory().as_deref(), Some("12Gi"));

    // An administrator deletes the object: the template's value, and nothing writes it back.
    let api: &dyn micold_orchestrator::fleet::provisioning::worker_settings::WorkerSettingsApi =
        &*stand.listener.settings;
    api.delete(&object()).await.unwrap();
    tokio::time::sleep(LOOK * 20).await;
    assert_eq!(stand.values(), None);
    let view = stand.memory_view(&office).await;
    assert_eq!(
        (&view["value"], &view["source"]),
        (&json!("6Gi"), &json!("cluster"))
    );
}

/// How a user's revert of the change `id` ends.
pub(super) async fn revert(ws: &mut Ws, id: &str) -> Value {
    let ask = json!({"id": 93, "type": "revert_worker_change", "change": id});
    ws.ask(ask).await
}

/// The changes of the project as the client lists them, the newest first.
pub(super) async fn listed_changes(ws: &mut Ws) -> Vec<Value> {
    let ask = json!({"id": 94, "type": "worker_settings", "project": A});
    let answer = ws.ask(ask).await;
    let changes = answer["settings"]["changes"].as_array();
    changes.unwrap_or_else(|| panic!("{answer}")).clone()
}

pub(super) async fn newest(ws: &mut Ws) -> String {
    let changes = listed_changes(ws).await;
    changes[0]["id"].as_str().unwrap().to_owned()
}

fn outcome(of: &str) -> Value {
    json!({ "outcome": of })
}

fn reverts(audit: &[(String, String)]) -> Vec<&str> {
    let of_it = audit.iter().filter(|(a, _)| a == "worker_setting.reverted");
    of_it.map(|(_, detail)| detail.as_str()).collect()
}

/// US3.5, FR-032, FR-033: the value before a change applies again, with the mark that it had, or no
/// value does; the revert is a change, which can be reverted too; no pod is touched.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_in_force_is_reverted_to_the_value_before_it() {
    let (stand, office) = Stand::proposing().await;
    stand.worker(&office, "feat/one").await;
    let mut ws = stand.api.client().await;
    let pods = format!("{:?}", stand.listener.instances.all());
    stand.templates.put(TEMPLATE, limited("8Gi"));
    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .confirmed(&office, &mut ws, memory("12Gi", &["e1"]))
        .await;
    let first = newest(&mut ws).await;
    let less = json!({"project": A, "setting": "memory", "value": "7Gi", "reason": "enough"});
    stand.confirmed(&office, &mut ws, less).await;
    let second = newest(&mut ws).await;
    let done = revert(&mut ws, &first).await;
    assert_eq!(done["outcome"], outcome("not_in_force"), "an older one");
    assert_eq!(stand.memory().as_deref(), Some("7Gi"));

    let done = revert(&mut ws, &second).await;
    assert_eq!(done["type"], "worker_change_reverted", "{done}");
    assert_eq!(done["outcome"], outcome("reverted"), "{done}");
    let size = stand.values().unwrap().memory.unwrap();
    assert_eq!(
        (size.value.as_str(), size.above_limit.as_deref()),
        ("12Gi", Some("8Gi"))
    );
    let view = stand.memory_view(&office).await;
    assert_eq!(
        (&view["value"], &view["mark"], &view["source"]),
        (&json!("12Gi"), &json!("above_limit"), &json!("project")),
        "{view}"
    );
    let changes = listed_changes(&mut ws).await;
    assert_eq!(changes.len(), 3, "{changes:?}");
    let last = &changes[0];
    assert_eq!(
        (&last["reverts"], &last["by"], &last["in_force"]),
        (&json!(second), &json!("test"), &json!(true)),
        "{last}"
    );
    assert_eq!(
        (
            &last["old_value"],
            &last["new_value"],
            &last["new_above_limit"]
        ),
        (&json!("7Gi"), &json!("12Gi"), &json!("8Gi")),
        "{last}"
    );
    assert_eq!(last.get("coordinator"), None, "{last}");
    assert_eq!(last["reason"], "Takes back the change from 12Gi to 7Gi.");
    assert_eq!(changes[1]["in_force"], false, "{changes:?}");
    let audit = stand.audited_settings().await;
    let of_it = reverts(&audit);
    assert_eq!(of_it.len(), 1, "{audit:?}");
    for part in ["setting=memory", &*second, "above_limit=true"] {
        assert!(of_it[0].contains(part), "{of_it:?}");
    }

    // A second one of the same change, and the revert of the revert.
    let done = revert(&mut ws, &second).await;
    assert_eq!(done["outcome"], outcome("not_in_force"), "{done}");
    let third = newest(&mut ws).await;
    assert_eq!(
        revert(&mut ws, &third).await["outcome"],
        outcome("reverted")
    );
    let size = stand.values().unwrap().memory.unwrap();
    assert_eq!((size.value.as_str(), size.above_limit), ("7Gi", None));

    // The first value of a setting, and its removal.
    let model = json!({"project": A, "setting": "model", "value": "opus", "reason": "r"});
    stand.confirmed(&office, &mut ws, model).await;
    let named = newest(&mut ws).await;
    assert_eq!(
        revert(&mut ws, &named).await["outcome"],
        outcome("reverted")
    );
    assert_eq!(stand.values().unwrap().model, None);
    let read = stand.call(&office, "list_worker_settings", json!({"project": A}));
    let read = read.await.unwrap();
    assert_eq!(
        read["settings"][3],
        json!({"setting": "model", "value": "default", "source": "default"}),
        "no change in the cluster"
    );
    assert_eq!(read["changes"][0]["reverts"], *named, "{read}");
    let gone = stand.confirmed(&office, &mut ws, removal()).await;
    assert_eq!(stand.memory(), None, "{gone}");
    let removed = newest(&mut ws).await;
    let done = revert(&mut ws, &removed).await;
    assert_eq!(done["outcome"], outcome("reverted"), "of a removal");
    assert_eq!(stand.memory().as_deref(), Some("7Gi"));

    assert_eq!(format!("{:?}", stand.listener.instances.all()), pods);
    assert_eq!(stand.told_and_audited(&office).await, (4, 4), "no answers");
}

/// #3110 FR-006, FR-014, FR-016: the request is written, listed, audited and reverted by itself; a
/// limit that is put back below it cuts it, and is not refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_memory_request_is_changed_and_reverted_apart_from_the_limit() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .confirmed(&office, &mut ws, request(Some("4Gi"), &[]))
        .await;
    let set = newest(&mut ws).await;
    assert_eq!(
        (stand.memory(), stand.request()),
        (None, Some("4Gi".into()))
    );
    let changes = listed_changes(&mut ws).await;
    assert_eq!(changes[0]["setting"], "memory_request");
    assert_eq!(
        changes[0].get("old_value"),
        None,
        "none of its own: {changes:?}"
    );
    let audit = stand.audited_settings().await;
    assert!(audit[1].1.contains("setting=memory_request"), "{audit:?}");
    let views = async || {
        let read = stand.call(&office, "list_worker_settings", json!({"project": A}));
        let read = read.await.unwrap()["settings"].clone();
        assert_eq!(read[0]["setting"], "memory");
        assert_eq!(read[1]["setting"], "memory_request");
        [read[0].clone(), read[1].clone()]
    };
    let limits = json!({"min": "1Gi", "max": "12Gi"});
    assert_eq!(
        views().await[1],
        json!({"setting": "memory_request", "value": "4Gi", "source": "project", "allowed": limits})
    );

    // To none: it follows the limit again. And back.
    assert_eq!(revert(&mut ws, &set).await["outcome"], outcome("reverted"));
    assert_eq!(stand.request(), None);
    assert_eq!(
        views().await[1],
        json!({"setting": "memory_request", "value": "6Gi", "source": "memory_limit",
            "allowed": limits})
    );
    let back = newest(&mut ws).await;
    assert_eq!(revert(&mut ws, &back).await["outcome"], outcome("reverted"));
    assert_eq!(stand.request().as_deref(), Some("4Gi"));

    // A larger limit, then a request above the limit of before.
    stand
        .confirmed(&office, &mut ws, memory("10Gi", &["e1"]))
        .await;
    assert_eq!(stand.request().as_deref(), Some("4Gi"), "it stays");
    let limit = newest(&mut ws).await;
    stand.was_evicted("e2").await;
    stand
        .confirmed(&office, &mut ws, request(Some("8Gi"), &["e2"]))
        .await;
    assert_eq!(
        revert(&mut ws, &limit).await["outcome"],
        outcome("reverted")
    );
    assert_eq!(
        (stand.memory(), stand.request()),
        (None, Some("8Gi".into()))
    );
    let [limit, cut] = views().await;
    assert_eq!(
        (&limit["value"], &limit["source"]),
        (&json!("6Gi"), &json!("template"))
    );
    assert_eq!(
        (&cut["value"], &cut["mark"], &cut["source"]),
        (
            &json!("6Gi"),
            &json!("cut_to_memory_limit"),
            &json!("project")
        ),
        "{cut}"
    );
}

/// #3110 FR-006, FR-016: what an earlier release stored under `memory` is the limit, and an open
/// proposal for it is still confirmed.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_stored_before_the_request_keeps_its_meaning() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand
        .confirmed(
            &office,
            &mut ws,
            json!({"project": A, "setting": "memory",
            "value": "5Gi", "reason": "less"}),
        )
        .await;
    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .sql("UPDATE worker_evidence SET value_in_force = '5Gi'")
        .await;
    let id = stand.proposed(&office, removal_by("e1")).await;
    // As it was written then.
    let evidence = json!([{"id": "e1", "kind": "out_of_memory", "measured": "1 killed",
        "value_in_force": "5Gi", "count": 1, "first_at": 1, "last_at": 1}]);
    stand
        .run(format!(
            "UPDATE worker_proposals SET evidence = '{evidence}' WHERE id = '{id}'"
        ))
        .await;
    let changes = listed_changes(&mut ws).await;
    assert_eq!(
        (&changes[0]["setting"], &changes[0]["in_force"]),
        (&json!("memory"), &json!(true))
    );
    let done = answer(&mut ws, &id, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
    assert_eq!((stand.memory(), stand.request()), (None, None));
}

/// FR-019, FR-032: a value that is put back is held to the limits of now, like any other.
#[tokio::test(flavor = "multi_thread")]
async fn a_value_that_is_put_back_is_cut_to_the_limits_of_now() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .confirmed(&office, &mut ws, memory("12Gi", &["e1"]))
        .await;
    stand.confirmed(&office, &mut ws, removal()).await;
    stand.templates.put(TEMPLATE, limited("8Gi"));
    let removed = newest(&mut ws).await;
    let done = revert(&mut ws, &removed).await;
    assert_eq!(done["outcome"], outcome("reverted"), "{done}");
    assert_eq!(stand.memory().as_deref(), Some("12Gi"));
    let view = stand.memory_view(&office).await;
    assert_eq!(
        (&view["value"], &view["mark"]),
        (&json!("8Gi"), &json!("cut_to_limit")),
        "{view}"
    );
}

/// FR-032: only what a user confirmed and the cluster still has is reverted, and nothing is said to
/// be done that the cluster did not take.
#[tokio::test(flavor = "multi_thread")]
async fn a_revert_changes_nothing_that_it_cannot_put_back() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .confirmed(&office, &mut ws, memory("8Gi", &["e1"]))
        .await;
    let change = newest(&mut ws).await;
    let unknown = revert(&mut ws, "no-such").await;
    assert_eq!(unknown["reason"], "not_found", "{unknown}");
    let settings = Arc::clone(&stand.listener.settings);
    let written = stand.values().unwrap();
    type Set<'a> = &'a dyn Fn(bool);
    let faults: [(&str, Set); 3] = [
        ("refuses", &|on| settings.set_refusing(on)),
        ("is away", &|on| settings.set_down(on)),
        ("is silent", &|on| settings.set_silent(on)),
    ];
    for (what, set) in faults {
        set(true);
        let done = revert(&mut ws, &change).await;
        set(false);
        assert_eq!(done["outcome"]["outcome"], "not_written", "{what}: {done}");
        let why = done["outcome"]["why"].as_str();
        assert!(why.is_some_and(|why| !why.is_empty()), "{what}");
        assert_eq!(stand.values(), Some(written.clone()), "{what}");
        assert_eq!(stand.changes().await.len(), 1, "{what}");
    }

    // An administrator changed it since.
    let mut edited = written.clone();
    edited.memory = serde_json::from_value(json!({"value": "9Gi"})).unwrap();
    settings.put(&object(), edited.clone());
    let done = revert(&mut ws, &change).await;
    assert_eq!(done["outcome"], outcome("not_in_force"), "{done}");
    assert_eq!(stand.values(), Some(edited));
    assert_eq!(listed_changes(&mut ws).await[0]["in_force"], false);
    settings.put(&object(), written);
    assert_eq!(
        revert(&mut ws, &change).await["outcome"],
        outcome("reverted")
    );
    assert_eq!(stand.memory(), None);
    assert_eq!(reverts(&stand.audited_settings().await).len(), 1);
}

/// Research R8 for a revert to the value before and to no value: stored with its change, or not at
/// all, and a write that comes late fails. The same after a restart in the middle.
#[tokio::test(flavor = "multi_thread")]
async fn a_revert_with_an_unknown_end_is_settled() {
    for restart in [false, true] {
        for fault in [Fault::Before, Fault::AnswerLost, Fault::Late] {
            for to_none in [false, true] {
                revert_settled(fault, to_none, restart).await;
            }
        }
    }
}

async fn revert_settled(fault: Fault, to_none: bool, restart: bool) {
    let case = format!("{fault:?} to_none={to_none} restart={restart}");
    let (mut stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let eight = memory("8Gi", &["e1"]);
    stand.confirmed(&office, &mut ws, eight).await;
    if !to_none {
        stand.confirmed(&office, &mut ws, removal()).await;
    }
    let before = stand.memory();
    let after = (!to_none).then(|| "8Gi".to_owned());
    let changed = stand.changes().await.len();
    let change = newest(&mut ws).await;
    let settings = Arc::clone(&stand.listener.settings);
    settings.break_at_write(fault);
    let done = revert(&mut ws, &change).await;
    assert_eq!(done["outcome"], outcome("settling"), "{case}: {done}");
    assert_eq!(stand.changes().await.len(), changed, "{case}: not listed");
    if restart {
        drop(ws);
        stand = stand.restart().await;
        ws = stand.api.client().await;
    }
    settings.set_down(false);
    until("it is settled", async || {
        read(stand.dir(), |db| {
            let left = db.block_on(async {
                sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM worker_settings_writes")
                    .fetch_one(db.pool())
                    .await
            });
            left.unwrap().unwrap() == 0
        })
        .await
    })
    .await;
    if fault == Fault::Late {
        let late = settings.land_late();
        assert!(
            matches!(late, Err(SettingsError::Conflict | SettingsError::NotFound)),
            "{case}: {late:?}"
        );
    }
    if fault != Fault::AnswerLost {
        assert_eq!(stand.memory(), before, "{case}");
        assert_eq!(stand.changes().await.len(), changed, "{case}");
        let again = revert(&mut ws, &change).await;
        assert_eq!(again["outcome"], outcome("reverted"), "{case}: {again}");
    }
    assert_eq!(stand.memory(), after, "{case}");
    let changes = listed_changes(&mut ws).await;
    assert_eq!(changes.len(), changed + 1, "{case}: {changes:?}");
    let last = &changes[0];
    assert_eq!(
        (&last["reverts"], &last["by"], &last["in_force"]),
        (&json!(change), &json!("test"), &json!(true)),
        "{case}: {last}"
    );
    assert!(
        last["reason"].as_str().unwrap().starts_with("Takes back"),
        "{case}: {last}"
    );
    assert_eq!(reverts(&stand.audited_settings().await).len(), 1, "{case}");
}

/// Research R8: of a revert, too, "the object changed" says nothing of what became of the write.
#[tokio::test(flavor = "multi_thread")]
async fn a_revert_that_is_answered_with_a_conflict_is_settled() {
    for fault in [Fault::SentAgain, Fault::Overtaken] {
        let (stand, office) = Stand::proposing().await;
        let mut ws = stand.api.client().await;
        stand.ran_out("e1", stand.now() - 10).await;
        stand
            .confirmed(&office, &mut ws, memory("8Gi", &["e1"]))
            .await;
        let change = newest(&mut ws).await;
        stand.listener.settings.break_at_write(fault);
        let done = revert(&mut ws, &change).await;
        assert_eq!(done["outcome"], outcome("reverted"), "{fault:?}: {done}");
        assert_eq!(stand.memory(), None, "{fault:?}");
        assert_eq!(stand.changes().await.len(), 2, "{fault:?}");
    }
}

/// Of two users who revert at the same moment, one does.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_reverted_once() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .confirmed(&office, &mut ws, memory("8Gi", &["e1"]))
        .await;
    let change = newest(&mut ws).await;
    let mut other = stand.api.client().await;
    let (a, b) = tokio::join!(revert(&mut ws, &change), revert(&mut other, &change));
    let mut outcomes = [&a["outcome"], &b["outcome"]].map(Value::to_string);
    outcomes.sort();
    let wanted = [outcome("not_in_force"), outcome("reverted")].map(|o| o.to_string());
    assert_eq!(outcomes, wanted);
    assert_eq!(stand.changes().await.len(), 2);
}
