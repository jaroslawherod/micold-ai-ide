//! A daemon tells which steps of a task ran (#3061 FR-002, FR-003): they are stored when it is the one that
//! runs the task's worker, for the task's present start, and when they are later than what is stored.

use micold_core::coordination::task_flow::{TaskContext, TaskFlow, Unusable};
use micold_core::coordination::task_steps::{view, StepsReport, StepsView};
use micold_core::coordination::unit::UnitState;
use micold_core::platform::protocol::messages::TaskFlowRef;

use crate::coordination::queue::QueueEnv;
use crate::coordination::task_flows_store::StoredFlow;
use crate::coordination::task_steps_store::{SqlTaskStepsStore, Told};

/// `daemon` tells `steps` of `flow`, a [`StepsReport`] as JSON. Whether they were stored: what is not
/// from the daemon of the worker, not of the present start or no news is passed over. **Blocking.**
pub fn run(
    env: &QueueEnv<'_>,
    store: &SqlTaskStepsStore,
    daemon: &str,
    flow: &TaskFlowRef,
    steps: &str,
) -> Result<bool, String> {
    let task = flow.task.as_str();
    let (report, told) = told_in(steps)?;
    if !runs_on(env, daemon, task)? {
        return Ok(false);
    }
    let latest = store.latest(task).map_err(|error| error.to_string())?;
    let is_news = latest
        .is_some_and(|(digest, last)| digest == flow.digest && last.is_none_or(|last| last < told));
    if !is_news {
        return Ok(false);
    }
    let stored = env.queue.flows().get(task);
    let stored = stored.map_err(|error| error.to_string())?;
    let Some(stored) = stored.filter(|stored| stored.digest == flow.digest) else {
        return Ok(false);
    };
    let mut view = view_of(&stored, &report)?;
    let before = store.last(task).map_err(|error| error.to_string())?;
    if let Some((digest, began, before)) = before {
        view.carry_rounds(&before, digest == flow.digest && began == told.0);
    }
    let written = store.put(task, &flow.digest, told, &view, env.now);
    written.map_err(|error| error.to_string())
}

fn unusable(why: Unusable) -> String {
    format!("the steps cannot be read: {why}")
}

/// The report in `steps`, and which of a task's reports it is.
pub(super) fn told_in(steps: &str) -> Result<(StepsReport, Told), String> {
    let report = StepsReport::read(steps).map_err(unusable)?;
    let told = i64::try_from(report.began).ok();
    let told = told.zip(i64::try_from(report.changes).ok());
    let told = told.ok_or("the steps were told at no time there is")?;
    Ok((report, told))
}

/// The steps of `flow` as `report` has them.
pub(super) fn view_of(flow: &StoredFlow, report: &StepsReport) -> Result<StepsView, String> {
    let bundle = TaskFlow::read(&flow.bundle).map_err(unusable)?;
    let context = TaskContext::read(&flow.context).map_err(unusable)?;
    view(&bundle, &context, report).map_err(unusable)
}

/// Whether the live session of `task`'s worker is on `daemon`.
fn runs_on(env: &QueueEnv<'_>, daemon: &str, task: &str) -> Result<bool, String> {
    let task = env.queue.get(task).map_err(|error| error.to_string())?;
    let Some(unit) = task.and_then(|task| task.unit) else {
        return Ok(false);
    };
    let units = env.units.units().map_err(|error| error.to_string())?;
    Ok(units.iter().any(|one| {
        one.record.id.as_str() == unit
            && one.record.state == UnitState::Running
            && one.session_id.is_some()
            && one.daemon == daemon
    }))
}
