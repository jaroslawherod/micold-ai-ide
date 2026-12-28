//! What a coordinator reads of its workers (#2996 T030, T032): `get_worker_diagnostics` and
//! `list_worker_settings` over a real orchestrator, a played listener and real daemons.

use micold_core::fleet::daemon_instance::worker_settings::{
    settings_name, SettingChange, SizeSetting,
};
use micold_core::fleet::daemon_instance::{
    AppliedSettings, EndReason, Termination, WorkerSettingsSpec,
};
use micold_core::platform::local_time::rfc3339_utc;
use micold_core::workspaces::repository::identity_label;

use super::*;

/// The status of a pod that runs with `memory` and `cpu`, whose container ended for want of memory
/// at `ended`.
fn runs_with(memory: &str, cpu: &str, ended: Option<i64>) -> DaemonInstanceStatus {
    DaemonInstanceStatus {
        applied: Some(AppliedSettings {
            settings_hash: "abc".into(),
            memory: memory.into(),
            memory_request: None,
            cpu: cpu.into(),
            cpu_request: None,
        }),
        restarts: Some(2),
        pod_name: Some("micold-prov-1-abc".into()),
        last_termination: ended.map(|at| Termination {
            reason: EndReason::OutOfMemory,
            exit_code: Some(137),
            finished_at: rfc3339_utc(at),
            memory_limit: "128Mi".into(),
            memory_request: None,
            for_memory: false,
            pod_name: "micold-prov-1-abc".into(),
            restart_count: 2,
        }),
        ..DaemonInstanceStatus::new(Phase::Ready)
    }
}

impl Stand {
    pub(super) fn says(&self, row: &WorkerRecord, status: DaemonInstanceStatus) {
        let daemon = row.instance.as_ref().unwrap();
        self.listener.play_for(daemon, Play::Refuse(status.into()));
        self.listener.look();
    }

    pub(super) async fn diagnostics(&self, office: &Office, unit: &str) -> Value {
        let args = json!({ "unit": unit });
        let read = self.call(office, "get_worker_diagnostics", args).await;
        read.unwrap()
    }

    async fn settings_of(&self, office: &Office, project: &str) -> Value {
        let args = json!({ "project": project });
        let read = self.call(office, "list_worker_settings", args).await;
        read.unwrap()
    }

    /// The project's object has `memory`, as the change `change` of the runtime wrote it.
    pub(super) fn project_has(&self, memory: &str, change: Option<&str>) {
        let spec = WorkerSettingsSpec {
            project: A.into(),
            memory: Some(SizeSetting {
                value: memory.into(),
                above_limit: None,
            }),
            changes: change
                .map(|id| SettingChange {
                    setting: "memory".into(),
                    id: id.into(),
                })
                .into_iter()
                .collect(),
            ..WorkerSettingsSpec::default()
        };
        let name = settings_name(TenantId::default().as_str(), A);
        self.listener.settings.put(&name, spec);
    }
}

impl Stand {
    /// The project's object has the memory request `value` too, by the change `change`.
    pub(super) fn project_requests(&self, value: &str, change: &str) {
        let name = settings_name(TenantId::default().as_str(), A);
        let mut spec = self.listener.settings.spec(&name).unwrap_or_default();
        spec.project = A.into();
        spec.memory_request = Some(SizeSetting {
            value: value.into(),
            above_limit: None,
        });
        spec.changes.push(SettingChange {
            setting: "memory_request".into(),
            id: change.into(),
        });
        self.listener.settings.put(&name, spec);
    }
}

/// The setting `name` of an answer.
fn setting(answer: &Value, name: &str) -> Value {
    let mut all = answer["settings"].as_array().unwrap().iter();
    all.find(|s| s["setting"] == name).unwrap().clone()
}

