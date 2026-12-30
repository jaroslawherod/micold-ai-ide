//! #2992: the default models of Settings over `/api/ws`, against a real orchestrator and, for the
//! starts, a real daemon whose stand-in CLI records its arguments.

use std::sync::Arc;
use std::time::Duration;

use micold_core::access::auth::Role;
use micold_orchestrator::access::authn::StaticAuthenticator;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_support::{Api, Ws};

/// The frames the web client and its mock are held to as well (T007).
const FRAMES: &str =
    include_str!("../../../../packages/protocol/tests/vectors/default-models-frames.json");

const PUSHED_WITHIN: Duration = Duration::from_secs(10);

async fn set(ws: &mut Ws, id: u64, role: &str, model: &str) -> Value {
    ws.ask(json!({"id":id,"type":"set_default_model","role":role,"model":model}))
        .await
}

/// The audit entries of the defaults, oldest first: actor, target and detail.
async fn audited(api: &Api) -> Vec<(String, String, String)> {
    use micold_core::access::audit::AuditStore as _;
    use micold_core::fleet::record::TenantId;
    let dir = api.orchestrator.dir.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&dir).unwrap();
        let trail =
            micold_orchestrator::access::audit_store::SqlAuditStore::new(db, TenantId::default());
        let mut entries = trail.recent(50, None).unwrap();
        entries.retain(|e| e.action == "default_model.set");
        entries.reverse();
        entries
            .into_iter()
            .map(|e| (e.actor, e.target, e.detail))
            .collect()
    })
    .await
    .unwrap()
}

async fn exec(api: &Api, sql: &'static str) {
    let dir = api.orchestrator.dir.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&dir).unwrap();
        db.block_on(async { sqlx::query(sql).execute(db.pool()).await.map(|_| ()) })
            .unwrap()
            .unwrap();
    })
    .await
    .unwrap();
}

/// The pair of the next change that carries one.
async fn pushed_pair(ws: &mut Ws) -> Value {
    let wait = async {
        loop {
            let changes = ws.changes().await;
            let pair = changes.iter().find(|c| c["kind"] == "default_models");
            if let Some(change) = pair {
                return change["default_models"].clone();
            }
        }
    };
    tokio::time::timeout(PUSHED_WITHIN, wait)
        .await
        .expect("the pair is pushed")
}

