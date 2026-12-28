//! #2996 end to end (T028, T034, T043, T048, T057, T064, T073) and #3110: a real orchestrator, and the worker's real daemon whose
//! sampler reads a cgroup, over their real link.

use micold_core::coordination::worker_tuning::EvidenceKind;
use micold_core::fleet::daemon_instance::worker_settings::{pod_values, SizeSetting};
use micold_core::fleet::worker_file::WorkerFile;
use micold_core::platform::memory::CgroupSource;
use micold_core::sessions::session::SessionLocation;
use micold_daemon::platform::memory::Sampler;

use super::worker_tuning_write::{answer, listed_changes, revert};
use super::*;

/// SC: a process in the worker's pod is killed for want of memory. Its coordinator gets one
/// message, the project has the evidence, and the worker goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_kill_that_the_workers_daemon_counts_reaches_its_coordinator_as_one_message() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.briefed(&office).await;
    let cgroup = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(cgroup.path().join(name), text).unwrap();
    write("memory.max", "4294967296\n");
    write("memory.current", "4080218931\n");
    write("memory.stat", "inactive_file 0\n");
    write("memory.events", "oom 0\noom_kill 0\n");
    let state = stand.state_of(row.instance.as_ref().unwrap());
    let mut sampler = Sampler::new(Box::new(CgroupSource::new(cgroup.path())), state, None);
    sampler.tick();
    write("memory.events", "oom 1\noom_kill 1\n");
    sampler.tick();
    let failed = |told: &[(String, Value)]| {
        let of_it = told.iter().filter(|(event, _)| event == "worker_failed");
        of_it.map(|(_, body)| body.clone()).collect::<Vec<_>>()
    };
    until("its coordinator is told", async || {
        !failed(&stand.told(&office).await).is_empty()
    })
    .await;
    sampler.tick();
    stand.leaps(60).await;
    tokio::time::sleep(LOOK * 20).await;

    let told = failed(&stand.told(&office).await);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["task"], &told[0]["unit"]),
        (&json!(task), &json!(row.unit))
    );
    assert_eq!(
        (&told[0]["reason"], &told[0]["limit"]),
        (&json!("out_of_memory"), &json!("4Gi"))
    );
    let evidence = stand.evidence().await;
    let of = |kind| {
        let mut of_kind = evidence.iter().filter(|r| r.last.kind == kind);
        let record = of_kind.next().unwrap_or_else(|| panic!("{evidence:?}"));
        (
            record.count,
            record.unit.clone(),
            record.last.value_in_force.clone(),
        )
    };
    let once = (1, row.unit.clone(), "4Gi".to_owned());
    assert_eq!(of(EvidenceKind::OutOfMemory), once);
    assert_eq!(
        of(EvidenceKind::MemoryUse),
        once,
        "its peak is above 90% of the limit"
    );
    assert_eq!(evidence.len(), 2);
    let health = stand.health(&row).await;
    assert_eq!(health.memory_peak_mib, Some(3891));
    let now = stand.worker_when("it is there", |_| true).await;
    assert_eq!(
        (now.state, now.unlinked_since),
        (WorkerState::Running, None)
    );
}