/// US1.2, US1.3, FR-002: every field of a worker that ran out of memory and goes on; what was never
/// measured is unknown, and no pod and no daemon is named.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_reads_the_diagnostics_of_its_worker() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    let healthy = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(healthy["unit"], *row.unit);
    assert_eq!(healthy["status"]["state"], "idle", "{healthy}");
    assert_eq!(healthy["status"]["interrupted"], false);
    assert_eq!(healthy.get("last_failure"), None, "{healthy}");
    assert_eq!(healthy["restarts"], "unknown", "the listener said none");
    for (group, field) in [
        ("memory", "now"),
        ("memory", "limit"),
        ("memory", "request"),
        ("cpu", "use"),
    ] {
        assert_eq!(healthy[group][field], "unknown", "{healthy}");
    }
    assert_eq!(healthy["disk_free"], "unknown", "{healthy}");
    assert_eq!(
        setting(&healthy, "memory"),
        json!({"setting": "memory", "value": "unknown",
            "allowed": {"min": "1Gi", "max": "12Gi"}})
    );
    let of_cli = |name| json!({"setting": name, "value": "default", "source": "default"});
    for name in ["model", "effort"] {
        assert_eq!(setting(&healthy, name), of_cli(name));
    }

    let at = stand.now();
    stand.says(&row, runs_with("128Mi", "100m", Some(at)));
    until("it is seen", async || {
        let now = stand.diagnostics(&office, &row.unit).await;
        now.get("last_failure").is_some()
    })
    .await;
    // As its daemon measured them; the report of this one, on a host, has none.
    let measured = r#"UPDATE worker_pods SET memory_peak = 120, memory_peak_at = 7, measurements =
        '{"at":99999999999,"memory_mib":90,"memory_limit_mib":128,"cpu_use_milli":50,"cpu_limit_milli":100,"disk_free_mib":2048}'"#;
    stand.sql(measured).await;
    let worktree = format!("{} / {}", identity_label(A), row.worktree);
    for named in [&row.unit, &worktree] {
        let sick = stand.diagnostics(&office, named).await;
        assert_eq!(
            sick["last_failure"],
            json!({"reason": "out_of_memory", "exit_code": 137, "at": at,
                "cause": "ran out of memory (its limit is 128Mi)"})
        );
        assert_eq!(sick["restarts"], 2);
        assert_eq!(
            sick["memory"],
            json!({"now": "90Mi", "peak": "120Mi", "peak_at": 7, "limit": "128Mi",
                "request": "128Mi", "at": 99_999_999_999_i64})
        );
        assert_eq!(
            sick["cpu"],
            json!({"use": "50m", "limit": "100m", "at": 99_999_999_999_i64})
        );
        assert_eq!(sick["disk_free"], "2Gi");
        assert_eq!(
            setting(&sick, "memory"),
            json!({"setting": "memory", "value": "128Mi", "source": "template",
                "allowed": {"min": "1Gi", "max": "12Gi"}})
        );
        assert_eq!(
            setting(&sick, "memory_request"),
            json!({"setting": "memory_request", "value": "128Mi", "source": "memory_limit",
                "allowed": {"min": "1Gi", "max": "12Gi"}})
        );
        assert_eq!(setting(&sick, "cpu")["allowed"]["max"], "8");
        let text = sick.to_string();
        assert!(!text.contains("micold-prov"), "{text}");
        assert!(!text.contains(row.instance.as_ref().unwrap()), "{text}");
    }
}

