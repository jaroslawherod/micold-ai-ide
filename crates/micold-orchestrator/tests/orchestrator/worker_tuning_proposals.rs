//! What a coordinator proposes to change of its project's workers, and the user's answer (#2996 T038
//! to T041), over a real orchestrator, a played listener and real daemons.

use micold_core::platform::protocol::messages::CoordinatorCallError;

use micold_orchestrator::coordination::worker_proposals_store::SqlWorkerProposalStore;
use micold_orchestrator::workspaces::projects_store::RowDelete;

use super::worker_tuning_write::answer;
use super::*;
use crate::ws_support::Ws;

/// Workers have 6Gi here, so that 1Gi to 12Gi can be proposed.
pub(super) fn roomy() -> DaemonTemplateSpec {
    let mut spec = template(4);
    spec.roles.worker.memory = serde_json::from_value(json!({"requests": "6Gi"})).unwrap();
    spec
}

/// A proposal of `value` for the memory of the workers of [`A`].
pub(super) fn memory(value: &str, evidence: &[&str]) -> Value {
    json!({"project": A, "setting": "memory", "value": value, "reason": "its tests ran out",
        "evidence": evidence})
}

/// A proposal of `value` for the memory request of the workers of [`A`]; `None` to remove it.
pub(super) fn request(value: Option<&str>, evidence: &[&str]) -> Value {
    let mut args = json!({"project": A, "setting": "memory_request", "reason": "it uses less",
        "evidence": evidence});
    match value {
        Some(value) => args["value"] = json!(value),
        None => args["remove"] = json!(true),
    }
    args
}

/// A proposal of `value` for `setting`, a script or a variable.
pub(super) fn text(setting: &str, value: &str) -> Value {
    json!({"project": A, "setting": setting, "value": value, "reason": "jq is missing"})
}

impl Stand {
    pub(super) async fn proposing() -> (Self, Office) {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        stand.templates.put(TEMPLATE, roomy());
        (stand, office)
    }

    pub(super) async fn run(&self, sql: String) {
        self.sql(Box::leak(sql.into_boxed_str())).await;
    }

    /// The project has the evidence `id`: a worker ran out of memory under 6Gi, last at `at`.
    pub(super) async fn ran_out(&self, id: &str, at: i64) {
        self.run(format!(
            "INSERT INTO worker_evidence (tenant_id, id, project, coordinator, unit, task, kind, \
             measured, value_in_force, exit_code, count, first_at, last_at, last_source) VALUES \
             ('default', '{id}', '{A}', 'gone', 'u-{id}', 'task', 'out_of_memory', '1 killed', \
             '6Gi', 137, 1, {at}, {at}, '{id}')"
        ))
        .await;
    }

    async fn propose(&self, office: &Office, args: Value) -> Result<Value, CoordinatorCallError> {
        self.call(office, "propose_worker_setting", args).await
    }

    /// The proposal for `args`, which is open.
    pub(super) async fn proposed(&self, office: &Office, args: Value) -> String {
        let answer = self.propose(office, args).await.unwrap();
        assert_eq!(answer["state"], "open", "{answer}");
        answer["proposal"].as_str().unwrap().to_owned()
    }

    /// What became of the proposals, as `office` was told.
    pub(super) async fn answered(&self, office: &Office) -> Vec<Value> {
        let all = self.told(office).await.into_iter();
        all.filter(|(event, _)| event == "worker_proposal_answered")
            .map(|(_, body)| body)
            .collect()
    }

    /// Nothing of the workers' settings is in the cluster.
    fn nothing_is_written(&self) {
        assert_eq!(self.listener.settings.names(), Vec::<String>::new());
    }

    pub(super) async fn audited_settings(&self) -> Vec<(String, String)> {
        read(self.dir(), move |db| {
            let rows = db.block_on(async {
                sqlx::query_as::<_, (String, String)>(
                    "SELECT action, detail FROM audit_log WHERE action LIKE 'worker_setting.%' \
                     ORDER BY seq",
                )
                .fetch_all(db.pool())
                .await
            });
            rows.unwrap().unwrap()
        })
        .await
    }
}

/// The question of the proposal `id`, as a client lists it.
pub(super) async fn question(ws: &mut Ws, id: &str) -> Value {
    let listed = ws.ask(json!({"id": 90, "type": "list_questions"})).await;
    let all = listed["questions"].as_array().unwrap();
    let its = all.iter().find(|q| q["request_id"] == id);
    its.unwrap_or_else(|| panic!("{listed}")).clone()
}