/// US1.3: the coordinator reads, over its own daemon's link, what the worker's daemon measured, and
/// what the project's next workers get.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_reads_what_the_workers_daemon_measured() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.briefed(&office).await;
    let cgroup = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(cgroup.path().join(name), text).unwrap();
    write("memory.max", "4294967296\n");
    write("memory.current", "1073741824\n");
    write("memory.stat", "inactive_file 0\n");
    write("memory.events", "oom 0\noom_kill 0\n");
    let state = stand.state_of(row.instance.as_ref().unwrap());
    let mut sampler = Sampler::new(Box::new(CgroupSource::new(cgroup.path())), state, None);
    sampler.tick();
    write("memory.current", "536870912\n");
    write("memory.events", "oom 1\noom_kill 1\n");
    sampler.tick();
    let read = async || {
        let args = json!({ "unit": row.unit });
        stand
            .call(&office, "get_worker_diagnostics", args)
            .await
            .unwrap()
    };
    until("it is measured", async || {
        read().await["memory"]["now"] == "512Mi"
    })
    .await;
    let worker = read().await;
    assert_eq!(worker["memory"]["peak"], "1Gi", "{worker}");
    assert_eq!(worker["memory"]["limit"], "4Gi", "{worker}");
    assert!(worker["memory"]["at"].is_i64(), "{worker}");
    assert_eq!(worker["status"], stand.task(&office, &task).await["worker"]);
    assert_eq!(worker["settings"][0]["value"], "4Gi", "{worker}");
    until("its failure is seen", async || {
        read().await["last_failure"]["reason"] == "out_of_memory"
    })
    .await;

    let args = json!({ "project": A });
    let project = stand.call(&office, "list_worker_settings", args).await;
    let project = project.unwrap();
    assert_eq!(project["settings"][0]["value"], "128Mi", "{project}");
    assert_eq!(project["settings"][0]["source"], "template");
    assert_eq!(project["evidence"][0]["kind"], "out_of_memory");
    assert_eq!(project["evidence"][0]["unit"], *row.unit);
}

impl Stand {
    /// A worker with 4Gi whose daemon counted a kill, which is evidence; its cgroup has to stay.
    async fn with_a_kill() -> (Self, Office, tempfile::TempDir) {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let mut template = template(4);
        template.roles.worker.memory = serde_json::from_value(json!({"requests": "4Gi"})).unwrap();
        stand.templates.put(TEMPLATE, template);
        let (row, _) = stand.briefed(&office).await;
        let cgroup = tempfile::tempdir().unwrap();
        let write =
            |name: &str, text: &str| std::fs::write(cgroup.path().join(name), text).unwrap();
        write("memory.max", "4294967296\n");
        write("memory.current", "1073741824\n");
        write("memory.stat", "inactive_file 0\n");
        write("memory.events", "oom 0\noom_kill 0\n");
        let state = stand.state_of(row.instance.as_ref().unwrap());
        let mut sampler = Sampler::new(Box::new(CgroupSource::new(cgroup.path())), state, None);
        sampler.tick();
        write("memory.events", "oom 1\noom_kill 1\n");
        sampler.tick();
        until("its failure is evidence", async || {
            stand.project_settings(&office).await["evidence"][0]["kind"] == "out_of_memory"
        })
        .await;
        (stand, office, cgroup)
    }

    /// The open proposal of 8Gi for its project, by that evidence.
    async fn more_is_proposed(&self, office: &Office) -> Value {
        let project = self.project_settings(office).await;
        let propose = json!({"project": A, "setting": "memory", "value": "8Gi",
            "reason": "its tests were killed", "evidence": [project["evidence"][0]["id"]]});
        let made = self.call(office, "propose_worker_setting", propose).await;
        made.unwrap()["proposal"].clone()
    }

    async fn project_settings(&self, office: &Office) -> Value {
        let read = self
            .call(office, "list_worker_settings", json!({ "project": A }))
            .await;
        read.unwrap()
    }
}