/// FR-002: a value that waits for the next pod, whose it is, and how it stands to the limits.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_value_of_the_project_waits_beside_the_one_in_force() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    stand.says(&row, runs_with("128Mi", "100m", None));
    stand
        .sql(
            "INSERT INTO worker_changes (tenant_id, id, project, setting, new_value, by_user, reason, at)
             SELECT tenant_id, 'c0', project, 'memory', '6Gi', 'ada', 'more', 1 FROM worker_pods
             UNION ALL
             SELECT tenant_id, 'c1', project, 'memory', '8Gi', 'ada', 'more', 2 FROM worker_pods",
        )
        .await;
    stand.project_has("8Gi", Some("c1"));
    let memory = async || setting(&stand.diagnostics(&office, &row.unit).await, "memory");
    let waits = memory().await;
    assert_eq!(waits["value"], "128Mi", "{waits}");
    assert_eq!(waits["waiting_value"], "8Gi", "{waits}");
    assert_eq!(waits["source"], "template", "{waits}");
    let listed = async || stand.settings_of(&office, A).await;
    for (has, of) in [("6Gi", Some("project")), ("5Gi", None)] {
        stand.says(&row, runs_with(has, "100m", None));
        let older = memory().await;
        assert_eq!(older["value"], has, "{older}");
        assert_eq!(older.get("source").and_then(Value::as_str), of, "{older}");
    }
    let of_project = setting(&listed().await, "memory");
    assert_eq!(of_project["value"], "8Gi");
    assert_eq!(of_project["source"], "project");

    stand.says(&row, runs_with("8Gi", "100m", None));
    let has = memory().await;
    assert_eq!(
        (&has["value"], &has["source"]),
        (&json!("8Gi"), &json!("project"))
    );
    assert_eq!(has.get("waiting_value"), None);

    stand.project_has("64Gi", Some("c1"));
    let cut = setting(&listed().await, "memory");
    assert_eq!(
        (&cut["value"], &cut["source"]),
        (&json!("12Gi"), &json!("cluster"))
    );
    assert_eq!(cut["mark"], "cut_to_limit");
    stand.project_has("much", Some("c1"));
    let bad = setting(&listed().await, "memory");
    assert_eq!(
        (&bad["value"], &bad["mark"]),
        (&json!("128Mi"), &json!("not_in_effect"))
    );
    assert!(
        bad["because"].as_str().unwrap().contains("quantity"),
        "{bad}"
    );

    stand.listener.settings.set_down(true);
    let unread = memory().await;
    assert_eq!(unread["value"], "8Gi", "of its pod: {unread}");
    assert_eq!(unread.get("source"), None, "{unread}");
    assert_eq!(setting(&listed().await, "memory")["value"], "unknown");
}

/// #3143 FR-023: the processor that a worker has from a template that sets a request below the
/// limit is that limit, and is told as the template's.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_shows_the_processor_limit_of_its_template() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let mut apart = template(4);
    apart.roles.worker.cpu.requests = "1".into();
    apart.roles.worker.cpu.limits = Some("4".into());
    stand.templates.put(TEMPLATE, apart);
    let (row, _) = stand.briefed(&office).await;
    stand.says(&row, runs_with("128Mi", "4000m", None));
    until("the pod's processor is read", async || {
        let now = stand.diagnostics(&office, &row.unit).await;
        setting(&now, "cpu")["source"] == "template"
    })
    .await;
    let now = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(setting(&now, "cpu")["value"], "4", "{now}");
}

/// #3110 FR-019: both memory values of a worker, each with its source and what waits for the next pod.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_shows_its_memory_request_beside_its_limit() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    let mut status = runs_with("8Gi", "100m", None);
    status.applied.as_mut().unwrap().memory_request = Some("4Gi".into());
    stand.says(&row, status);
    stand.project_has("8Gi", Some("c1"));
    stand.project_requests("2Gi", "c2");
    stand
        .sql(
            "INSERT INTO worker_changes (tenant_id, id, project, setting, new_value, by_user, reason, at)
             SELECT tenant_id, 'c0', project, 'memory_request', '4Gi', 'ada', 'less', 1 FROM worker_pods
             UNION ALL
             SELECT tenant_id, 'c2', project, 'memory_request', '2Gi', 'ada', 'less', 2 FROM worker_pods",
        )
        .await;
    let shown = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(shown["memory"]["request"], "4Gi", "{shown}");
    assert_eq!(
        setting(&shown, "memory_request"),
        json!({"setting": "memory_request", "value": "4Gi", "source": "project",
            "waiting_value": "2Gi", "allowed": {"min": "1Gi", "max": "12Gi"}})
    );
    assert_eq!(setting(&shown, "memory")["value"], "8Gi", "{shown}");
}

