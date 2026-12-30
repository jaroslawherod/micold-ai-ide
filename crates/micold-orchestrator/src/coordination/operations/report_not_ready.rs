//! A worker found that its task cannot be planned (`report_not_ready`, #3060 FR-013): the task goes back to
//! TODO with what is missing, and its worker is over.

use micold_core::coordination::board::Phase;
use micold_core::coordination::message::MAX_BODY_BYTES;
use micold_core::coordination::unit::StoredUnit;
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::platform::mcp::tools::MAX_MISSING;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use crate::coordination::board::{change, judged, Projects};
use crate::coordination::board_store::Loaded;
use crate::coordination::holds::worker_may_act;
use crate::coordination::messages::{close_questions_of, event, Pointer};
use crate::coordination::queue::{internal, refusal, QueueEnv};
use crate::coordination::queue_store::StoredTask;

/// The longest text of what is missing, in bytes.
const MAX_TEXT_BYTES: usize = 1024;
/// What the event says beside what is missing, at most: the rest of a message is for that.
const REST_OF_THE_EVENT: usize = 4 * 1024;

/// The task of the worker `unit` lacks `missing`: where it is now, and what that told. Refused while the
/// task is on hold, and once it has a plan. A worker that says it again, as it did not get the answer,
/// gets it.
pub fn run(
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    missing: Vec<String>,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let missing = checked(missing)?;
    let id = unit.record.id.as_str();
    worker_may_act(env.queue, id)?;
    let (sent, pointers, _) = change(env, &Projects::default(), None, |board| {
        let task = board
            .tasks
            .iter()
            .find(|t| t.unit.as_deref() == Some(id))
            .cloned()
            .ok_or_else(|| refusal("not_found", "you work on no task of a queue"))?;
        if !not_begun(board, &task) {
            return Err(refusal(
                "wrong_phase",
                "only a task without a plan is not ready: ask your coordinator with \
                 ask_coordinator, or call report_plan_invalid when the plan does not hold",
            ));
        }
        board.told.push(event(
            &task.task.coordinator,
            Some(id),
            &key(id),
            CoordinatorEvent::NotReady,
            &format!("not ready: {}", task.task.title),
            &json!({
                "task": task.task.id,
                "title": task.task.title,
                "project": task.task.project,
                "missing": missing,
                "next": "have what is missing added to the issue, or to the brief of a new task, \
                         then call start_task; the runtime does not start this task by itself",
            })
            .to_string(),
        ));
        board.not_ready(&task.task.id, missing, env.now);
        Ok(task.task.id)
    })?;
    let (task, pointers) = match judged(env, sent, pointers) {
        Err(refused) if refused.code == "not_found" => match said_before(env, unit)? {
            Some(task) => (task, Vec::new()),
            None => return Err(refused),
        },
        out => out?,
    };
    close_questions_of(&env.message_env(), unit.record.coordinator.as_str(), id)?;
    Ok((
        json!({
            "task": task,
            "phase": Phase::Todo.as_str(),
            "next": "end your turn: your coordinator is told, your unit is closed and your session ends",
        }),
        pointers,
    ))
}

fn key(unit: &str) -> String {
    format!("{}:{unit}", CoordinatorEvent::NotReady.as_str())
}

/// `missing` without blanks around its texts, when it says something and fits into the event.
fn checked(missing: Vec<String>) -> Result<Vec<String>, CoordinatorCallError> {
    let missing: Vec<String> = missing.iter().map(|one| one.trim().to_owned()).collect();
    let fits = |one: &String| !one.is_empty() && one.len() <= MAX_TEXT_BYTES;
    if !(1..=MAX_MISSING).contains(&missing.len()) || !missing.iter().all(fits) {
        return Err(refusal(
            "invalid_argument",
            format!(
                "missing takes 1 to {MAX_MISSING} texts, none blank or over {MAX_TEXT_BYTES} bytes"
            ),
        ));
    }
    if json!(missing).to_string().len() > MAX_BODY_BYTES - REST_OF_THE_EVENT {
        return Err(refusal(
            "too_large",
            "the texts of missing are too long together: say it in fewer words",
        ));
    }
    Ok(missing)
}