/// T043, FR-007, FR-008, SC-003: the worker's daemon counts a kill, the coordinator proposes more
/// memory over its own daemon's link, the user declines it over the client's socket: the coordinator
/// has one answer, and nothing has changed.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_that_the_user_declines_changes_nothing() {
    let (stand, office, _cgroup) = Stand::with_a_kill().await;
    let before = stand.project_settings(&office).await;
    let instances = || {
        let all = stand.listener.instances.all().into_iter();
        all.map(|(name, view)| format!("{name} {:?}", view.spec))
            .collect::<Vec<_>>()
    };
    let pods = (instances(), stand.workers().await.len());

    let id = stand.more_is_proposed(&office).await;
    let mut ws = stand.api.client().await;
    let answer = json!({"id": 1, "type": "answer_worker_proposal", "proposal": id,
        "answer": "decline", "note": "split the tests"});
    let answered = ws.ask(answer).await;
    assert_eq!(
        answered["outcome"],
        json!({"outcome": "declined"}),
        "{answered}"
    );

    let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
    let events = inbox["events"].as_array().unwrap().iter();
    let its: Vec<&Value> = events
        .filter(|event| event["type"] == "worker_proposal_answered")
        .collect();
    assert_eq!(its.len(), 1, "{inbox}");
    let body = its[0]["body"].as_str().unwrap();
    assert!(
        body.contains("declined") && body.contains("split the tests"),
        "{body}"
    );
    assert_eq!(
        stand.project_settings(&office).await["settings"],
        before["settings"]
    );
    assert_eq!(
        stand.project_settings(&office).await["proposals"],
        json!([])
    );
    assert_eq!((instances(), stand.workers().await.len()), pods);
    assert_eq!(stand.listener.settings.names(), Vec::<String>::new());
}

/// T048, US2.2, SC-004: the worker's daemon counts a kill, the coordinator proposes more memory over
/// its own daemon's link, the user confirms it over the client's socket: the project's resource has
/// the value, the change is listed once and told once, and no pod is touched.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_that_the_user_confirms_is_in_the_projects_resource() {
    let (stand, office, _cgroup) = Stand::with_a_kill().await;
    let row = stand.workers().await.remove(0);
    let named = instance_name(row.instance.as_ref().unwrap());
    let coordinators = instance_name(&office.daemon);
    let untouched = format!("{:?}", stand.listener.instances.instance(&coordinators));
    let proposal = stand.more_is_proposed(&office).await;
    let mut ws = stand.api.client().await;
    let answer = json!({"id": 1, "type": "answer_worker_proposal", "proposal": proposal,
        "answer": "confirm"});
    let answered = ws.ask(answer).await;
    assert_eq!(
        answered["outcome"],
        json!({"outcome": "confirmed"}),
        "{answered}"
    );

    let instance = stand.listener.instances.instance(&named).unwrap();
    let refers = instance.spec.worker_settings_ref.unwrap().name;
    let values = stand.listener.settings.spec(&refers).unwrap();
    assert_eq!(
        values.memory.unwrap().value,
        "8Gi",
        "what its next pod is made from"
    );
    let changes = read(stand.dir(), |db| {
        let rows = db.block_on(async {
            sqlx::query_as::<_, (String, String, String, String)>(
                "SELECT id, proposal, new_value, by_user FROM worker_changes",
            )
            .fetch_all(db.pool())
            .await
        });
        rows.unwrap().unwrap()
    })
    .await;
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].0, values.changes[0].id);
    assert_eq!(
        (
            json!(changes[0].1),
            changes[0].2.as_str(),
            changes[0].3.as_str()
        ),
        (proposal, "8Gi", "test")
    );
    let read = stand
        .call(&office, "list_worker_settings", json!({"project": A}))
        .await;
    let read = read.unwrap();
    assert_eq!(read["settings"][0]["value"], "8Gi", "{read}");
    assert_eq!(read["settings"][0]["source"], "project", "{read}");
    assert_eq!(read["proposals"], json!([]), "{read}");
    let worker = stand
        .call(&office, "get_worker_diagnostics", json!({"unit": row.unit}))
        .await
        .unwrap();
    let size = &worker["settings"][0];
    assert_eq!(
        (&size["value"], &size["waiting_value"]),
        (&json!("4Gi"), &json!("8Gi")),
        "{worker}"
    );
    let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
    let events = inbox["events"].as_array().unwrap().iter();
    let its: Vec<&Value> = events
        .filter(|event| event["type"] == "worker_proposal_answered")
        .collect();
    assert_eq!(its.len(), 1, "{inbox}");
    assert!(
        its[0]["body"].as_str().unwrap().contains("confirmed"),
        "{inbox}"
    );
    until("the killed worker is suspended", async || {
        stand.is_suspended(&row)
    })
    .await;
    let of_coordinator = stand.listener.instances.instance(&coordinators);
    assert_eq!(format!("{of_coordinator:?}"), untouched);
}