/// FR-002: the model that a start named is that of its worker, and no source of the project.
#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_a_start_named_is_chosen_at_start() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let args = json!({"project": A, "branch": "feat/one", "model": "opus"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let chosen = json!({"setting": "model", "value": "opus", "source": "chosen_at_start"});
    let row = stand.worker_when("it is accepted", |_| true).await;
    let starting = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(setting(&starting, "model"), chosen, "{starting}");
    stand.worker_when("it runs", |w| w.briefed).await;
    let runs = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(setting(&runs, "model"), chosen, "{runs}");
    assert_eq!(setting(&runs, "effort")["source"], "default", "{runs}");
}

/// US1.2: an error comes with its exit code, an eviction as one.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_failure_is_an_error_with_its_exit_code_or_an_eviction() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    for (reason, code, said, cause) in [
        (
            EndReason::Error,
            3,
            "error",
            "ended with an error (exit code 3)",
        ),
        (
            EndReason::Evicted,
            137,
            "evicted",
            "was evicted by the cluster",
        ),
    ] {
        stand.leaps(5).await;
        let at = stand.now();
        let mut status = runs_with("128Mi", "100m", Some(at));
        let end = status.last_termination.as_mut().unwrap();
        (end.reason, end.exit_code) = (reason, Some(code));
        stand.says(&row, status);
        until(said, async || {
            let now = stand.diagnostics(&office, &row.unit).await;
            now["last_failure"]["reason"] == said
        })
        .await;
        let now = stand.diagnostics(&office, &row.unit).await;
        assert_eq!(
            now["last_failure"],
            json!({"reason": said, "exit_code": code, "at": at, "cause": cause})
        );
    }
}

/// US1.2: while a worker starts, what keeps its pod off is its last failure, with its time.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_without_room_and_one_that_could_not_start_say_so() {
    for (status, said, cause) in [
        (
            waits(Reason::Unschedulable),
            "no_room",
            "no node has room for its size",
        ),
        (
            waits(Reason::ImagePull),
            "could_not_start",
            "its image could not be pulled",
        ),
    ] {
        let (stand, office) = Stand::with_office().await;
        stand.listener.play(Play::Refuse(status.into()));
        let args = json!({"project": A, "branch": "x"});
        stand.call(&office, "create_worktree", args).await.unwrap();
        let row = stand.worker_when("it is accepted", |_| true).await;
        until("it is told", async || {
            let now = stand.diagnostics(&office, &row.unit).await;
            now["last_failure"]["reason"] == said
        })
        .await;
        let failure = stand.diagnostics(&office, &row.unit).await["last_failure"].clone();
        assert!(
            failure["cause"].as_str().unwrap().contains(cause),
            "{failure}"
        );
        assert!(failure["at"].is_i64(), "{failure}");
    }
}

/// The row of a worker stays once it is released, as while the cluster does not delete its pod.
const KEEP_ROWS: &str = "CREATE TRIGGER keep_rows BEFORE DELETE ON worker_pods
     BEGIN SELECT RAISE(ABORT, 'kept by the test'); END";

/// US1.2, FR-002: a start that ended without a worker is stopped, and says what it failed of, until
/// its pod is released.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_the_repository_refused_is_stopped_with_its_cause() {
    let (stand, office) = Stand::with_office().await;
    stand.sql(KEEP_ROWS).await;
    let nowhere = stand.listener.remotes.path().join("not found");
    *stand.listener.base.lock().unwrap() = nowhere.display().to_string();
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let ends = |w: &WorkerRecord| w.state == WorkerState::Releasing;
    let row = stand.worker_when("the start failed", ends).await;
    assert_eq!(row.cause.as_deref(), Some("worker.pod.clone_refused"));
    let over = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(over["status"]["state"], "stopped", "{over}");
    let failure = &over["last_failure"];
    assert_eq!(failure["reason"], "could_not_start", "{over}");
    let cause = failure["cause"].as_str().unwrap();
    assert!(
        cause.starts_with("the repository refused the clone: "),
        "{cause}"
    );
}