/// Whether `task` has no plan yet and no work: it is in PLAN, or in IMPLEMENT without having been there,
/// by the fast path.
fn not_begun(board: &Loaded, task: &StoredTask) -> bool {
    let facts = board.facts.get(&task.task.id);
    let planned = facts.is_none_or(|f| f.plan || f.plan_invalid || !f.prs.is_empty());
    let fast = task.fast_path && task.place_in(Phase::Implement);
    let worked = task.reported_at.is_some() || !task.evidence.0.is_empty();
    !planned && !worked && (task.place_in(Phase::Plan) || fast)
}

/// The task that `unit` said this of before.
fn said_before(
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
) -> Result<Option<String>, CoordinatorCallError> {
    let key = key(unit.record.id.as_str());
    let told = env.messages.list(unit.record.coordinator.as_str());
    let mut told = told.map_err(internal)?.into_iter();
    let told = told.find(|(m, _)| m.message.request_id == key);
    let body = told.and_then(|(m, _)| serde_json::from_str::<Value>(&m.message.body).ok());
    Ok(body.and_then(|body| body["task"].as_str().map(str::to_owned)))
}

#[cfg(test)]
mod tests {
    use micold_core::coordination::board::MoveCause;
    use micold_core::coordination::message::MessageStore as _;
    use micold_core::coordination::unit::{CoordinatorId, NewUnit, UnitState};
    use micold_core::platform::client_api::flow_refusal::FlowRefusal;

