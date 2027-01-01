//! The model and the effort that a user confirmed for a project bind the workers that start then
//! (#2996 T054, FR-020, US4), over a real orchestrator, a played listener and real daemons.

use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::worker_tuning_write::object;
use super::*;

impl Stand {
    /// The project has these values, as if a user had confirmed them.
    fn has(&self, values: Value) {
        let mut spec = json!({ "project": A });
        let fields = values.as_object().unwrap().clone();
        spec.as_object_mut().unwrap().extend(fields);
        let spec = serde_json::from_value(spec).unwrap();
        self.listener.settings.put(&object(), spec);
    }

    /// `create_worktree` on `branch`, with more arguments.
    async fn starts(
        &self,
        office: &Office,
        branch: &str,
        with: Value,
    ) -> Result<Value, CoordinatorCallError> {
        let mut args = json!({"project": A, "branch": branch});
        let more = with.as_object().unwrap().clone();
        args.as_object_mut().unwrap().extend(more);
        self.call(office, "create_worktree", args).await
    }

    /// The model and the effort of the worker on `branch`, each with its source.
    async fn picks(&self, office: &Office, branch: &str) -> [String; 2] {
        let mut all = self.workers().await.into_iter();
        let row = all.find(|row| row.branch == branch).unwrap();
        let args = json!({ "unit": row.unit });
        let read = self.call(office, "get_worker_diagnostics", args).await;
        let read = read.unwrap();
        [3, 4].map(|at| {
            let of = &read["settings"][at];
            let text = |field: &str| of[field].as_str().unwrap().to_owned();
            format!("{} {}", text("value"), text("source"))
        })
    }
}

/// US4.2, US4.5: with a confirmed model and effort a start that names none gets them, also before the
/// default for the coordinator's workers and that of Settings; one that names another gets no worker.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmed_model_binds_the_starts_of_the_project() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let mut ws = stand.api.client().await;
    let defaults = json!({"id": 1, "type": "set_coordinator_choices",
        "coordinator": office.coordinator, "choices": {"worker_model": "haiku", "worker_effort": "low"}});
    let set = ws.ask(defaults).await;
    assert_eq!(set["type"], "coordinator", "{set}");
    let free = json!({"model": "sonnet"});
    stand.starts(&office, "feat/free", free).await.unwrap();
    let picks = stand.picks(&office, "feat/free").await;
    assert_eq!(picks, ["sonnet chosen_at_start", "low chosen_at_start"]);

    stand.has(json!({"model": {"value": "opus"}}));
    let workers = stand.workers().await.len();
    for named in ["haiku", "default"] {
        let refused = stand.starts(&office, "feat/no", json!({ "model": named }));
        let refused = refused.await.unwrap_err();
        assert_eq!(refused.code, "project_value", "{refused:?}");
        for part in ["opus", "propose_worker_setting", "model"] {
            assert!(refused.message.contains(part), "{refused:?}");
        }
    }
    assert_eq!(stand.workers().await.len(), workers, "no worker is made");
    let with = json!({"effort": "max"});
    stand.starts(&office, "feat/one", with).await.unwrap();
    let picks = stand.picks(&office, "feat/one").await;
    assert_eq!(picks, ["opus project", "max chosen_at_start"]);
    let row = async || {
        let mut all = stand.workers().await.into_iter();
        all.find(|row| row.branch == "feat/one").unwrap()
    };
    until("it runs", async || {
        let row = row().await;
        row.state == WorkerState::Running && row.briefed
    })
    .await;
    let runs = crate::ws_default_models::starts::runs_on(&stand.worktree(&row().await));
    assert_eq!(runs, (Some("opus".into()), Some("max".into())));
    let picks = stand.picks(&office, "feat/one").await;
    assert_eq!(picks, ["opus project", "max chosen_at_start"], "it runs");

    // A queued task names none.
    stand.has(json!({"model": {"value": "sonnet"}, "effort": {"value": "high"}}));
    let task = stand.enqueue(&office, "two").await;
    let start = json!({ "task": task });
    stand.call(&office, "start_task", start).await.unwrap();
    let all = stand.workers().await;
    let of_task = all.iter().find(|row| row.task.is_some()).unwrap();
    let picks = stand.picks(&office, &of_task.branch).await;
    assert_eq!(picks, ["sonnet project", "high project"]);
    // US4.4: what runs keeps its model.
    let picks = stand.picks(&office, "feat/one").await;
    assert_eq!(picks, ["opus project", "max chosen_at_start"]);
}

