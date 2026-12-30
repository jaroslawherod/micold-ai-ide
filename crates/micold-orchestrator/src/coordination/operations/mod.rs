//! The operations of coordination, each one use case in a file of its own (#3007): what a
//! coordinator, a worker or a user can ask for, whoever asks and by whatever way.
//!
//! An operation takes the stores and the interfaces ([`super::daemons`]) it uses, judges, changes
//! what is stored and returns what it told; its caller parses the request, types the pointers and
//! formats the answer. A few take a tool's arguments and give its answer themselves
//! ([`create_worktree`], [`start_capacity`]). The callers are `coordinator_calls.rs` for the tools of a coordinator and its
//! workers, and `web.rs` for the web client.
//!
//! What runs over time decides from what it sees, then acts: a start is admitted, tried and then
//! linked or undone ([`start_task`]), and the look at the board repeats it ([`auto_start`]).

pub mod answer_go_ahead;
pub mod answer_question;
pub mod ask_coordinator;
pub mod auto_start;
pub mod cancel_task;
pub mod clear_task_first;
pub mod close_unit;
pub mod create_session;
pub mod create_worktree;
pub mod delete_worktree;
pub mod dismiss_question;
pub mod enqueue_task;
pub mod escalate_question;
pub mod get_pr;
pub mod get_session;
pub mod hold_task;
pub mod judge_report;
pub mod list_prs;
pub mod list_queue;
pub mod list_sessions;
pub mod monitor_unreported;
pub mod neighbourhood;
pub mod read_inbox;
pub(crate) mod read_project_flow;
pub mod read_session_output;
pub mod record_parent_input;
pub mod record_plan;
pub mod record_steps;
pub mod remove_dependency;
pub mod reorder_task;
pub mod report_done;
pub mod report_hand_off;
pub mod report_not_ready;
pub mod report_plan_invalid;
pub mod report_pr;
pub mod resume_task;
pub mod run_task_first;
pub mod send_session_input;
pub mod set_task_after;
pub(crate) mod start_capacity;
pub mod start_session;
pub mod start_task;
pub mod watch_pr;
pub mod workers;

use micold_core::coordination::queue::{state_refusal, StartRefusal};
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::queue::{refusal, start_refusal};
use super::queue_store::StoredTask;

/// Who names a task: a coordinator names those of its own queue, a user those of every queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker<'a> {
    Coordinator(&'a str),
    User,
}

impl Asker<'_> {
    /// `task`, refused when there is none that this one may name.
    fn named<'t>(
        &self,
        task: Option<&'t StoredTask>,
    ) -> Result<&'t StoredTask, CoordinatorCallError> {
        task.filter(|t| match self {
            Asker::Coordinator(coordinator) => t.task.coordinator == *coordinator,
            Asker::User => true,
        })
        .ok_or_else(|| self.no_task())
    }

    /// `task`, refused also when it is over.
    pub(super) fn open<'t>(
        &self,
        task: Option<&'t StoredTask>,
    ) -> Result<&'t StoredTask, CoordinatorCallError> {
        let task = self.named(task)?;
        if task.is_open() {
            Ok(task)
        } else {
            Err(start_refusal(&StartRefusal::TaskFinished))
        }
    }

    /// `task`, refused also when it left TODO.
    pub(super) fn queued<'t>(
        &self,
        task: Option<&'t StoredTask>,
    ) -> Result<&'t StoredTask, CoordinatorCallError> {
        let task = self.named(task)?;
        state_refusal(task.task.state).map_or(Ok(task), |refused| Err(start_refusal(&refused)))
    }

    /// The one refusal that the two hear by another name: a tool's contract says `unknown_task`,
    /// the client's `not_found`.
    fn no_task(&self) -> CoordinatorCallError {
        match self {
            Asker::Coordinator(_) => start_refusal(&StartRefusal::UnknownTask),
            Asker::User => refusal("not_found", "no such task"),
        }
    }
}

#[cfg(test)]
mod parts_tests;

#[cfg(test)]
pub(crate) mod fixtures {
    //! The board of a coordinator `c1` that selects `p`, over its stores alone.

    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::platform::client_api::messages::Snapshot;
    use serde_json::{json, Value};

    use micold_core::coordination::unit::{CoordinatorId, NewUnit, StoredUnit};
    use micold_core::fleet::store::UnitStore as _;
    use micold_core::platform::protocol::messages::CoordinatorCallError;

    use super::ask_coordinator::{self, Question};
    use super::enqueue_task::{self, NewTask};
    use super::workers::{ProjectFacts, Workers};
    use crate::coordination::daemons::{Answer, ListSessions, SendPrompt};
    use crate::coordination::holds::OrderedBy;
    use crate::coordination::messages::Pointer;
    use crate::coordination::pr_watch::ProjectRepos;
    use crate::coordination::service::{alone, CoordinationService};
    use crate::coordination::task_flows_store::FixedFlow;

    /// A user and the coordinator `c1`, as they give orders.
    pub(crate) fn askers() -> [OrderedBy; 2] {
        let coordinator = "c1".to_owned();
        [
            OrderedBy::of_user(("u1".to_owned(), "Ann".to_owned())),
            OrderedBy::Coordinator { coordinator },
        ]
    }

    /// The projects `p`, with the repositories `p` and `web`, and `q`, as the PR tools see them.
    pub(crate) fn repos(named: &str) -> Option<ProjectRepos> {
        let labels: &[&str] = match named {
            "p" => &["p", "web"],
            "q" => &["q"],
            _ => return None,
        };
        Some(ProjectRepos {
            identity: named.to_owned(),
            name: named.to_owned(),
            labels: labels.iter().map(|&label| label.to_owned()).collect(),
        })
    }