pub(super) async fn decline(ws: &mut Ws, id: &str, note: Option<&str>) -> Value {
    let mut ask = json!({"id": 91, "type": "answer_worker_proposal", "proposal": id,
        "answer": "decline"});
    if let Some(note) = note {
        ask["note"] = json!(note);
    }
    ws.ask(ask).await
}

fn code<T: std::fmt::Debug>(call: Result<T, CoordinatorCallError>) -> String {
    call.unwrap_err().code
}

/// US2.1, US3.1, US3.7: a proposal is a question that only the user answers; it stays open over a
/// restart, and nothing changes.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_is_a_question_to_the_user_and_changes_nothing() {
    let (stand, office) = Stand::proposing().await;
    let (row, _) = stand.briefed(&office).await;
    let at = stand.now() - 10;
    stand.ran_out("e1", at).await;
    let instances = format!("{:?}", stand.listener.instances.all());
    let mut ws = stand.api.client().await;
    ws.ask(json!({"id": 1, "type": "subscribe"})).await;
    let mut other = stand.api.client().await;

    let made = stand
        .propose(&office, memory("12Gi", &["e1"]))
        .await
        .unwrap();
    let id = made["proposal"].as_str().unwrap().to_owned();
    assert_eq!(made, json!({"proposal": id, "state": "open"}));
    while !ws
        .changes()
        .await
        .iter()
        .any(|c| c.to_string().contains(&id))
    {}
    let asked = question(&mut other, &id).await;
    assert_eq!(asked["status"], "pending", "{asked}");
    assert_eq!(
        (&asked["escalated"], &asked["user_only"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(asked["options"], json!(["Confirm", "Decline"]));
    assert!(
        asked["subject"]
            .as_str()
            .unwrap()
            .contains("from 6Gi to 12Gi"),
        "{asked}"
    );
    let mut proposal = asked["proposal"].clone();
    let created = proposal.as_object_mut().unwrap().remove("created_at");
    assert!(created.unwrap().is_i64());
    assert_eq!(
        proposal,
        json!({"id": id, "project": A, "setting": "memory", "old_value": "6Gi",
            "new_value": "12Gi", "reason": "its tests ran out", "user_asked": false,
            "evidence": [{"id": "e1", "kind": "out_of_memory", "measured": "1 killed",
                "value_in_force": "6Gi", "request_in_force": "6Gi", "exit_code": 137, "task": "task", "count": 1,
                "first_at": at, "last_at": at}],
            "memory": {"now": {"limit": "6Gi", "request": "6Gi", "follows": true},
                "next": {"limit": "12Gi", "request": "12Gi", "follows": true}},
            "affects": {"workers": 1, "restarts": 0},
            "coordinator": office.coordinator, "state": "open"})
    );
    let failure = format!(
        "UPDATE worker_pods SET failure = '{}' WHERE unit_id = '{}'",
        r#"{"kind":"out_of_memory","at":5,"limit":"6Gi","source":"s","attempt":0,"told":true}"#,
        row.unit
    );
    stand.run(failure).await;
    // As the restart itself is decided: not without the size of its pod, and not for one that has
    // the memory already (T061).
    for (limit, restarts) in [(None, 0), (Some(6144), 1), (Some(12_288), 0)] {
        let measured =
            json!({"at": 99_999_999_999_i64, "memory_mib": 1, "memory_limit_mib": limit});
        let sql = format!("UPDATE worker_pods SET measurements = '{measured}'");
        stand.run(sql).await;
        let affects = question(&mut other, &id).await["proposal"]["affects"].clone();
        let want = json!({"workers": 1, "restarts": restarts});
        assert_eq!(affects, want, "{limit:?}");
    }

    // The copy outlives the record.
    stand.sql("DELETE FROM worker_evidence").await;
    let copied = question(&mut other, &id).await;
    assert_eq!(copied["proposal"]["evidence"][0]["id"], "e1");

    // No word of the coordinator and no free text of the user is an answer.
    let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
    assert!(!inbox.to_string().contains(&id), "it made it: {inbox}");
    let args = json!({"request_id": id, "text": "Confirm"});
    let own = stand.call(&office, "answer_question", args).await;
    assert_eq!(code(own), "user_only");
    for text in ["text", "option"] {
        let free = json!({"id": 3, "type": "answer_question", "request_id": id, text: "Confirm"});
        let free = other.ask(free).await;
        assert_eq!(free["reason"], "use_the_proposal", "{free}");
    }

    let listed = json!({"project": A});
    let listed = stand
        .call(&office, "list_worker_settings", listed)
        .await
        .unwrap();
    let open = &listed["proposals"][0];
    assert_eq!(
        (&open["proposal"], &open["own"]),
        (&json!(id), &json!(true)),
        "{listed}"
    );
    let audit = stand.audited_settings().await;
    assert_eq!(audit.len(), 1, "{audit:?}");
    assert_eq!(audit[0].0, "worker_setting.proposed");
    assert!(
        audit[0].1.contains("setting=memory") && !audit[0].1.contains("12Gi"),
        "{audit:?}"
    );
    assert!(!audit[0].1.contains("tests ran out"), "{audit:?}");

    stand.leaps(3 * 24 * 3600).await;
    assert_eq!(format!("{:?}", stand.listener.instances.all()), instances);
    stand.nothing_is_written();
    drop((ws, other));
    let stand = stand.restart().await;
    let mut ws = stand.api.client().await;
    assert_eq!(question(&mut ws, &id).await["status"], "pending");
    stand.nothing_is_written();
}

/// FR-012, FR-015, US3.3: a decline ends it once, is told once, and stands until something is new.
#[tokio::test(flavor = "multi_thread")]
async fn a_declined_proposal_needs_newer_evidence() {
    let (stand, office) = Stand::proposing().await;
    let now = stand.now();
    stand.ran_out("e1", now - 10).await;
    let id = stand.proposed(&office, memory("12Gi", &["e1"])).await;
    let mut ws = stand.api.client().await;
    let long = decline(&mut ws, &id, Some(&"x".repeat(2_001))).await;
    assert_eq!(long["reason"], "invalid_answer", "{long}");
    let done = decline(&mut ws, &id, Some("too much")).await;
    assert_eq!(done["outcome"], json!({"outcome": "declined"}), "{done}");
    let asked = &done["question"];
    assert_eq!(
        (&asked["status"], &asked["answer"]),
        (&json!("answered"), &json!("Decline"))
    );
    assert_eq!(
        asked["answered_by"],
        json!({"kind": "user", "name": "test"})
    );
    assert_eq!(asked["proposal"]["note"], "too much", "{asked}");
    assert_eq!(asked["proposal"]["affects"]["workers"], 0);
    let again = decline(&mut ws, &id, None).await;
    let already = json!({"outcome": "already_answered", "by": "test", "answer": "declined"});
    assert_eq!(again["outcome"], already, "{again}");
    let unknown = decline(&mut ws, "no-such", None).await;
    assert_eq!(
        unknown["reason"].as_str().or(unknown["code"].as_str()),
        Some("not_found")
    );

    let told = stand.answered(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["outcome"], &told[0]["note"]),
        (&json!("declined"), &json!("too much"))
    );
    assert_eq!(
        (&told[0]["proposal"], &told[0]["value"]),
        (&json!(id), &json!("12Gi"))
    );

    let same = stand.propose(&office, memory("12Gi", &["e1"])).await;
    assert_eq!(code(same), "declined_before");
    stand.ran_out("e2", now + 60).await;
    let new = stand.proposed(&office, memory("12Gi", &["e2"])).await;
    assert_ne!(new, id);
    let actions: Vec<_> = stand
        .audited_settings()
        .await
        .into_iter()
        .map(|a| a.0)
        .collect();
    assert_eq!(
        actions,
        [
            "worker_setting.proposed",
            "worker_setting.declined",
            "worker_setting.proposed"
        ]
    );
    stand.nothing_is_written();
}

/// FR-011, US3.2, US3.9: the newer one stands in the place of the open one, whoever made that; the
/// other coordinator is told, and an answer to the replaced one is none.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_proposal_replaces_the_open_one_of_any_coordinator() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let second = stand.second_office().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let first = stand.proposed(&office, memory("10Gi", &["e1"])).await;
    let same = stand
        .propose(&office, memory("10240Mi", &["e1"]))
        .await
        .unwrap();
    assert_eq!(
        same,
        json!({"proposal": first, "state": "open", "already_open": true})
    );
    let refused = stand.propose(&second, memory("24Gi", &["e1"])).await;
    assert_eq!(code(refused), "out_of_range");
    assert_eq!(
        question(&mut ws, &first).await["status"],
        "pending",
        "as it was"
    );
    let model = json!({"project": A, "setting": "model", "value": "opus", "reason": "r"});
    let model = stand.proposed(&office, model).await;

    let made = stand
        .propose(&second, memory("12Gi", &["e1"]))
        .await
        .unwrap();
    assert_eq!(made["replaced"], *first, "{made}");
    let newer = made["proposal"].as_str().unwrap().to_owned();
    let old = question(&mut ws, &first).await;
    assert_eq!(
        (&old["status"], &old["proposal"]["state"]),
        (&json!("dismissed"), &json!("replaced"))
    );
    let new = question(&mut ws, &newer).await;
    assert_eq!(
        (&new["status"], &new["proposal"]["replaces_value"]),
        (&json!("pending"), &json!("10Gi"))
    );
    assert_eq!(
        question(&mut ws, &model).await["status"],
        "pending",
        "another setting"
    );
    let told = stand.answered(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["outcome"], &told[0]["by_proposal"]),
        (&json!("replaced"), &json!(newer))
    );
    assert_eq!(stand.answered(&second).await, Vec::<Value>::new());

    let late = decline(&mut ws, &first, None).await;
    assert_eq!(
        late["outcome"],
        json!({"outcome": "replaced", "by_proposal": newer}),
        "{late}"
    );
    assert_eq!(question(&mut ws, &newer).await["status"], "pending");

    // Its own newer one is no news to a coordinator.
    let last = stand.proposed(&second, memory("11Gi", &["e1"])).await;
    assert_eq!(stand.answered(&second).await, Vec::<Value>::new());
    let late = decline(&mut ws, &first, None).await;
    assert_eq!(
        late["outcome"],
        json!({"outcome": "replaced", "by_proposal": last}),
        "the one that is open: {late}"
    );
    let audit = stand.audited_settings().await;
    let replaced = audit.iter().filter(|a| a.0 == "worker_setting.replaced");
    let replaced: Vec<_> = replaced.map(|a| a.1.as_str()).collect();
    assert_eq!(replaced.len(), 2, "{audit:?}");
    for (detail, id) in replaced.iter().zip([&first, &newer]) {
        assert!(detail.contains(&format!("proposal={id}")), "{audit:?}");
    }
}