/// #3110 T024, SC-005: a larger limit and a request below it are proposed over the coordinator's own
/// daemon and confirmed over the client's socket; the limit taken back cuts the request to what is
/// left, and that is taken back too.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_and_a_larger_limit_are_confirmed_and_the_limit_is_taken_back() {
    let (stand, office, _cgroup) = Stand::with_a_kill().await;
    let mut ws = stand.api.client().await;
    let more = stand.more_is_proposed(&office).await;
    let lower = json!({"project": A, "setting": "memory_request", "value": "3Gi",
        "reason": "it uses less most of the time"});
    let lower = stand.proposed(&office, lower).await;
    for id in [more.as_str().unwrap(), &lower] {
        let done = answer(&mut ws, id, "confirm").await;
        assert_eq!(done["outcome"], json!({"outcome": "confirmed"}), "{done}");
    }
    let values = stand.values().unwrap();
    let of = |size: Option<SizeSetting>| size.unwrap().value;
    assert_eq!(
        (of(values.memory), of(values.memory_request)),
        ("8Gi".into(), "3Gi".into())
    );

    // Without its own request the next pod would have 8Gi, for which nothing speaks.
    let raised = json!({"project": A, "setting": "memory_request", "remove": true,
        "reason": "all of it"});
    let refused = stand.call(&office, "propose_worker_setting", raised).await;
    assert_eq!(refused.unwrap_err().code, "needs_evidence");
    let mut all = listed_changes(&mut ws).await;
    assert_eq!(all.len(), 2, "{all:?}");
    let of_limit = all.remove(1);
    assert_eq!(
        (&of_limit["setting"], &of_limit["in_force"]),
        (&json!("memory"), &json!(true))
    );
    // The administrator's limit fell below the request meanwhile: the revert is not refused.
    let mut template = template(4);
    template.roles.worker.memory = serde_json::from_value(json!({"requests": "2Gi"})).unwrap();
    stand.templates.put(TEMPLATE, template);
    let rows = async || {
        let all = stand.project_settings(&office).await["settings"].clone();
        [all[0].clone(), all[1].clone()]
    };
    for (change, limit, request, mark) in [
        (
            of_limit["id"].clone(),
            "2Gi",
            "2Gi",
            json!("cut_to_memory_limit"),
        ),
        (Value::Null, "8Gi", "3Gi", Value::Null),
    ] {
        // The second one takes the revert back.
        let change = match change {
            Value::Null => listed_changes(&mut ws).await[0]["id"].clone(),
            id => id,
        };
        let done = revert(&mut ws, change.as_str().unwrap()).await;
        assert_eq!(done["outcome"], json!({"outcome": "reverted"}), "{done}");
        let [of_limit, of_request] = rows().await;
        assert_eq!(of_limit["value"], limit, "{of_limit}");
        assert_eq!(of_request["value"], request, "{of_request}");
        assert_eq!(of_request["mark"], mark, "{of_request}");
        assert_eq!(of_request["source"], "project", "{of_request}");
    }
}

