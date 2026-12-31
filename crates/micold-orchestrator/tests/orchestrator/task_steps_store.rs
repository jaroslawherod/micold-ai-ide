//! What a daemon tells of a task's steps, and what the orchestrator keeps of it (#3061 FR-002, FR-003), on
//! both dialects.

use std::path::Path;
use std::sync::Arc;

use micold_core::coordination::task_steps::{ReviewRounds, StepState, StepsReport};
use micold_core::coordination::unit::{UnitId, UnitState};
use micold_core::coordination::work_order::TaskId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::client_api::messages::TaskStepsRow;
use micold_core::platform::protocol::messages::TaskFlowRef;
use micold_orchestrator::coordination::operations::start_task::claim;
use micold_orchestrator::coordination::operations::{record_steps, report_not_ready};
use micold_orchestrator::coordination::queue::steps_row;
use micold_orchestrator::coordination::task_flows_store::{FixedFlow, SqlTaskFlowsStore};
use micold_orchestrator::coordination::task_steps_store::{SqlTaskStepsStore, StoredSteps};

use super::board::{each, World};

pub(super) fn of_the_flow_program(name: &str) -> String {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests");
    std::fs::read_to_string(tests.join(name)).unwrap()
}

/// A task whose worker runs on `d1` by the example flow.
struct Worked {
    w: World,
    task: String,
    unit: String,
}

impl Worked {
    fn new(w: World) -> Self {
        let task = w.add("a", "one", None);
        let unit = w.start_by(&task, flow());
        Self { w, task, unit }
    }

    fn store(&self) -> SqlTaskStepsStore {
        SqlTaskStepsStore::new(Arc::clone(&self.w.db), TenantId::default())
    }

    fn flow(&self) -> TaskFlowRef {
        let flows = SqlTaskFlowsStore::new(Arc::clone(&self.w.db), TenantId::default());
        TaskFlowRef {
            task: TaskId::new(&*self.task),
            digest: flows.get(&self.task).unwrap().unwrap().digest,
        }
    }

    /// `daemon` tells the steps of `flow`, in a journal made at `began` that changed `changes` times.
    fn tells_of(&self, flow: &TaskFlowRef, daemon: &str, told: (u64, u64)) -> bool {
        self.tells_with(flow, daemon, told, None)
    }

    /// As [`Self::tells_of`], with `rounds` changes of one review.
    fn tells_with(
        &self,
        flow: &TaskFlowRef,
        daemon: &str,
        (began, changes): (u64, u64),
        rounds: Option<u32>,
    ) -> bool {
        let journal = of_the_flow_program("steps/passed.json");
        let mut report = StepsReport::from_journal(&journal).unwrap();
        (report.began, report.changes) = (began, changes);
        if let Some(changes) = rounds {
            let of = ReviewRounds { clean: 0, changes };
            report.rounds.insert("review/1".to_owned(), of);
        }
        let (env, steps) = (self.w.env(), report.write().unwrap());
        record_steps::run(&env, &self.store(), daemon, flow, &steps).unwrap()
    }

    /// The changes that the stored view counts.
    fn rounds(&self) -> u32 {
        let view = self.stored().unwrap().view;
        view.rounds.get("review/1").map_or(0, |of| of.changes)
    }

    fn tells(&self, told: (u64, u64)) -> bool {
        self.tells_of(&self.flow(), "d1", told)
    }

    fn stored(&self) -> Option<StoredSteps> {
        self.store().get(&self.task).unwrap()
    }

    fn told(&self) -> Option<(i64, i64)> {
        self.stored().map(|stored| stored.told)
    }
}

fn flow() -> FixedFlow {
    FixedFlow {
        bundle: of_the_flow_program("bundles/1/bundle.json"),
        ..FixedFlow::of_a_test()
    }
}