/// FR-011: while a confirmation of the open one is being stored, the newer one waits for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_proposal_waits_for_a_confirmation_that_is_being_stored() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    stand.proposed(&office, memory("10Gi", &["e1"])).await;
    stand
        .sql("UPDATE worker_proposals SET state = 'applying'")
        .await;
    let busy = stand
        .propose(&office, memory("12Gi", &["e1"]))
        .await
        .unwrap_err();
    assert_eq!(busy.code, "busy");
    assert!(
        busy.message.contains("a confirmation is being stored"),
        "{}",
        busy.message
    );
    let settles = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        stand
            .sql("UPDATE worker_proposals SET state = 'confirmed'")
            .await;
    };
    let (made, ()) = tokio::join!(stand.propose(&office, memory("12Gi", &["e1"])), settles);
    let made = made.unwrap();
    assert_eq!(
        (&made["state"], made.get("replaced")),
        (&json!("open"), None),
        "{made}"
    );
}

/// FR-011 and the edge cases: only its coordinator takes a proposal back; one that loses the
/// project or is removed has none open.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_is_withdrawn_by_its_coordinator_or_with_it() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let second = stand.second_office().await;
    let of = |setting: &str, value: &str| json!({"project": A, "setting": setting, "value": value, "reason": "r"});
    let mine = stand.proposed(&office, of("model", "opus")).await;
    let args = json!({"proposal": mine});
    let tool = "withdraw_worker_proposal";
    assert_eq!(
        code(stand.call(&second, tool, args.clone()).await),
        "not_found"
    );
    let done = stand.call(&office, tool, args.clone()).await.unwrap();
    assert_eq!(done, json!({"state": "withdrawn"}));
    assert_eq!(
        code(stand.call(&office, tool, args).await),
        "question_closed"
    );
    assert_eq!(question(&mut ws, &mine).await["status"], "dismissed");
    let late = decline(&mut ws, &mine, None).await;
    assert_eq!(late["outcome"], json!({"outcome": "withdrawn"}), "{late}");

    let lost = stand.proposed(&office, of("model", "opus")).await;
    let set = json!({"id": 50, "type": "set_coordinator_projects",
        "coordinator": office.coordinator, "projects": []});
    let set = ws.ask(set).await;
    assert_ne!(set["type"], "error", "{set}");
    assert_eq!(
        question(&mut ws, &lost).await["proposal"]["state"],
        "withdrawn"
    );
    assert_eq!(
        code(stand.propose(&office, of("effort", "low")).await),
        "project_not_assigned"
    );

    let left = stand.proposed(&second, of("effort", "low")).await;
    let remove = json!({"id": 51, "type": "remove_coordinator",
        "coordinator": second.coordinator, "accept_loss": []});
    let removed = ws.ask(remove).await;
    assert_ne!(removed["type"], "error", "{removed}");
    until("it is withdrawn", async || {
        let state = read(stand.dir(), {
            let left = left.clone();
            move |db| {
                let row = db.block_on(async {
                    sqlx::query_scalar::<_, String>(
                        "SELECT state FROM worker_proposals WHERE id = $1",
                    )
                    .bind(left)
                    .fetch_one(db.pool())
                    .await
                });
                row.unwrap().unwrap()
            }
        });
        state.await == "withdrawn"
    })
    .await;
    let audit = stand.audited_settings().await;
    let withdrawn = audit.iter().filter(|a| a.0 == "worker_setting.withdrawn");
    assert_eq!(withdrawn.count(), 3, "{audit:?}");
}