/// T057, US3.5, US4.2, SC-005: the user takes a confirmed change back over the client's socket: the
/// project's resource has the value before it, which was none. And once a model is confirmed, a start
/// on another one makes no worker, while one that names none runs on it.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_taken_back_and_a_confirmed_model_binds() {
    let (stand, office, _cgroup) = Stand::with_a_kill().await;
    let mut ws = stand.api.client().await;
    let before = stand.project_settings(&office).await["settings"].clone();
    // The killed worker may be on its way to another pod in between.
    let instances = || {
        let all = stand.listener.instances.all().into_iter();
        all.map(|(name, _)| name).collect::<Vec<_>>()
    };
    let there = instances();
    let more = stand.more_is_proposed(&office).await;
    let answer = json!({"id": 1, "type": "answer_worker_proposal", "proposal": more,
        "answer": "confirm"});
    let answered = ws.ask(answer).await;
    assert_eq!(answered["outcome"]["outcome"], "confirmed", "{answered}");

    let ask = json!({"id": 2, "type": "worker_settings", "project": A});
    let shown = ws.ask(ask.clone()).await;
    let change = &shown["settings"]["changes"][0];
    assert_eq!(change["in_force"], true, "{shown}");
    let revert = json!({"id": 3, "type": "revert_worker_change", "change": change["id"]});
    let done = ws.ask(revert.clone()).await;
    assert_eq!(done["outcome"]["outcome"], "reverted", "{done}");
    let again = ws.ask(revert).await;
    assert_eq!(again["outcome"]["outcome"], "not_in_force", "{again}");
    let now = stand.project_settings(&office).await["settings"].clone();
    assert_eq!(now, before);
    let shown = ws.ask(ask).await;
    let changes = shown["settings"]["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2, "{shown}");
    assert_eq!(changes[0]["reverts"], changes[1]["id"], "{shown}");
    assert_eq!(instances(), there);

    let model = json!({"project": A, "setting": "model", "value": "opus", "reason": "it is hard"});
    stand.confirmed(&office, &mut ws, model).await;
    let workers = stand.workers().await.len();
    let other = json!({"project": A, "branch": "feat/other", "model": "haiku"});
    let refused = stand.call(&office, "create_worktree", other).await;
    let refused = refused.unwrap_err();
    assert_eq!(refused.code, "project_value", "{refused:?}");
    assert!(refused.message.contains("propose_worker_setting"));
    assert_eq!(stand.workers().await.len(), workers);
    let free = json!({"project": A, "branch": "feat/free"});
    stand.call(&office, "create_worktree", free).await.unwrap();
    let row = async || {
        let mut all = stand.workers().await.into_iter();
        all.find(|row| row.branch == "feat/free").unwrap()
    };
    until("it runs", async || {
        let row = row().await;
        row.state == WorkerState::Running && row.briefed
    })
    .await;
    let runs = crate::ws_default_models::starts::runs_on(&stand.worktree(&row().await));
    assert_eq!(runs, (Some("opus".into()), None));
}

/// The process of `row`'s daemon in its `pod`, which the listener made with `file`.
pub(super) fn daemon_process(
    stand: &Stand,
    row: &WorkerRecord,
    pod: &Path,
    file: &WorkerFile,
) -> crate::store_slow::KillOnDrop {
    let id = row.instance.as_ref().unwrap();
    let home = stand.listener.home(id).unwrap();
    let run = pod.join("run");
    std::fs::create_dir_all(&run).unwrap();
    let private = std::os::unix::fs::PermissionsExt::from_mode(0o700);
    std::fs::set_permissions(&run, private).unwrap();
    let config = format!(
        "schema = 1\n[daemon]\nname = \"worker\"\nid = \"{id}\"\nkind = \"kubernetes\"\n\
         data_dir = \"{}\"\n[orchestrator_link]\nenabled = true\nsocket = \"{}\"\n\
         [storage]\nclone_root = \"{}\"\n",
        home.join("data").display(),
        stand.listener.socket.display(),
        home.join("projects").display(),
    );
    std::fs::write(pod.join("daemon.toml"), config).unwrap();
    std::fs::write(pod.join("worker.toml"), file.to_text()).unwrap();
    let log = std::fs::File::create(pod.join("log")).unwrap();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_micold-daemon"))
        .arg("--config")
        .arg(pod.join("daemon.toml"))
        .env("TMPDIR", pod)
        .env("XDG_RUNTIME_DIR", &run)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    crate::store_slow::KillOnDrop(child)
}

