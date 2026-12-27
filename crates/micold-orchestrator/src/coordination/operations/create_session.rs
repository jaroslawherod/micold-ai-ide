//! Give a prompt to the session that a worker of a coordinator has (`create_session`), on another
//! model or effort where the call names one.

use std::sync::Arc;

use micold_core::coordination::coordinator::{NamedPicks, SessionPicks};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::daemon_instance::worker_settings::{choice, NotTheProjects};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use super::workers::{api, running, session_place, session_refusal, unit_ref, Workers};
use crate::coordination::coordinator_calls::{args_of, key_of, resolve_unit, text_arg, CallerRole};
use crate::coordination::daemons::{PickModel, SendPrompt};
use crate::coordination::placing::row_of;
use crate::coordination::queue::refusal;
use crate::coordination::service::CoordinationService;
use crate::coordination::{worker_diagnostics, worker_settings};
use crate::workspaces::projects_store::ProjectRow;

/// Send `prompt` to the worker of `id` that `target` names, on `named`. **Blocking.**
pub fn run(
    host: &(impl SendPrompt + PickModel + ?Sized),
    handle: &Handle,
    workers: Workers<'_>,
    id: &CoordinatorId,
    target: &str,
    prompt: &str,
    named: NamedPicks,
) -> Result<Value, CoordinatorCallError> {
    let unit = running(workers.named(id, target)?)?;
    workers.awake(&unit)?;
    let snapshot = handle.block_on(host.list());
    let (session, _, _) = session_place(&snapshot, &unit, workers.lost)?;
    let daemon = &unit.daemon;
    let (sets_model, sets_effort) = (named.model.is_some(), named.effort.is_some());
    let (model, effort) = SessionPicks {
        model: named.model.unwrap_or_default(),
        effort: named.effort.unwrap_or_default(),
    }
    .to_stored();
    if sets_model {
        handle
            .block_on(host.set_model(daemon, &session, model.as_deref()))
            .map_err(api)?;
    }
    if sets_effort {
        handle
            .block_on(host.set_effort(daemon, &session, effort.as_deref()))
            .map_err(api)?;
    }
    handle
        .block_on(host.send_prompt(daemon, &session, prompt))
        .map_err(session_refusal)?;
    Ok(json!({ "ref": unit_ref(workers.projects, &unit), "session": session }))
}

pub(crate) fn project_value(refused: NotTheProjects) -> CoordinatorCallError {
    let NotTheProjects {
        setting,
        value,
        named,
    } = refused;
    refusal(
        "project_value",
        format!(
            "a user confirmed the {setting} {value} for the workers of this project, so nothing was \
             started on {named}: leave {setting} out, or propose another one for the project with \
             propose_worker_setting"
        ),
    )
}

/// The model, the effort and `structured` that a call's `args` name.
pub(crate) fn named_picks(
    args: &serde_json::Value,
) -> Result<(NamedPicks, Option<bool>), CoordinatorCallError> {
    let Some(args) = args.as_object() else {
        return Ok(Default::default());
    };
    let given = micold_core::platform::mcp::tools::session_parameters(args)
        .map_err(|e| refusal("invalid_argument", e.message))?;
    let named = NamedPicks {
        model: given.model,
        effort: given.effort,
    };
    Ok((named, given.structured))
}

/// Refuse a `create_session` that names another model or effort than the project of its worker has
/// (#2996 FR-020). It gives a prompt to a session that is there and keeps what it has, so
/// `structured` changes nothing. A call that is not in order is left to the tool.
pub(crate) async fn keeps_project_value(
    coordination: &Arc<CoordinationService>,
    rows: &[ProjectRow],
    caller: &CallerRole,
    args: &str,
) -> Result<(), CoordinatorCallError> {
    let Ok(args) = args_of(args) else {
        return Ok(());
    };
    let Ok((named, _)) = named_picks(&args) else {
        return Ok(());
    };
    if named == NamedPicks::default() {
        return Ok(());
    }
    let Ok(reference) = text_arg(&args, "ref") else {
        return Ok(());
    };
    let rows = rows.to_vec();
    let (reference, caller) = (reference.to_owned(), caller.clone());
    let unit = worker_diagnostics::blocking(coordination, move |coordination| {
        let project_of = |named: &str| row_of(&rows, named).map(key_of);
        let tool = "create_session";
        Ok(resolve_unit(&*coordination.units, &caller, tool, &reference, &project_of).ok())
    });
    let Some(unit) = unit.await? else {
        return Ok(());
    };
    let confirmed = worker_settings::for_start(coordination, Some(&unit.record.project)).await?;
    let kept = choice(named, None, confirmed.as_ref(), &SessionPicks::default());
    kept.map(drop).map_err(project_value)
}

#[cfg(test)]
mod tests {
    use futures_util::future::FutureExt;

    use super::*;
    use crate::coordination::daemons::Answer;
    use crate::coordination::operations::fixtures::{askers, Board, Typist};
    use crate::coordination::operations::hold_task;

    impl PickModel for Typist {
        fn set_model<'a>(
            &'a self,
            _: &'a str,
            session: &'a str,
            model: Option<&'a str>,
        ) -> Answer<'a, ()> {
            self.note(format!("{session} on {}", model.unwrap_or("the default")));
            async { Ok(()) }.boxed()
        }

        fn set_effort<'a>(&'a self, _: &'a str, _: &'a str, _: Option<&'a str>) -> Answer<'a, ()> {
            unreachable!("no effort is named")
        }
    }

    #[test]
    fn a_prompt_goes_out_on_the_named_model_and_never_to_a_task_on_hold() {
        let board = Board::new();
        let (task, _) = board.worker("one", "s1");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (host, id) = (Typist::new("s1"), CoordinatorId::new("c1"));
        let ask = |args: Value| {
            let (named, _) = named_picks(&args).unwrap();
            board.workers(|w| run(&host, runtime.handle(), w, &id, "s1", "go", named))
        };
        ask(json!({ "model": "sonnet" })).unwrap();
        assert_eq!(host.typed(), ["s1 on sonnet", "s1: go"]);
        hold_task::run(&board.coordination.queue_env(), &askers()[1], &task).unwrap();
        assert_eq!(ask(json!({})).unwrap_err().code, "on_hold");
        assert_eq!(host.typed().len(), 2, "nothing more was sent");
    }
}