/// A project that is deleted while the coordinator still selects it takes no proposal, nor does a
/// coordinator that is being removed.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_proposed_for_a_deleted_project_or_by_a_removed_coordinator() {
    let (stand, office) = Stand::proposing().await;
    let model = json!({"project": A, "setting": "model", "value": "opus", "reason": "r"});
    stand.proposed(&office, model.clone()).await;
    stand.coordinator_is(PodState::Removing).await;
    let refused = stand.propose(&office, model.clone()).await;
    assert_eq!(code(refused), "removed");
    stand.coordinator_is(PodState::Running).await;
    stand.sql("DELETE FROM project_placements").await;
    let deleted = read(stand.dir(), |db| {
        let projects = SqlProjectStore::new(db, TenantId::default());
        projects.delete(A).unwrap()
    });
    assert_eq!(deleted.await, RowDelete::Done);
    let refused = stand.propose(&office, model).await;
    assert_eq!(code(refused), "not_found");
    let left = read(stand.dir(), |db| {
        let store = SqlWorkerProposalStore::new(db, TenantId::default());
        store.of_project(A).unwrap()
    });
    assert_eq!(left.await, []);
}

/// FR-014: a coordinator can say that a user asked for it only after a person wrote to it.
#[tokio::test(flavor = "multi_thread")]
async fn a_users_word_counts_only_after_a_person_wrote_to_the_coordinator() {
    let (stand, office) = Stand::proposing().await;
    let asked = |value: &str| {
        let mut args = memory(value, &[]);
        args["user_asked"] = json!(true);
        args
    };
    // The runtime typed prompts of its own to it: the brief, and that its worker is up.
    stand.briefed(&office).await;
    assert_eq!(
        code(stand.propose(&office, asked("8Gi")).await),
        "needs_evidence"
    );
    let mut ws = stand.api.client().await;
    let prompt = json!({"id": 60, "type": "send_prompt", "daemon": office.daemon,
        "session": office.session, "text": "give them 8 GiB"});
    let write = async |ws: &mut Ws| {
        stand.later(1);
        let sent = ws.ask(prompt.clone()).await;
        assert_ne!(sent["type"], "error", "{sent}");
    };
    write(&mut ws).await;
    let id = stand.proposed(&office, asked("8Gi")).await;
    assert_eq!(question(&mut ws, &id).await["proposal"]["user_asked"], true);
    assert_eq!(
        code(stand.propose(&office, asked("9Gi")).await),
        "needs_evidence",
        "used"
    );
    stand.later(1);
    decline(&mut ws, &id, None).await;
    assert_eq!(
        code(stand.propose(&office, asked("8Gi")).await),
        "declined_before"
    );
    write(&mut ws).await;
    stand.proposed(&office, asked("8Gi")).await;
}