/// A start that was cancelled is stopped too, and failed of nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_start_is_stopped() {
    let (stand, office) = Stand::with_office().await;
    stand.sql(KEEP_ROWS).await;
    stand.listener.play(Play::HoldBack);
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let row = stand
        .worker_when("its pod is held back", |w| w.instance.is_some())
        .await;
    let starting = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(starting["status"]["state"], "starting", "{starting}");
    let args = json!({ "session": row.unit });
    stand.call(&office, "close_unit", args).await.unwrap();
    let over = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(over["status"]["state"], "stopped", "{over}");
    assert_eq!(over["over"], "closed", "{over}");
    assert_eq!(over.get("last_failure"), None, "{over}");
}

/// FR-001: a worker of another coordinator is no unit of this one, and a worker reads nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_of_another_coordinator_is_unknown() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    let read = async |session: &str, daemon: &str, tool: &str, args: Value| {
        let asked = stand.call_from(daemon, session, tool, args).await;
        asked.map_err(|refused| refused.code)
    };
    let unit = json!({ "unit": row.unit });
    let session = stand.session(&row).await;
    let daemon = row.instance.as_ref().unwrap();
    let refused = Err("worker_queue".to_owned());
    let of_worker = read(&session, daemon, "get_worker_diagnostics", unit.clone()).await;
    assert_eq!(of_worker, refused);
    let of_worker = read(
        &session,
        daemon,
        "list_worker_settings",
        json!({"project": A}),
    )
    .await;
    assert_eq!(of_worker, refused);
    // A session that is no coordinator's and no worker's, on either daemon.
    let plain = "0b7e2c1a-5d3f-4c8e-9a6b-1f2e3d4c5b6a";
    for on in [daemon, &office.daemon] {
        let asked = read(plain, on, "get_worker_diagnostics", unit.clone()).await;
        assert_eq!(asked, refused);
        let asked = read(plain, on, "list_worker_settings", json!({"project": A})).await;
        assert_eq!(asked, refused);
    }

    let of_office = async |tool: &str, args: Value| {
        read(&office.session, &office.daemon, tool, args)
            .await
            .unwrap_err()
    };
    let bad = of_office("get_worker_diagnostics", json!({"unit": " "})).await;
    assert_eq!(bad, "invalid_argument");
    let foreign = of_office("list_worker_settings", json!({"project": "acme/b"})).await;
    assert_eq!(foreign, "project_not_assigned");
    stand
        .sql("UPDATE worker_pods SET coordinator = 'other'")
        .await;
    stand
        .sql(
            "INSERT INTO coordinators (tenant_id, id, name, created_at)
             SELECT tenant_id, 'other', 'other', 0 FROM worker_pods",
        )
        .await;
    stand.sql("UPDATE units SET coordinator_id = 'other'").await;
    assert_eq!(of_office("get_worker_diagnostics", unit).await, "not_found");
}

/// FR-001: a worker that is over is read until its pod is released, and then no more.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_is_over_is_read_until_its_pod_is_released() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let draft = stand.worktree(&row).join("draft");
    std::fs::write(&draft, "x").unwrap();
    stand.close(&office, &row).await;
    stand
        .worker_when("it is kept without its pod", |w| {
            w.state == WorkerState::Kept && w.pod == PodAt::Away
        })
        .await;
    let kept = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(kept["unit"], *row.unit);
    assert_eq!(kept["over"], "closed", "{kept}");
    // Its work is saved once its session was started again.
    let ask = json!({"id": 1, "type": "start_worker_session", "unit": row.unit});
    let started = stand.api.client().await.ask(ask).await;
    assert_eq!(started["type"], "ok", "{started}");
    stand
        .worker_when("its pod is back", |w| w.pod == PodAt::Present)
        .await;
    std::fs::remove_file(draft).unwrap();
    stand.push(&stand.worktree(&row));
    until("it is released", async || {
        stand.later(61);
        stand.settle().await;
        stand.workers().await.is_empty()
    })
    .await;
    let args = json!({ "unit": row.unit });
    let gone = stand.call(&office, "get_worker_diagnostics", args).await;
    assert_eq!(gone.unwrap_err().code, "not_found");
}