/// FR-020: an open proposal is no value, and a terminal session takes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_proposal_and_a_terminal_session_bind_nothing() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let open = json!({"project": A, "setting": "model", "value": "opus", "reason": "r"});
    stand
        .call(&office, "propose_worker_setting", open)
        .await
        .unwrap();
    let haiku = json!({"model": "haiku"});
    stand
        .starts(&office, "feat/one", haiku.clone())
        .await
        .unwrap();
    let picks = stand.picks(&office, "feat/one").await;
    assert_eq!(picks, ["haiku chosen_at_start", "default default"]);

    stand.has(json!({"model": {"value": "opus"}}));
    let terminal = json!({"structured": false});
    stand.starts(&office, "feat/two", terminal).await.unwrap();
    let picks = stand.picks(&office, "feat/two").await;
    assert_eq!(picks, ["default default", "default default"]);
}

/// FR-020: a new prompt for a worker that runs is no way around it; without a model it changes none.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_prompt_does_not_change_the_model_past_the_project() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let reference = format!("{} / feat/one", A.rsplit('/').next().unwrap());
    stand.has(json!({"model": {"value": "opus"}}));
    let prompt = async |more: Value| {
        let mut args = json!({"ref": reference, "prompt": "go on"});
        let more = more.as_object().unwrap().clone();
        args.as_object_mut().unwrap().extend(more);
        stand.call(&office, "create_session", args).await
    };
    let refused = prompt(json!({"model": "haiku"})).await.unwrap_err();
    assert_eq!(refused.code, "project_value", "{refused:?}");
    prompt(json!({})).await.unwrap();
    // A model named while that turn runs waits for its end and answers Ok.
    until("its turn ended", async || !stand.in_turn(&row)).await;
    let args = json!({ "unit": row.unit });
    let read = stand.call(&office, "get_worker_diagnostics", args).await;
    let read = read.unwrap();
    assert_eq!(read["settings"][3]["value"], "default", "{read}");
    // What the project has, or has no value for, goes on to the session, whose stand-in `claude`
    // answers no such change.
    for named in [json!({"model": "opus"}), json!({"effort": "low"})] {
        let sent = prompt(named).await.unwrap_err();
        assert_eq!(sent.code, "internal", "{sent:?}");
    }
}

/// Whether a user confirmed a value cannot be told while the cluster does not answer: nothing starts,
/// and a queued task stays in the queue.
#[tokio::test(flavor = "multi_thread")]
async fn no_worker_starts_while_the_projects_values_cannot_be_read() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = stand.enqueue(&office, "two").await;
    stand.listener.settings.set_down(true);
    let refused = stand.starts(&office, "feat/one", json!({})).await;
    let refused = refused.unwrap_err();
    assert_eq!(refused.code, "no_capacity", "{refused:?}");
    let start = json!({ "task": task });
    let refused = stand.call(&office, "start_task", start.clone()).await;
    assert_eq!(refused.unwrap_err().code, "no_capacity");
    assert_eq!(stand.workers().await.len(), 0);
    let row = stand.task(&office, &task).await;
    assert_eq!(row["phase"], "todo", "{row}");
    // A terminal session asks nothing of the values.
    let terminal = json!({"structured": false});
    stand.starts(&office, "feat/two", terminal).await.unwrap();
    stand.listener.settings.set_down(false);
    stand.call(&office, "start_task", start).await.unwrap();
}

/// The cluster is asked only for the values of a project that is registered: a call may name any text,
/// and what is read of a project is kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_reads_no_values_of_a_project_that_is_not_there() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let nowhere = json!({"project": "github.com/acme/nowhere", "branch": "feat/one"});
    let refused = stand.call(&office, "create_worktree", nowhere).await;
    refused.unwrap_err();
    let unknown = json!({"task": "t-nowhere"});
    let refused = stand.call(&office, "start_task", unknown).await;
    refused.unwrap_err();
    stand.starts(&office, "feat/one", json!({})).await.unwrap();
    let asked = stand.listener.settings.asked();
    assert_eq!(asked, [object()].into(), "only the registered one");
}