/// FR-018, US2.8: above the largest limit it is open and marked.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_above_the_limit_says_so() {
    let (stand, office) = Stand::proposing().await;
    let mut spec = roomy();
    spec.worker_limits = Some(
        serde_json::from_value(json!({"memory": {"min": "1Gi", "max": "8Gi"},
            "cpu": {"min": "500m", "max": "8"}}))
        .unwrap(),
    );
    stand.templates.put(TEMPLATE, spec);
    stand.ran_out("e1", stand.now() - 10).await;
    let made = stand
        .propose(&office, memory("12Gi", &["e1"]))
        .await
        .unwrap();
    assert_eq!(made["above_limit"], "8Gi", "{made}");
    let mut ws = stand.api.client().await;
    let asked = question(&mut ws, made["proposal"].as_str().unwrap()).await;
    assert_eq!(asked["proposal"]["above_limit"], "8Gi", "{asked}");
    let audit = stand.audited_settings().await;
    assert!(audit[0].1.contains("above_limit=true"), "{audit:?}");
}

/// #3110 FR-012, FR-013, FR-017: a request is refused by the limit in force, is open beside a proposal
/// for that limit, and shows both values of the next pod as they are now.
#[tokio::test(flavor = "multi_thread")]
async fn a_memory_request_is_proposed_beside_the_limit() {
    let (stand, office) = Stand::proposing().await;
    stand.ran_out("e1", stand.now() - 10).await;
    let above = stand
        .propose(&office, request(Some("8Gi"), &["e1"]))
        .await
        .unwrap_err();
    assert_eq!(above.code, "above_memory_limit");
    assert!(above.message.contains("6Gi"), "{above:?}");
    let limit = stand.proposed(&office, memory("10Gi", &["e1"])).await;
    let lower = stand.proposed(&office, request(Some("4Gi"), &[])).await;
    let mut ws = stand.api.client().await;
    let shown = |asked: Value| asked["proposal"]["memory"].clone();
    let pod = |limit: &str, request: &str, follows: bool| json!({"limit": limit, "request": request, "follows": follows});
    let of_limit = question(&mut ws, &limit).await;
    let six = pod("6Gi", "6Gi", true);
    assert_eq!(
        shown(of_limit),
        json!({"now": six, "next": pod("10Gi", "10Gi", true)})
    );
    let asked = question(&mut ws, &lower).await;
    let words = asked["subject"].as_str().unwrap();
    assert!(
        words.contains("memory_request") && words.contains("from 6Gi to 4Gi"),
        "{asked}"
    );
    assert_eq!(
        shown(asked),
        json!({"now": six, "next": pod("6Gi", "4Gi", false)})
    );

    // The larger limit is confirmed first: the other one stays open and shows the values of now.
    let done = answer(&mut ws, &limit, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
    let asked = question(&mut ws, &lower).await;
    assert_eq!(asked["status"], "pending", "{asked}");
    assert_eq!(
        shown(asked),
        json!({"now": pod("10Gi", "10Gi", true), "next": pod("10Gi", "4Gi", false)})
    );
    let done = answer(&mut ws, &lower, "confirm").await;
    assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
    assert_eq!(
        shown(done["question"].clone()),
        Value::Null,
        "it is not open"
    );
    let below = stand
        .propose(&office, memory("3Gi", &[]))
        .await
        .unwrap_err();
    assert_eq!(below.code, "below_memory_request");
}

/// FR-006, FR-025: who may propose what, and where.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_is_refused_at_once_and_says_why() {
    let (stand, office) = Stand::proposing().await;
    let (row, _) = stand.briefed(&office).await;
    let with = |field: &str, value: Value| {
        let mut args = memory("8Gi", &[]);
        args[field] = value;
        args
    };
    for (args, expected) in [
        (memory("8Gi", &[]), "needs_evidence"),
        (memory("8Gi", &["none"]), "needs_evidence"),
        (with("setting", json!("image")), "not_changeable"),
        (
            text("skill:a", "---\nallowed-tools: Bash\n---\n"),
            "not_changeable",
        ),
        (text("hook:a", "exit 2"), "unknown_value"),
        (
            text("instructions", "use ghp_0123456789abcdefghij"),
            "secret_refused",
        ),
        (with("value", json!("much")), "unknown_value"),
        (
            json!({"project": A, "setting": "model", "value": "gpt-9", "reason": "r"}),
            "unknown_value",
        ),
        (text("env:NPM_TOKEN", "x"), "secret_refused"),
        (text("env:PATH", "/x"), "secret_refused"),
        (
            text("startup_script", "T=ghp_0123456789abcdefghij"),
            "secret_refused",
        ),
        (text("startup_script", &"x".repeat(65_537)), "too_large"),
        (with("value", json!("6Gi")), "no_change"),
        (with("remove", json!(true)), "invalid_argument"),
        (with("reason", json!(" ")), "invalid_argument"),
        (with("project", json!("acme/b")), "project_not_assigned"),
    ] {
        assert_eq!(
            code(stand.propose(&office, args.clone()).await),
            expected,
            "{args}"
        );
    }
    let session = stand.session(&row).await;
    let daemon = row.instance.as_ref().unwrap();
    for (tool, args) in [
        ("propose_worker_setting", memory("8Gi", &[])),
        ("withdraw_worker_proposal", json!({"proposal": "p"})),
    ] {
        let asked = stand.call_from(daemon, &session, tool, args).await;
        assert_eq!(code(asked), "worker_queue");
    }
    stand.listener.settings.set_down(true);
    assert_eq!(
        code(stand.propose(&office, memory("8Gi", &[])).await),
        "busy"
    );
    assert_eq!(stand.audited_settings().await, []);
}