impl World {
    /// Starts `task` by `flow`; the id of its unit, on `d1`.
    pub(super) fn start_by(&self, task: &str, flow: FixedFlow) -> String {
        use micold_core::coordination::unit::{CoordinatorId, NewUnit};
        claim(&self.env(), "c1", &["a".to_owned()], task, false, flow).unwrap();
        let branch = format!("feat/{}", self.units.units().unwrap().len());
        let unit = NewUnit::new("a", branch, "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new("c1"))
            .with_session(format!("s-{task}"));
        let unit = self.units.start_unit(unit).unwrap();
        self.queue.link_unit(task, unit.record.id.as_str()).unwrap();
        unit.record.id.as_str().to_owned()
    }

    fn run(&self, sql: &'static str) {
        let ran = self
            .db
            .block_on(async { sqlx::raw_sql(sql).execute(self.db.pool()).await });
        ran.unwrap().unwrap();
    }

    fn count(&self, sql: &'static str) -> i64 {
        let counted = self
            .db
            .block_on(async { sqlx::query_scalar(sql).fetch_one(self.db.pool()).await });
        counted.unwrap().unwrap()
    }
}

#[test]
fn only_later_steps_replace_those_that_are_stored() {
    each(|w| {
        let one = Worked::new(w);
        assert_eq!(one.stored(), None);
        assert!(one.tells((1_000, 4)), "the first");
        let stored = one.stored().unwrap();
        assert_eq!((stored.told, stored.told_at), ((1_000, 4), one.w.now));
        let mut steps = stored.view.actions.iter().flat_map(|a| &a.steps);
        assert!(steps.any(|step| step.state == StepState::Passed && !step.found.is_empty()));
        assert!(!one.tells((1_000, 4)), "a repeat");
        assert!(!one.tells((1_000, 3)), "one that was overtaken");
        assert_eq!(one.told(), Some((1_000, 4)));
        assert!(one.tells((1_000, 5)), "a change");
        assert!(
            one.tells((2_000, 1)),
            "the journal was lost, a new one began"
        );
        assert!(!one.tells((1_000, 9)), "the lost one");
        assert_eq!(one.told(), Some((2_000, 1)));
        // What the board reads of it.
        let short = one
            .w
            .count("SELECT count(*) FROM task_steps WHERE short LIKE '%\"total\":%'");
        assert_eq!(short, 1);
    });
}

#[test]
fn only_the_daemon_that_runs_the_worker_tells_its_steps() {
    each(|w| {
        let one = Worked::new(w);
        let flow = one.flow();
        assert!(!one.tells_of(&flow, "d2", (1, 1)), "another daemon");
        let unknown = TaskFlowRef {
            task: TaskId::new("nobody"),
            ..flow.clone()
        };
        assert!(!one.tells_of(&unknown, "d1", (1, 1)), "no such task");
        let garbled = record_steps::run(&one.w.env(), &one.store(), "d1", &flow, "{");
        assert!(garbled.is_err());
        assert_eq!(one.stored(), None);
        assert!(one.tells((1, 1)));

        // Its worker is over: what was told last stays, and nobody tells more.
        let unit = UnitId::new(&*one.unit);
        one.w.units.set_state(&unit, UnitState::Done).unwrap();
        assert!(!one.tells((1, 2)), "no session lives");
        assert_eq!(one.told(), Some((1, 1)));
    });
}

#[test]
fn a_new_start_forgets_the_steps_and_takes_none_of_the_earlier_one() {
    each(|w| {
        let one = Worked::new(w);
        let before = one.flow();
        assert!(one.tells((5_000, 7)));
        one.w.run(
            "INSERT INTO step_reports (tenant_id, task_id, repository, number, digest) \
             SELECT tenant_id, task_id, 'repo', 5, digest FROM task_steps",
        );
        // The task goes back to TODO, and its worker is over.
        let units = one.w.units.units().unwrap();
        let missing = vec!["a goal".to_owned()];
        report_not_ready::run(&one.w.env(), &units[0], missing).unwrap();
        let unit = UnitId::new(&*one.unit);
        one.w.units.set_state(&unit, UnitState::Done).unwrap();
        one.w.start_by(&one.task, flow());
        for table in [
            "SELECT count(*) FROM task_steps",
            "SELECT count(*) FROM step_reports",
        ] {
            assert_eq!(one.w.count(table), 0, "{table}");
        }
        assert_ne!(one.flow().digest, before.digest);
        assert!(!one.tells_of(&before, "d1", (9_000, 1)), "an earlier start");
        assert_eq!(one.stored(), None);
        assert!(one.tells((1_000, 1)), "its own clock may be behind");
        // A row of an earlier start that was written late counts for nothing.
        one.w.run("UPDATE task_steps SET digest = 'earlier'");
        assert_eq!(one.stored(), None);
        assert!(one.tells((500, 1)));
    });
}

/// #3062 FR-023: a task's review rounds are those of every journal and start it had.
#[test]
fn the_review_rounds_are_kept_over_journals_and_starts() {
    each(|w| {
        let one = Worked::new(w);
        let flow_of_one = one.flow();
        assert!(one.tells_with(&flow_of_one, "d1", (5_000, 1), Some(1)));
        assert!(one.tells_with(&flow_of_one, "d1", (5_000, 2), Some(2)));
        assert_eq!(one.rounds(), 2, "one journal counts itself once");
        // The journal is lost, and the next one begins anew.
        assert!(one.tells_with(&flow_of_one, "d1", (6_000, 1), Some(1)));
        assert_eq!(one.rounds(), 3);
        assert!(one.tells_with(&flow_of_one, "d1", (6_000, 2), Some(1)));
        assert_eq!(one.rounds(), 3);

        let units = one.w.units.units().unwrap();
        let missing = vec!["a goal".to_owned()];
        report_not_ready::run(&one.w.env(), &units[0], missing).unwrap();
        let unit = UnitId::new(&*one.unit);
        one.w.units.set_state(&unit, UnitState::Done).unwrap();
        one.w.start_by(&one.task, flow());
        assert_eq!(one.stored(), None, "the steps are not the new start's");
        assert!(one.tells_with(&one.flow(), "d1", (1_000, 1), None));
        assert_eq!(one.rounds(), 3);
        assert!(one.tells_with(&one.flow(), "d1", (1_000, 2), Some(1)));
        assert_eq!(one.rounds(), 4);
    });
}

#[test]
fn the_steps_go_with_their_task_and_not_before() {
    each(|w| {
        let one = Worked::new(w);
        assert!(one.tells((1, 1)));
        one.w.run("UPDATE queue_tasks SET phase = 'done'");
        assert_eq!(one.told(), Some((1, 1)), "over, and still there to read");
        one.w.run("DELETE FROM queue_tasks");
        assert_eq!(one.w.count("SELECT count(*) FROM task_steps"), 0);
    });
}

/// FR-014, FR-018: the board shows how far a task is, says that it does not know the steps of one that started,
/// and nothing of one that never did.
#[test]
fn the_board_shows_how_far_each_task_is() {
    each(|w| {
        let waits = w.add("a", "two", None);
        let worked = Worked::new(w);
        let shown = |task: &str| {
            let mut short = worked.store().short().unwrap();
            steps_row(&worked.w.stored(task), &mut short)
        };
        assert_eq!(shown(&waits), None);
        assert_eq!(shown(&worked.task), Some(TaskStepsRow::default()));
        assert!(worked.tells((1_000, 2)));
        let row = shown(&worked.task).unwrap();
        assert_eq!((row.known, row.version.as_deref()), (true, Some("1000.2")));
        let short = worked.stored().unwrap().view.short();
        assert_eq!((row.passed, row.total), (short.passed, short.total));
        assert_eq!(row.standing, short.standing);
        assert!(worked.tells((1_000, 3)));
        let row = shown(&worked.task).unwrap();
        assert_eq!(row.version.as_deref(), Some("1000.3"));
        // What an earlier start did is not that of the present one.
        let other = "UPDATE task_steps SET digest = 'another'";
        worked.w.run(other);
        assert_eq!(shown(&worked.task), Some(TaskStepsRow::default()));
    });
}