/// T064, FR-028: the process of a worker's daemon resumes at its first start in a pod. Its container
/// starts again in that pod while a larger value waits: it links and resumes nothing, until the
/// value is taken back and the orchestrator says go.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_starts_a_second_time_in_its_pod_waits_for_the_orchestrator() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let at = stand.worktree(&row);
    let daemon = row.instance.as_ref().unwrap();
    let runs = || crate::structured::starts(&at);
    let project = stand.state_of(daemon).catalog_snapshot().projects.remove(0);
    let session = stand.session(&row).await.parse().unwrap();
    let applied = super::resize::up(super::resize::FIRST, "4Gi");
    stand.says(&row, applied);
    stand.goes_away(&row).await;
    let pod = tempfile::tempdir().unwrap();
    let links = async || {
        until("its process is linked", async || {
            stand.later(1);
            tokio::time::sleep(LOOK * 10).await;
            online(&stand, daemon).await
        })
        .await;
    };

    let file = WorkerFile::of(None);
    let first = daemon_process(&stand, &row, pod.path(), &file);
    until("it resumes by itself", async || runs() == 2).await;
    links().await;
    stand.project_has("8Gi", None);
    drop(first);
    let location = SessionLocation::Worktree(at.file_name().unwrap().to_str().unwrap().to_owned());
    // What it leaves once the orchestrator owns its projects.
    let data = stand.listener.home(daemon).unwrap().join("data");
    crate::ws_stateless_restart::leave_record(&data, &project.path, location, session);
    stand.goes_offline(daemon).await;
    let _second = daemon_process(&stand, &row, pod.path(), &file);
    links().await;
    let because = async || {
        let shown = stand.diagnostics(&office, &row.unit).await;
        shown["resume_held"]["because"].as_str().map(str::to_owned)
    };
    until("it is held", async || because().await.is_some()).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(runs(), 2, "it resumed in the old pod");

    stand.project_has("4Gi", None);
    until("it resumes", async || {
        stand.later(1);
        tokio::time::sleep(LOOK * 10).await;
        runs() == 3
    })
    .await;
    assert!(!stand.is_suspended(&row));
}

/// The processes that run in `dir`.
pub(super) fn processes_in(dir: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    let all = all.map(|process| process.path());
    all.filter(|p| std::fs::read_link(p.join("cwd")).is_ok_and(|at| at == dir))
        .collect()
}