/// US5.1, FR-021, FR-022: the user reads the whole script and what changes in it, and a confirmed one
/// and each variable are values of their own in the cluster.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_is_shown_whole_with_its_difference_and_a_variable_beside_it() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let (first, second) = (
        "set -e\napt-get install -y jq\n",
        "set -e\napt-get install -y yq\n",
    );
    stand
        .confirmed(&office, &mut ws, text("startup_script", first))
        .await;
    stand
        .confirmed(&office, &mut ws, text("env:CACHE", "/c"))
        .await;
    stand.confirmed(&office, &mut ws, text("env:CI", "1")).await;
    stand
        .confirmed(&office, &mut ws, text("env:CACHE", "/d"))
        .await;

    let id = stand
        .proposed(&office, text("startup_script", second))
        .await;
    let asked = question(&mut ws, &id).await;
    let subject = asked["subject"].as_str().unwrap();
    assert!(
        subject.contains("from a script of 2 lines to a script of 2 lines"),
        "{subject}"
    );
    let proposal = &asked["proposal"];
    assert_eq!(
        (&proposal["old_value"], &proposal["new_value"]),
        (&json!(first), &json!(second))
    );
    let lines = proposal["diff"]["hunks"][0]["lines"].as_array().unwrap();
    let lines: Vec<_> = lines
        .iter()
        .map(|l| (l["kind"].as_str().unwrap(), l["text"].as_str().unwrap()))
        .collect();
    assert_eq!(
        lines,
        [
            ("context", "set -e"),
            ("removed", "apt-get install -y jq"),
            ("added", "apt-get install -y yq"),
        ]
    );
    let name = &stand.listener.settings.names()[0];
    let spec = stand.listener.settings.spec(name).unwrap();
    assert_eq!(spec.startup_script.unwrap().value, first);
    let env: Vec<_> = spec
        .env
        .iter()
        .map(|v| (v.name.as_str(), v.value.as_str()))
        .collect();
    assert_eq!(env, [("CI", "1"), ("CACHE", "/d")]);
    let listed = stand
        .call(&office, "list_worker_settings", json!({"project": A}))
        .await
        .unwrap();
    let rows = listed["settings"].as_array().unwrap();
    let rows: Vec<_> = rows[5..]
        .iter()
        .map(|r| {
            (
                r["setting"].as_str().unwrap(),
                r["value"].as_str().unwrap(),
                r["source"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("startup_script", first, "project"),
            ("env:CACHE", "/d", "project"),
            ("env:CI", "1", "project"),
        ]
    );
    let told = stand.answered(&office).await;
    assert_eq!(told[0]["value"], "a script of 2 lines", "{told:?}");
}

/// FR-009: the value `default` of a replaced proposal is told from a removal, which is named so too.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_removal_is_told_from_the_value_default() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let mode = |value: &str| text("env:MODE", value);
    stand.confirmed(&office, &mut ws, mode("a")).await;
    stand.proposed(&office, mode("default")).await;
    let removal = json!({"project": A, "setting": "env:MODE", "remove": true, "reason": "r"});
    for (next, removes) in [(removal, Value::Null), (mode("b"), json!(true))] {
        let id = stand.proposed(&office, next).await;
        let proposal = &question(&mut ws, &id).await["proposal"];
        assert_eq!(
            (&proposal["replaces_value"], &proposal["replaces_removal"]),
            (&json!("default"), &removes)
        );
    }
}