    use super::*;
    use crate::coordination::board::PlanOf;
    use crate::coordination::operations::fixtures::{ask, askers, Board};
    use crate::coordination::operations::{
        hold_task, record_plan, report_plan_invalid, run_task_first, start_task,
    };
    use crate::coordination::task_flows_store::FixedFlow;

    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|&text| text.to_owned()).collect()
    }

    impl Board {
        fn stored(&self, task: &str) -> StoredTask {
            self.coordination.queue.get(task).unwrap().unwrap()
        }

        /// What the coordinator was told of tasks that were not ready.
        fn told(&self) -> Vec<Value> {
            let all = self.coordination.messages.list("c1").unwrap().into_iter();
            all.filter(|(m, _)| {
                m.message.event_type.as_deref() == Some(CoordinatorEvent::NotReady.as_str())
            })
            .map(|(m, _)| serde_json::from_str(&m.message.body).unwrap())
            .collect()
        }
    }

    #[test]
    fn a_task_that_is_not_ready_is_back_in_todo_and_its_worker_is_over() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let (task, _) = board.worker("one", "s1");
        ask(&board, "s1", "q1").unwrap();
        run_task_first::run(&env, &askers()[0], &task, &[]).unwrap();
        let capacity = env.queue.capacity().unwrap().of("c1");
        let missing = texts(&[" a goal ", "acceptance \"lines\""]);
        let worker = board.unit("s1");
        let (answer, _) = run(&env, &worker, missing).unwrap();
        assert_eq!(
            (&answer["task"], &answer["phase"]),
            (&json!(task), &json!("todo"))
        );
        let kept = board.stored(&task);
        let missing = texts(&["a goal", "acceptance \"lines\""]);
        assert_eq!(
            kept.flow_refusal,
            Some(FlowRefusal::NotReady {
                missing: missing.clone()
            })
        );
        assert!(kept.held && kept.first.is_none() && kept.unit.is_none());
        assert_eq!((kept.attempt, kept.started_at), (1, None));
        assert_eq!(board.unit("s1").record.state, UnitState::Done);
        assert!(env.queue.capacity().unwrap().of("c1") > capacity);
        let moves = env.queue.entered(Phase::Todo).unwrap();
        assert_eq!(moves.last().unwrap().2, MoveCause::NotReady);
        let told = board.told();
        assert_eq!((told.len(), &told[0]["missing"]), (1, &json!(missing)));
        let questions = board.coordination.messages.list("c1").unwrap();
        let question = questions.iter().find(|(m, _)| m.message.request_id == "q1");
        let gone = question.unwrap().1.asker_gone_at;
        assert!(gone.is_some(), "nobody waits for its answer");

        // The answer was lost: the same again, and nothing twice.
        let again = run(&env, &worker, texts(&["a goal"])).unwrap();
        assert_eq!((again.0, again.1.len()), (answer, 0));
        assert_eq!(board.told().len(), 1);

        // Its coordinator starts it, and nothing is left of what was missing.
        let selected = ["p".to_owned()];
        let mut judge = |_: &str| Ok(FixedFlow::of_a_test());
        let started = start_task::admit(&env, "c1", &selected, &task, false, &mut judge).unwrap();
        assert_eq!(
            (started.flow_refusal, started.held, started.attempt),
            (None, false, 1)
        );
    }

    #[test]
    fn a_task_on_hold_or_with_a_plan_is_refused_and_so_is_a_worker_without_a_task() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let not_ready = |session: &str| {
            let refused = run(&env, &board.unit(session), texts(&["a goal"]));
            refused.unwrap_err().code
        };
        let ((held, _), (_, planned)) = (board.worker("one", "s1"), board.worker("two", "s2"));
        hold_task::run(&env, &askers()[0], &held).unwrap();
        assert_eq!(not_ready("s1"), "on_hold");
        record_plan::run(&env, &planned, "do it").unwrap();
        assert_eq!(not_ready("s2"), "wrong_phase");
        report_plan_invalid::run(&env, PlanOf::Unit(&planned), "it does not hold").unwrap();
        assert_eq!(not_ready("s2"), "wrong_phase", "its next plan is due");
        let alone = NewUnit::new("p", "alone", "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new("c1"))
            .with_session("s3");
        env.units.start_unit(alone).unwrap();
        assert_eq!(not_ready("s3"), "not_found");
        assert!(board.told().is_empty());
    }

    /// D74: the fast path has no plan, so its task is not ready until its worker reported something.
    #[test]
    fn a_task_on_the_fast_path_is_not_ready_until_its_worker_reported() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let ((early, _), (late, reports)) = (
            board.fast_worker("one", "s1"),
            board.fast_worker("two", "s2"),
        );
        assert_eq!(board.shown(&early)["phase"], "implement");
        let (answer, _) = run(&env, &board.unit("s1"), texts(&["a goal"])).unwrap();
        assert_eq!(answer["phase"], "todo");
        crate::coordination::board::reported(&env, &reports, 1_000).unwrap();
        assert_eq!(board.shown(&late)["phase"], "implement");
        let refused = run(&env, &board.unit("s2"), texts(&["a goal"])).unwrap_err();
        assert_eq!(refused.code, "wrong_phase");
        assert_eq!(board.told().len(), 1);
    }

    #[test]
    fn what_is_missing_is_said_and_fits_into_the_event() {
        let ok = |missing: Vec<String>| checked(missing).map_err(|refused| refused.code);
        let long = "x".repeat(MAX_TEXT_BYTES);
        assert_eq!(ok(vec![long.clone(); 11]).unwrap().len(), 11);
        for (missing, code) in [
            (vec![], "invalid_argument"),
            (texts(&["a", " "]), "invalid_argument"),
            (vec!["x".to_owned(); MAX_MISSING + 1], "invalid_argument"),
            (vec![format!("{long}x")], "invalid_argument"),
            (vec![long; MAX_MISSING], "too_large"),
        ] {
            assert_eq!(ok(missing).unwrap_err(), code);
        }
    }
}