/// FR-002, FR-010, FR-011, FR-012 (US1-6, US1-7, US1-8): each frame of the shared vector is answered
/// as written; a second socket is sent every stored change and no other; a refusal and an unchanged
/// value are not audited.
#[tokio::test(flavor = "multi_thread")]
async fn default_models_answer_and_push_every_shared_frame() {
    let frames: Value = serde_json::from_str(FRAMES).unwrap();
    let auth = StaticAuthenticator::new(Role::Owner);
    let options = ApiOptions {
        authenticator: Some(Arc::clone(&auth) as _),
        poll: Duration::from_millis(50),
        ..ApiOptions::default()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let mut asking = api.client().await;
    let mut watching = api.client().await;
    let first = watching.ask(json!({"id":1,"type":"subscribe"})).await;
    assert_eq!(first["snapshot"]["default_models"], frames["first"]);
    let mut changed = 0;
    for (step, id) in frames["steps"].as_array().unwrap().iter().zip(2u64..) {
        auth.set_role(Role::parse(step["role"].as_str().unwrap()).unwrap());
        let mut send = step["send"].clone();
        send["id"] = json!(id);
        let mut answer = asking.ask(send).await;
        let answer = answer.as_object_mut().unwrap();
        answer.remove("id");
        if step["answer"]["message"] == "$message" {
            assert!(answer["message"].is_string(), "{answer:?}");
            answer["message"] = json!("$message");
        }
        assert_eq!(&json!(answer), &step["answer"], "{step}");
        for change in step["changes"].as_array().unwrap() {
            changed += 1;
            let pair = pushed_pair(&mut watching).await;
            assert_eq!(pair, change["default_models"], "{step}");
        }
    }
    auth.set_role(Role::Viewer);
    let mut late = api.client().await;
    let seen = late.ask(json!({"id":1,"type":"subscribe"})).await;
    assert_eq!(seen["snapshot"]["default_models"], frames["last"]);
    let audit = audited(&api).await;
    assert_eq!(audit.len(), changed, "{audit:?}");
    let details: Vec<_> = audit
        .iter()
        .map(|(_, target, detail)| (target.as_str(), detail.as_str()))
        .collect();
    assert_eq!(
        details,
        [
            ("coordinator", "before=default after=opus"),
            ("worker", "before=default after=haiku"),
            ("coordinator", "before=opus after=default"),
        ]
    );
    assert!(audit.iter().all(|(actor, ..)| !actor.is_empty()));
}

/// FR-012: a store that does not take the write is answered `internal` and the value in force stays;
/// a list whose read of the pair failed keeps the pair read before.
#[tokio::test(flavor = "multi_thread")]
async fn default_models_a_failing_store_answers_internal_and_the_feed_keeps_the_pair() {
    let api = Api::start_with_tokens(crate::ws_support::fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    set(&mut ws, 1, "worker", "haiku").await;
    let mut watching = api.client().await;
    let first = watching.ask(json!({"id":1,"type":"subscribe"})).await;
    let pair = json!({"coordinator":null,"worker":"haiku"});
    assert_eq!(first["snapshot"]["default_models"], pair);
    exec(
        &api,
        "ALTER TABLE default_models RENAME TO default_models_gone",
    )
    .await;
    let failed = set(&mut ws, 2, "worker", "opus").await;
    assert_eq!(failed["code"], "internal", "{failed}");
    // Another change makes a new list while the pair cannot be read.
    ws.ask(json!({"id":3,"type":"create_coordinator","name":"api","projects":[]}))
        .await;
    loop {
        let changes = watching.changes().await;
        assert!(changes.iter().all(|c| c["kind"] != "default_models"));
        if changes.iter().any(|c| c["entity"]["type"] == "coordinator") {
            break;
        }
    }
    let mut late = api.client().await;
    let seen = late.ask(json!({"id":1,"type":"subscribe"})).await;
    assert_eq!(seen["snapshot"]["default_models"], pair);
    assert_eq!(audited(&api).await.len(), 1);
}

/// The starts, over real sockets: the user's, and a linked daemon's whose stand-in CLI records its
/// arguments. Each start's `--model` is what the CLI was given.
// unix-only: the fixtures run `git` and the POSIX stand-in CLI.
#[cfg(unix)]
pub(crate) mod starts {
    use std::path::{Path, PathBuf};

    use micold_core::platform::protocol::messages::CoordinatorCallError;
    use micold_e2e::trackers::fake_github;
    use micold_orchestrator::platform::ws::ApiOptions;

    use super::*;
    use crate::linked_daemon::Daemon;
    use crate::structured::{fake_stream_cli, record, starts};
    use crate::ws_clone_token::{add_org_token, daemon_with_room, stand, Stand, ORG_TOKEN};
    use crate::ws_coordinator_runtime::{area_of, start};
    use crate::ws_session_token::{project_of, with_origin};
    use crate::ws_support::fast;

    pub(crate) const PROJECT: &str = "remote:github.com/max-speed/app";

    /// What a start gave the CLI: `--model` and `--effort`.
    pub(crate) type RunsOn = (Option<String>, Option<String>);

    pub(crate) fn on(model: &str) -> RunsOn {
        (Some(model.to_owned()), None)
    }

    /// One project, one daemon with room, and the user.
    pub(crate) struct Rig {
        pub(crate) api: Api,
        d: Daemon,
        pub(crate) s: Stand,
        ws: Ws,
        id: u64,
    }

    /// A running coordinator: its id, its session and the folder it runs in.
    pub(crate) struct Coordinator {
        id: String,
        session: String,
        dir: PathBuf,
    }

    impl Rig {
        pub(crate) async fn start() -> Self {
            Self::start_on(PROJECT, "https://github.com/max-speed/app.git").await
        }

        /// The one project is `project`, a clone of `url`.
        pub(crate) async fn start_on(project: &str, url: &str) -> Self {
            fake_stream_cli();
            let s = stand();
            with_origin(s.home.path(), url);
            // A start of a task reads the project's flow there.
            fake_github::seed_repo(&s._dir.path().join("repos"), "max-speed/app");
            let options = ApiOptions {
                github_api: s.forge.base.clone(),
                ..fast()
            };
            let api = Api::start_with_tokens(options, |_, _| {}).await;
            let d = daemon_with_room(&api, &s).await;
            crate::support::keeps_flows(&d.state, s.root.path());
            d.state.set_pasted_data_dir(s.root.path().to_path_buf());
            let mut ws = api.client().await;
            project_of(&mut ws, "max-speed/app").await;
            let token = add_org_token(&mut ws, "org", ORG_TOKEN).await;
            let mut rig = Self {
                api,
                d,
                s,
                ws,
                id: 100,
            };
            rig.ask(
                json!({"type":"update_project","project":project,"patch":{"token":token,
                "git_identity":{"name":"Ada","email":"ada@example.com"}}}),
            )
            .await;
            rig
        }

        pub(crate) async fn ask(&mut self, mut request: Value) -> Value {
            self.id += 1;
            request["id"] = json!(self.id);
            let answer = self.ws.ask(request).await;
            assert_ne!(answer["type"], "error", "{answer}");
            answer
        }

        /// As [`Self::ask`], for a request that may be refused.
        pub(crate) async fn try_ask(&mut self, mut request: Value) -> Value {
            self.id += 1;
            request["id"] = json!(self.id);
            self.ws.ask(request).await
        }

        /// The session of the worker over several repositories, and the workspace it runs in.
        pub(crate) fn workspace_session(&self) -> (String, PathBuf) {
            let units = self.s.root.path().join("workspaces");
            let all = self.d.state.catalog_snapshot().projects.into_iter();
            let mut its = all.filter(|p| p.path.starts_with(&units));
            let of = its.next().expect("a workspace");
            (of.sessions[0].id.to_string(), of.path)
        }

        /// The user picks `coordinator` and `worker` in Settings.
        async fn defaults(&mut self, coordinator: &str, worker: &str) {
            for (role, model) in [("coordinator", coordinator), ("worker", worker)] {
                self.ask(json!({"type":"set_default_model","role":role,"model":model}))
                    .await;
            }
        }

        /// The user makes and starts a coordinator with `choices`.
        pub(crate) async fn coordinator(&mut self, name: &str, choices: Value) -> Coordinator {
            self.coordinator_over(PROJECT, name, choices).await
        }

        pub(crate) async fn coordinator_over(
            &mut self,
            project: &str,
            name: &str,
            choices: Value,
        ) -> Coordinator {
            let make = json!({"type":"create_coordinator","name":name,"projects":[project],
                "choices":choices});
            let made = self.ask(make).await;
            let id = made["coordinator"]["id"].as_str().unwrap().to_owned();
            let session = self.started(&id).await;
            let dir = area_of(self.s.root.path(), &id).worktree();
            Coordinator { id, session, dir }
        }

        async fn started(&mut self, coordinator: &str) -> String {
            self.id += 1;
            let started = start(&mut self.ws, self.id, coordinator, "d1").await;
            let session = started["runtime"]["session"].as_str();
            session.unwrap_or_else(|| panic!("{started}")).to_owned()
        }

        /// `c` calls `tool` once.
        pub(crate) async fn once(
            &self,
            c: &Coordinator,
            tool: &str,
            args: Value,
        ) -> Result<Value, CoordinatorCallError> {
            self.once_from(&c.session, tool, args).await
        }

        /// `session` calls `tool` once.
        pub(crate) async fn once_from(
            &self,
            session: &str,
            tool: &str,
            args: Value,
        ) -> Result<Value, CoordinatorCallError> {
            let gateway = self.d.state.peer_gateway().expect("a linked daemon");
            let asked =
                gateway.coordinator_call(session.to_owned(), tool.to_owned(), args.to_string());
            let answer = asked.await?;
            Ok(serde_json::from_str(&answer).unwrap())
        }

        /// `c` calls `tool`, again while the daemon's first facts, which give it room, are not in.
        pub(crate) async fn call(&self, c: &Coordinator, tool: &str, args: Value) -> Value {
            let mut last = String::new();
            for _ in 0..200 {
                match self.once(c, tool, args.clone()).await {
                    Ok(answer) => return answer,
                    Err(refused) => last = format!("{}: {}", refused.code, refused.message),
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("{tool}: {last}");
        }

        /// `c` has a worker started on `branch`, with `more` in the call; the folder it runs in.
        async fn worker(&self, c: &Coordinator, branch: &str, more: Value) -> PathBuf {
            let mut args = json!({"project":PROJECT,"branch":branch});
            for (key, value) in more.as_object().into_iter().flatten() {
                args[key] = value.clone();
            }
            self.call(c, "create_worktree", args).await;
            self.folder(branch)
        }

        /// The folder of the worktree whose branch ends in `branch`.
        pub(crate) fn folder(&self, branch: &str) -> PathBuf {
            let list = ["worktree", "list", "--porcelain"];
            let out = std::process::Command::new("git")
                .current_dir(self.s.home.path())
                .args(list)
                .output()
                .expect("git runs");
            let text = String::from_utf8(out.stdout).unwrap();
            let ends = |w: &&str| {
                w.lines()
                    .any(|l| l.starts_with("branch ") && l.ends_with(branch))
            };
            let found = text.split("\n\n").find(ends);
            let found = found.unwrap_or_else(|| panic!("no worktree on {branch}: {text}"));
            let path = found.lines().find_map(|l| l.strip_prefix("worktree "));
            PathBuf::from(path.unwrap())
        }
    }

    /// The branch of the worker of `task`.
    fn branch(task: &Value) -> String {
        micold_orchestrator::coordination::queue::attempt_branch(task.as_str().unwrap(), 1)
    }

    /// What the last start in `dir` gave the CLI.
    pub(crate) fn runs_on(dir: &Path) -> RunsOn {
        let argv = record(dir, "argv-record");
        let after = |flag: &str| {
            let mut args = argv.lines();
            args.find(|a| *a == flag);
            args.next().map(str::to_owned)
        };
        (after("--model"), after("--effort"))
    }

    /// US1, US2 (FR-001, FR-004, FR-005, FR-007, FR-008): a coordinator and a worker with nothing
    /// chosen for them launch on the matching default; a change reaches no running session and holds
    /// for the next start of each; back at "Default" no start names a model; and the values are there
    /// after the orchestrator was started anew.
    #[tokio::test(flavor = "multi_thread")]
    async fn default_models_hold_for_the_starts_after_a_change_and_for_no_running_session() {
        let mut rig = Rig::start().await;
        let before = rig.coordinator("before", Value::Null).await;
        assert_eq!(runs_on(&before.dir), (None, None), "as before this feature");

        rig.defaults("opus", "haiku").await;
        let c = rig.coordinator("api", Value::Null).await;
        assert_eq!(runs_on(&c.dir), on("opus"));
        let first = rig.worker(&c, "one", Value::Null).await;
        assert_eq!(runs_on(&first), on("haiku"));

        rig.defaults("haiku", "sonnet").await;
        let second = rig.worker(&c, "two", Value::Null).await;
        assert_eq!(runs_on(&second), on("sonnet"));
        for (dir, model) in [(&c.dir, "opus"), (&first, "haiku")] {
            assert_eq!((starts(dir), runs_on(dir)), (1, on(model)), "goes on");
        }
        let end = json!({"type":"end_session","daemon":"d1","session":c.session});
        rig.ask(end).await;
        crate::structured::clear_records(&c.dir);
        let again = rig.started(&c.id).await;
        assert_eq!(runs_on(&c.dir), on("haiku"), "its next start");

        rig.defaults("default", "default").await;
        let c = Coordinator {
            session: again,
            ..c
        };
        let third = rig.worker(&c, "three", Value::Null).await;
        assert_eq!(runs_on(&third), (None, None));
        let plain = rig.coordinator("plain", Value::Null).await;
        assert_eq!(runs_on(&plain.dir), (None, None));

        rig.defaults("opus", "haiku").await;
        let Rig { api, d, ws, .. } = rig;
        drop((d, ws));
        let api = Api::start_tokens_in(api.stop().await, fast(), |_, _| {}).await;
        let seen = api
            .client()
            .await
            .ask(json!({"id":1,"type":"subscribe"}))
            .await;
        let pair = json!({"coordinator":"opus","worker":"haiku"});
        assert_eq!(seen["snapshot"]["default_models"], pair);
    }

    /// US2.2 (FR-007): a coordinator's session that runs already takes no changed default: a start
    /// that finds it there is refused and starts nothing, and when its conversation is resumed it
    /// goes on with the model it was started on.
    #[tokio::test(flavor = "multi_thread")]
    async fn default_models_do_not_reach_a_coordinator_session_that_is_there_or_is_resumed() {
        let mut rig = Rig::start().await;
        rig.defaults("opus", "default").await;
        let c = rig.coordinator("api", Value::Null).await;
        assert_eq!(runs_on(&c.dir), on("opus"));

        rig.defaults("haiku", "default").await;
        rig.id += 1;
        let refused = start(&mut rig.ws, rig.id, &c.id, "d1").await;
        assert_eq!(refused["reason"], "occupied", "{refused}");
        assert_eq!((starts(&c.dir), runs_on(&c.dir)), (1, on("opus")));

        crate::ws_stateless_restart::leave_conversation(&c.dir, c.session.parse().unwrap());
        crate::structured::clear_records(&c.dir);
        let again = json!({"type":"restart_session","daemon":"d1","session":c.session});
        rig.ask(again).await;
        crate::ws_session_token::eventually("the CLI starts again", || starts(&c.dir) == 1).await;
        let argv = record(&c.dir, "argv-record");
        assert!(argv.lines().any(|a| a == "--resume"), "{argv}");
        assert_eq!(runs_on(&c.dir), on("opus"), "{argv}");
    }

    /// US3 (FR-004 to FR-006): what was chosen for the coordinator, for its workers or in the call
    /// wins over Settings, an explicit "default" too, and an effort is kept on the default model.
    #[tokio::test(flavor = "multi_thread")]
    async fn default_models_give_way_to_every_closer_choice() {
        let mut rig = Rig::start().await;
        rig.defaults("opus", "haiku").await;
        let own = rig
            .coordinator("own", json!({"model":"haiku","worker_model":"sonnet"}))
            .await;
        assert_eq!(runs_on(&own.dir), on("haiku"));
        let worker = rig.worker(&own, "chosen", Value::Null).await;
        assert_eq!(runs_on(&worker), on("sonnet"));
        let named = rig.worker(&own, "named", json!({"model":"opus"})).await;
        assert_eq!(runs_on(&named), on("opus"));
        let explicit = json!({"model":"default"});
        let explicit = rig.worker(&own, "explicit", explicit).await;
        assert_eq!(runs_on(&explicit), (None, None));

        let effort = json!({"effort":"high","worker_effort":"low"});
        let effort = rig.coordinator("effort", effort).await;
        let with = |model: &str, effort: &str| (Some(model.to_owned()), Some(effort.to_owned()));
        assert_eq!(runs_on(&effort.dir), with("opus", "high"));
        let worker = rig.worker(&effort, "slow", Value::Null).await;
        assert_eq!(runs_on(&worker), with("haiku", "low"));

        // FR-009: defaults that cannot be read stop no start.
        let gone = "ALTER TABLE default_models RENAME TO default_models_gone";
        exec(&rig.api, gone).await;
        let plain = rig.coordinator("plain", Value::Null).await;
        assert_eq!(runs_on(&plain.dir), (None, None));
        let worker = rig.worker(&plain, "unread", Value::Null).await;
        assert_eq!(runs_on(&worker), (None, None));
    }

    /// US2.3 (FR-007): a queued task takes the default in force when it is started.
    #[tokio::test(flavor = "multi_thread")]
    async fn default_models_of_a_queued_task_are_those_at_its_start() {
        let mut rig = Rig::start().await;
        rig.defaults("default", "opus").await;
        let c = rig.coordinator("api", Value::Null).await;
        let task = json!({"project":PROJECT,"title":"Paging","brief":"go"});
        let task = rig.call(&c, "enqueue_task", task).await["id"].clone();
        rig.defaults("default", "haiku").await;
        rig.call(&c, "start_task", json!({"task":task})).await;
        assert_eq!(runs_on(&rig.folder(&branch(&task))), on("haiku"));

        // The board starts the next one by itself.
        rig.defaults("default", "sonnet").await;
        let next = json!({"project":PROJECT,"title":"Search","brief":"go"});
        let next = rig.call(&c, "enqueue_task", next).await["id"].clone();
        rig.ask(json!({"type":"update_project","project":PROJECT,
            "patch":{"kanban":{"rules":{"auto_start":true}}}}))
            .await;
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            assert!(std::time::Instant::now() < deadline, "not started: {next}");
            tokio::time::sleep(Duration::from_millis(100)).await;
            let listed = rig.call(&c, "list_queue", json!({})).await;
            let mut tasks = listed["tasks"].as_array().unwrap().iter();
            if tasks.any(|t| t["id"] == next && t["unit"].is_string()) {
                break;
            }
        }
        assert_eq!(runs_on(&rig.folder(&branch(&next))), on("sonnet"));
    }
}