/// What `process` runs and its variable `name`; `None` for one that is over.
fn variable_of(process: &Path, name: &str) -> Option<(String, Option<String>)> {
    let read = |file: &str| {
        let bytes = std::fs::read(process.join(file)).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let set = read("environ").filter(|set| !set.is_empty())?;
    let begins = format!("{name}=");
    let mut set = set.split('\0');
    let value = set.find_map(|one| one.strip_prefix(&begins).map(str::to_owned));
    Some((read("cmdline")?, value))
}

/// T088, FR-021, FR-022: what the user confirms is in the file that the listener makes the pod with.
/// The process of the worker's daemon runs the script before the session goes on, both have the
/// variable, and the coordinator reads how the script went.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmed_script_and_variable_reach_the_worker_and_its_session() {
    let (stand, office) = Stand::proposing().await;
    let (row, _) = stand.at_work(&office).await;
    let at = std::fs::canonicalize(stand.worktree(&row)).unwrap();
    let pod = tempfile::tempdir().unwrap();
    let ran = pod.path().join("ran");
    let mut ws = stand.api.client().await;
    let variable = super::worker_tuning_proposals::text("env:OF_THE_TEST", "a b");
    stand.confirmed(&office, &mut ws, variable).await;
    // It counts the starts of the CLI when it ends.
    let starts = || crate::structured::starts(&at);
    let script = format!(
        "sleep 1\necho \"has $OF_THE_TEST\" | tee {0}.new\nmv {0}.new {0}\nexit 7",
        ran.display()
    );
    let script = super::worker_tuning_proposals::text("startup_script", &script);
    stand.confirmed(&office, &mut ws, script).await;

    let values = stand.values();
    let made = pod_values(values.as_ref(), &super::worker_tuning_proposals::roomy()).unwrap();
    stand.goes_away(&row).await;
    // The played pod's own processes may outlive it for a moment.
    let earlier = processes_in(&at);
    let _daemon = daemon_process(&stand, &row, pod.path(), &made.file);
    until("its session goes on", async || {
        let on = starts() == 2;
        assert!(!on || ran.exists(), "it did not wait for the script");
        on
    })
    .await;
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), "has a b\n");
    let mut sessions = processes_in(&at);
    sessions.retain(|process| !earlier.contains(process));
    let sessions: Vec<_> = sessions
        .iter()
        .filter_map(|process| variable_of(process, "OF_THE_TEST"))
        .collect();
    let has = |(_, value): &(String, Option<String>)| value.as_deref() == Some("a b");
    assert!(
        !sessions.is_empty() && sessions.iter().all(has),
        "{sessions:?}"
    );

    until("the coordinator reads it", async || {
        stand.later(1);
        tokio::time::sleep(LOOK * 10).await;
        let seen = stand.diagnostics(&office, &row.unit).await;
        seen["startup_script"]["exit_code"] == 7 && seen["startup_script"]["tail"] == "has a b"
    })
    .await;
    let told = stand.told(&office).await;
    let told = told.iter().filter(|(e, _)| e == "worker_script_failed");
    assert_eq!(told.count(), 1);
}

/// T073, SC-004, #3110 FR-021: the user confirms a memory limit and a request below it in the web client,
/// in a browser, and reverts both. Needs Node, Chromium and the export
/// `apps/client/dist-e2e`, so `mise run client-e2e-real` runs it and not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_user_confirms_and_reverts_in_the_browser() {
    let (stand, office, _cgroup) = Stand::with_a_kill().await;
    let before = stand.project_settings(&office).await["settings"].clone();
    stand.more_is_proposed(&office).await;
    let lower = json!({"project": A, "setting": "memory_request", "value": "2Gi",
        "reason": "it uses less most of the time"});
    stand.proposed(&office, lower).await;
    let client = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/client");
    let mut browser = tokio::process::Command::new("npx");
    browser
        .args(["playwright", "test", "-c", "playwright.real.config.ts"])
        .arg("worker-tuning")
        .current_dir(client)
        .env("MICOLD_REAL_ORCHESTRATOR", stand.api.addr.to_string())
        .env(
            "MICOLD_REAL_TOKEN",
            micold_orchestrator::access::authn::STATIC_TOKEN,
        );
    let ran = browser.status().await.expect("npx runs");
    assert!(ran.success(), "the browser's part failed: {ran}");

    let mut ws = stand.api.client().await;
    let ask = json!({"id": 1, "type": "worker_settings", "project": A});
    let shown = ws.ask(ask).await;
    let changes = shown["settings"]["changes"].as_array().unwrap();
    let of = |change: &Value| json!([change["setting"], change["old_value"], change["new_value"]]);
    assert_eq!(
        changes.iter().map(of).collect::<Vec<_>>(),
        [
            json!(["memory_request", "2Gi", null]),
            json!(["memory", "8Gi", null]),
            json!(["memory_request", null, "2Gi"]),
            json!(["memory", null, "8Gi"]),
        ],
        "{shown}"
    );
    for (revert, reverted) in [(0, 2), (1, 3)] {
        assert_eq!(changes[revert]["reverts"], changes[reverted]["id"]);
    }
    assert_eq!(stand.project_settings(&office).await["settings"], before);
}