    /// The project `p`, which is named `Shop`.
    pub(crate) fn shop() -> ProjectFacts {
        ProjectFacts {
            name: "Shop".to_owned(),
            identity: "p".to_owned(),
            repositories: Vec::new(),
        }
    }

    /// A daemon with the one session `session`, in the location `l1`.
    pub(crate) fn listed(session: &str) -> Snapshot {
        serde_json::from_value(json!({
            "epoch": 1, "seq": 1,
            "daemons": [{ "id": "d1", "name": "one", "status": "online" }],
            "projects": [{ "id": "d1:p", "daemon_id": "d1", "name": "p", "identity": "p" }],
            "locations": [{ "id": "l1", "project_id": "d1:p", "name": "one", "branch": "one",
                "is_default": false, "status": "clean" }],
            "sessions": [{ "id": session, "location_id": "l1", "name": "w",
                "kind": "structured", "state": "idle", "reachable": true }],
        }))
        .unwrap()
    }

    /// Types into the session of [`listed`], and keeps what it was asked.
    pub(crate) struct Typist {
        session: String,
        typed: std::sync::Mutex<Vec<String>>,
    }

    impl Typist {
        pub(crate) fn new(session: &str) -> Self {
            Self {
                session: session.to_owned(),
                typed: Default::default(),
            }
        }

        pub(crate) fn note(&self, line: String) {
            self.typed.lock().unwrap().push(line);
        }

        pub(crate) fn typed(&self) -> Vec<String> {
            self.typed.lock().unwrap().clone()
        }
    }

    impl ListSessions for Typist {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { listed(&self.session) }.boxed()
        }
    }

    impl SendPrompt for Typist {
        fn send_prompt<'a>(
            &'a self,
            _: &'a str,
            session: &'a str,
            text: &'a str,
        ) -> Answer<'a, ()> {
            self.note(format!("{session}: {text}"));
            async { Ok(()) }.boxed()
        }
    }

    /// The worker of `session` asks its coordinator, as `request`.
    pub(crate) fn ask(
        board: &Board,
        session: &str,
        request: &str,
    ) -> Result<Option<Pointer>, CoordinatorCallError> {
        let question = Question {
            request_id: request.to_owned(),
            subject: "Go on?",
            body: "",
            options: Vec::new(),
        };
        let env = board.coordination.queue_env();
        ask_coordinator::run(&env, &board.unit(session), session, question)
    }

    pub(crate) struct Board {
        pub coordination: std::sync::Arc<CoordinationService>,
        _dir: tempfile::TempDir,
    }

    impl Board {
        pub(crate) fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let coordination = alone(dir.path());
            let made = "INSERT INTO coordinators (tenant_id, id) VALUES ('default', 'c1')";
            let db = &coordination.reservations_db;
            db.run(sqlx::query(made).execute(db.pool())).unwrap();
            Self {
                coordination,
                _dir: dir,
            }
        }

        /// A task of `coordinator` in TODO. Its id.
        pub(crate) fn task(&self, coordinator: &str, title: &str) -> String {
            let new = NewTask {
                named: "p",
                project: "p",
                title,
                brief: "go",
                after: None,
                issue: None,
            };
            let env = self.coordination.queue_env();
            let (made, _) = enqueue_task::run(&env, coordinator, &["p".to_owned()], &new).unwrap();
            made["id"].as_str().unwrap().to_owned()
        }

        /// A started task of `c1` with a worker, whose session is `session`. The ids of the task
        /// and of the unit.
        pub(crate) fn worker(&self, title: &str, session: &str) -> (String, String) {
            self.started(title, session, false)
        }

        /// [`Self::worker`] of a task on the fast path.
        pub(crate) fn fast_worker(&self, title: &str, session: &str) -> (String, String) {
            self.started(title, session, true)
        }

        fn started(&self, title: &str, session: &str, fast_path: bool) -> (String, String) {
            let task = self.task("c1", title);
            let env = self.coordination.queue_env();
            super::start_task::claim(
                &env,
                "c1",
                &["p".to_owned()],
                &task,
                fast_path,
                FixedFlow::of_a_test(),
            )
            .unwrap();
            let new = NewUnit::new("p", title, "d1")
                .unwrap()
                .for_coordinator(CoordinatorId::new("c1"))
                .with_session(session);
            let unit = self.coordination.units.start_unit(new).unwrap().record.id;
            assert!(env.queue.link_unit(&task, unit.as_str()).unwrap());
            (task, unit.as_str().to_owned())
        }

        /// The unit whose session is `session`.
        pub(crate) fn unit(&self, session: &str) -> StoredUnit {
            let units = self.coordination.units.units().unwrap();
            let mut units = units.into_iter();
            units
                .find(|u| u.session_id.as_deref() == Some(session))
                .unwrap()
        }

        /// The workers, in the project `Shop`, as an operation on one of them reads them.
        pub(crate) fn workers<T>(&self, run: impl FnOnce(Workers<'_>) -> T) -> T {
            run(Workers {
                units: &*self.coordination.units,
                projects: &[shop()],
                lost: &Default::default(),
                queue: Some(&self.coordination.queue),
            })
        }

        /// The task as `list_queue` shows it.
        pub(crate) fn shown(&self, task: &str) -> Value {
            let env = self.coordination.queue_env();
            let queue = super::list_queue::run(&env, "c1", &["p".to_owned()]).unwrap();
            let mut tasks = queue["tasks"].as_array().unwrap().iter();
            tasks
                .find(|t| t["id"] == *task)
                .cloned()
                .unwrap_or(json!(null))
        }
    }
}