/// FR-003: a worker that is away shows its last values with their time, and that nobody knows why.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_is_away_shows_its_last_values() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    stand.stays_away(&row).await;
    stand
        .sql(r#"UPDATE worker_pods SET measurements = '{"at":99999999999,"memory_mib":90}'"#)
        .await;
    stand.listener.instances.set_down(true);
    let away = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(away["status"]["state"], "unreachable", "{away}");
    assert_eq!(away["last_failure"]["reason"], "unknown", "{away}");
    assert!(away["last_failure"]["at"].is_i64(), "{away}");
    assert_eq!(
        (&away["memory"]["now"], &away["memory"]["at"]),
        (&json!("90Mi"), &json!(99_999_999_999_i64))
    );
    assert_eq!(away["restarts"], "unknown");
}

/// FR-004: a token that is in what failed is masked.
#[tokio::test(flavor = "multi_thread")]
async fn a_known_token_is_masked_in_what_failed() {
    const TOKEN: &str = "github_pat_diagnostics_0123456789";
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    let mut ws = stand.api.client().await;
    let added = ws
        .ask(json!({"id": 1, "type": "add_github_token", "name": "other", "value": TOKEN}))
        .await;
    assert!(added["tokens"].is_array(), "{added}");
    stand
        .sql(
            r#"UPDATE worker_pods SET failure = '{"kind":"out_of_memory","at":1,"source":"x",
            "limit":"github_pat_diagnostics_0123456789","attempt":0,"told":true}'"#,
        )
        .await;
    let read = stand.diagnostics(&office, &row.unit).await;
    let cause = read["last_failure"]["cause"].as_str().unwrap();
    assert!(cause.starts_with("ran out of memory"), "{cause}");
    assert!(!read.to_string().contains(TOKEN), "{read}");
}

/// FR-040: the project's evidence, of every coordinator; the unit only of the reader's own workers.
/// The two lists of what is not proposed and not changed yet are empty.
#[tokio::test(flavor = "multi_thread")]
async fn the_settings_of_a_project_come_with_its_limits_and_evidence() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.briefed(&office).await;
    let at = stand.now();
    stand.says(&row, runs_with("128Mi", "100m", Some(at)));
    until("it is evidence", async || {
        !stand.settings_of(&office, A).await["evidence"]
            .as_array()
            .unwrap()
            .is_empty()
    })
    .await;
    let listed = stand.settings_of(&office, &identity_label(A)).await;
    assert_eq!(
        listed["limits"],
        json!({"memory": {"min": "1Gi", "max": "12Gi"}, "cpu": {"min": "500m", "max": "8"}})
    );
    assert_eq!(
        (&listed["proposals"], &listed["changes"]),
        (&json!([]), &json!([]))
    );
    let names: Vec<&Value> = listed["settings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["setting"])
        .collect();
    assert_eq!(
        names,
        ["memory", "memory_request", "cpu", "model", "effort"]
    );
    let mut own = listed["evidence"][0].clone();
    assert!(own["id"].is_string(), "{own}");
    own.as_object_mut().unwrap().remove("id");
    assert_eq!(
        own,
        json!({"kind": "out_of_memory", "measured": "all of it killed", "value_in_force": "128Mi",
            "request_in_force": "128Mi", "exit_code": 137, "task": task, "unit": row.unit, "count": 1, "first_at": at, "last_at": at})
    );
    stand
        .sql("UPDATE worker_evidence SET coordinator = 'other'")
        .await;
    let foreign = stand.settings_of(&office, A).await["evidence"][0].clone();
    assert_eq!(foreign.get("unit"), None, "{foreign}");
    assert_eq!(foreign["task"], *task);
}
