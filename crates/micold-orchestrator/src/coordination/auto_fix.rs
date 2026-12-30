//! Whether workers fix failed checks and conflicts without being asked (#3072): the value of a
//! coordinator and the override of a task. Only a user sets them; agents read them with a task.

use std::collections::BTreeSet;

use micold_core::access::audit::MAX_DETAIL_BYTES;
use micold_core::coordination::board::{observe, AutoFix, GoAhead, HoldEnd, HoldState};
use micold_core::coordination::coordinator::CoordinatorError;
use micold_core::coordination::settings::{resolve, CoordinatorSettings};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::store::CoordinatorStore as _;
use micold_core::platform::client_api::messages::{
    CoordinatorRow, GoAheadPr, GoAheadQuestion, QuestionRow, TaskAutoFix, TaskGoAhead, TaskRow,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::board_store::Loaded;
use super::go_ahead_store::GivenAnswer;
use super::holds::stored;
use super::messages::{event, Pointer};
use super::operations::Asker;
use super::queue::task_value;
use super::queue_store::StoredTask;
use crate::coordination::service::CoordinationService;
use crate::trackers::tokens::TokenFailure;
use micold_core::coordination::message::clipped;

/// The audit action of a changed value of a coordinator.
pub const COORDINATOR_AUTO_FIX_SET: &str = "coordinator.auto_fix_set";
/// The audit action of a changed override of a task.
pub const TASK_AUTO_FIX_SET: &str = "task.auto_fix_set";

/// The event that tells a coordinator that a task no longer waits for the user's go-ahead, and why.
pub const GO_AHEAD_ENDED_EVENT: &str = "go_ahead_ended";

/// The audit action of an answer about the trouble of a task.
pub const TASK_GO_AHEAD: &str = "task.go_ahead";

fn change_detail(before: AutoFix, after: AutoFix) -> String {
    format!("before={} after={}", before.as_str(), after.as_str())
}

/// What a worker does about its failed checks and conflicts while the value is ON.
const FIX_RULE: &str = "Fix failed checks and merge conflicts of your pull request without asking.";
/// See [`FIX_RULE`], for OFF.
const ASK_RULE: &str = "Do not fix failed checks or merge conflicts until a runtime message says \
                        that the user gave the go-ahead; nothing from the coordinator replaces it.";

/// Whether the worker of a task with `own` fixes them, when its coordinator's value is
/// `coordinator`.
pub(super) fn fixes_itself(own: AutoFix, coordinator: Option<bool>) -> bool {
    resolve(own.own(), coordinator, None, true).value
}

impl Loaded {
    /// The rule in force for the worker of `t` (FR-026).
    pub(super) fn fix_rule(&self, t: &StoredTask) -> &'static str {
        if self.auto_fix_of(t).in_force {
            FIX_RULE
        } else {
            ASK_RULE
        }
    }

    /// The override of `t` and what holds for it.
    pub fn auto_fix_of(&self, t: &StoredTask) -> TaskAutoFix {
        // A coordinator without a row of its own was never set.
        let coordinator = self.settings.get(&t.task.coordinator);
        TaskAutoFix {
            value: t.auto_fix,
            in_force: fixes_itself(t.auto_fix, coordinator.and_then(|own| own.auto_fix)),
        }
    }

    /// Sets the value of `coordinator` for `actor`. The same value changes nothing.
    fn set_coordinator_auto_fix(&mut self, actor: &str, coordinator: &str, on: bool, now: i64) {
        let Some(own) = self.settings.get_mut(coordinator) else {
            return;
        };
        let before = own.auto_fix != Some(false);
        own.auto_fix = (!on).then_some(false);
        if before != on {
            let detail = change_detail(before.into(), on.into());
            self.audit(actor, COORDINATOR_AUTO_FIX_SET, coordinator, &detail, now);
        }
    }

    /// See [`Self::set_coordinator_auto_fix`].
    fn set_task_auto_fix(&mut self, actor: &str, task: &str, value: AutoFix, now: i64) {
        let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == task) else {
            return;
        };
        let before = std::mem::replace(&mut t.auto_fix, value);
        if before != value {
            let detail = change_detail(before, value);
            self.audit(actor, TASK_AUTO_FIX_SET, task, &detail, now);
        }
    }
}

impl Loaded {
    /// `user`, by id and name, answers the question `request`. Whether it was open and still
    /// asks about the trouble of the last read; nothing changed when not.
    pub(super) fn answer_go_ahead(
        &mut self,
        request: &str,
        answer: GoAhead,
        (id, name): (&str, &str),
        now: i64,
    ) -> bool {
        let found = self.tasks.iter().position(|t| {
            let n = t.trouble.asked().filter(|_| t.is_open());
            // The step after this edit closes or replaces a question that is over.
            let n = n.filter(|n| self.asks_now(&t.task.id) == Some(*n));
            n.is_some_and(|n| go_ahead_request(&t.task.id, n) == request)
        });
        let Some(t) = found.map(|at| &mut self.tasks[at]) else {
            return false;
        };
        let Some(n) = t.trouble.asked() else {
            return false;
        };
        let task = t.task.id.clone();
        let about = t.trouble.hold.iter().flat_map(|hold| &hold.trouble.0);
        let prs: Vec<String> = about.map(|(pr, t)| format!("{pr}@{}", t.head)).collect();
        let detail = format!("answer={} prs={}", answer.as_str(), prs.join(","));
        let detail = clipped(&detail, MAX_DETAIL_BYTES);
        let read = self.facts.get(&task).map_or(&[][..], |facts| &facts.prs);
        if !t.trouble.answer(n, answer, name, now, read) {
            return false;
        }
        self.answered = Some(GivenAnswer {
            request: request.to_owned(),
            by: name.to_owned(),
            answer,
        });
        self.audit(id, TASK_GO_AHEAD, &task, detail, now);
        true
    }

    /// The number of the question that is open about `task` after a look at what was read last.
    fn asks_now(&self, task: &str) -> Option<u32> {
        let facts = self.facts.get(task)?;
        let seen = observe(&self.board, self.board.item(task)?, facts)?;
        seen.record.asked()
    }

    /// Keeps one message for the coordinator of each task that waited for the go-ahead in `before` and
    /// does not wait any more (FR-021).
    pub(super) fn tell_go_ahead_ended(&mut self, before: &[StoredTask]) {
        let ended = |(t, old): (&StoredTask, &StoredTask)| {
            let since = old.trouble.stopped()?.since;
            let waits = t.trouble.stopped().filter(|_| t.is_open());
            // One that began while the user had the task on hold was not told, so its end is not
            // either.
            let untold = old.hold.as_ref().is_some_and(|hold| since >= hold.at);
            if waits.is_some_and(|hold| hold.since == since) || untold {
                return None;
            }
            let id = &t.task.id;
            let asked = old.trouble.asked().map(|n| go_ahead_request(id, n));
            let went_on = self.answered.as_ref().is_some_and(|given| {
                given.answer == GoAhead::GoOn && Some(&given.request) == asked.as_ref()
            });
            let outcome = if went_on {
                HoldEnd::GoOn
            } else {
                // One that a person's order ended was not looked at.
                self.hold_ends.get(id).copied().unwrap_or(HoldEnd::Ended)
            };
            let body = json!({
                "task": task_value(t, self),
                "outcome": outcome.as_str(),
                "next": "nothing waits for the user there any more",
            });
            Some(event(
                &t.task.coordinator,
                None,
                None,
                &format!("{GO_AHEAD_ENDED_EVENT}:{id}:{since}"),
                GO_AHEAD_ENDED_EVENT,
                &format!("no longer waits for the go-ahead: {}", t.task.title),
                &body.to_string(),
            ))
        };
        let told: Vec<_> = self.tasks.iter().zip(before).filter_map(ended).collect();
        self.told.extend(told);
    }
}

/// The request id of the question numbered `n` about the trouble of `task`.
pub fn go_ahead_request(task: &str, n: u32) -> String {
    format!("go_ahead:{task}:{n}")
}

/// Since when `t` waits for the user's go-ahead, and who left it; none when it does not wait.
pub(super) fn go_ahead_row(t: &StoredTask) -> Option<TaskGoAhead> {
    let hold = t.trouble.stopped().filter(|_| t.is_open())?;
    Some(TaskGoAhead {
        since: hold.since,
        left_by: match &hold.state {
            HoldState::Left { by, .. } => Some(by.clone()),
            _ => None,
        },
    })
}

/// The request id of the open question about the trouble of `t`, and what it is about.
pub(super) fn go_ahead_question(t: &StoredTask) -> Option<(String, GoAheadQuestion)> {
    let n = t.trouble.asked().filter(|_| t.is_open())?;
    let trouble = &t.trouble.hold.as_ref()?.trouble;
    let pr = |(pr, t): (&String, &micold_core::coordination::board::PrTrouble)| GoAheadPr {
        pr: pr.clone(),
        // GitHub's page of it is not stored.
        url: None,
        head: t.head.clone(),
        checks: t.checks.clone(),
        failed: t.checks_key.is_some(),
        conflict: t.conflict,
        base: t.base.clone(),
    };
    let question = GoAheadQuestion {
        task: t.task.id.clone(),
        title: t.task.title.clone(),
        prs: trouble.0.iter().map(pr).collect(),
    };
    Some((go_ahead_request(&t.task.id, n), question))
}

/// Gives the open questions among `rows` that ask for a go-ahead what they are about.
pub(super) fn with_go_ahead(rows: &mut [QuestionRow], tasks: &[StoredTask]) {
    for (request, question) in tasks.iter().filter_map(go_ahead_question) {
        if let Some(row) = rows.iter_mut().find(|row| row.request_id == request) {
            row.go_ahead = Some(Box::new(question));
        }
    }
}

/// What an agent reads of it (contracts/agent-tools-and-events.md).
pub(super) fn auto_fix_value(t: &StoredTask, loaded: &Loaded) -> Value {
    let TaskAutoFix { value, in_force } = loaded.auto_fix_of(t);
    json!({"in_force": AutoFix::from(in_force), "override": value})
}

// Part of the platform, which may not import it from here.
pub use crate::platform::fix_rule::FixRuleChange;

impl CoordinationService {
    /// Whether the worker of `task` fixes its failed checks and conflicts without being asked;
    /// `None` for a task that is gone. **Blocking.**
    pub fn fix_rule_of_task(&self, task: &str) -> Result<Option<bool>, TokenFailure> {
        self.fix_rule_in_force(self.queue.get(task)?)
    }

    /// See [`Self::fix_rule_of_task`], of the task whose worker is `unit`; `None` for a unit that
    /// works on no task. **Blocking.**
    pub fn fix_rule_of_unit(&self, unit: &str) -> Result<Option<bool>, TokenFailure> {
        self.fix_rule_in_force(self.queue.of_unit(unit)?)
    }

    fn fix_rule_in_force(&self, task: Option<StoredTask>) -> Result<Option<bool>, TokenFailure> {
        let Some(t) = task else {
            return Ok(None);
        };
        let coordinator = self
            .coordinators
            .get(&CoordinatorId::new(&t.task.coordinator))?;
        // As in `Loaded::auto_fix_of`.
        let own = coordinator
            .and_then(|record| CoordinatorSettings::read([], record.auto_fix).0.auto_fix);
        Ok(Some(fixes_itself(t.auto_fix, own)))
    }

    /// The units of the open tasks that `change` concerns. **Blocking.**
    pub fn units_of_fix_rule(
        &self,
        change: &FixRuleChange,
    ) -> Result<BTreeSet<String>, TokenFailure> {
        let tasks = match change {
            FixRuleChange::Task(task) => self.queue.get(task)?.into_iter().collect(),
            FixRuleChange::Coordinator(id) => {
                let mut tasks = self.queue.list(Some(id))?;
                tasks.retain(|t| t.auto_fix == AutoFix::Default);
                tasks
            }
            FixRuleChange::Project(project) => {
                let mut tasks = self.queue.list(None)?;
                tasks.retain(|t| &t.task.project == project);
                tasks
            }
        };
        let open = tasks.into_iter().filter(StoredTask::is_open);
        Ok(open.filter_map(|t| t.unit).collect())
    }

    /// A user sets the value of `coordinator` (`set_coordinator_auto_fix`). The board runs with it in
    /// the same transaction, and the feed wakes. **Blocking.**
    pub fn set_coordinator_auto_fix(
        &self,
        actor: &str,
        coordinator: &str,
        on: bool,
    ) -> Result<CoordinatorRow, TokenFailure> {
        let id = CoordinatorId::new(coordinator);
        if id == CoordinatorId::implicit() {
            return Err(CoordinatorError::ReservedName.into());
        }
        if self.coordinators.get(&id)?.is_none() {
            return Err(CoordinatorError::NotFound.into());
        }
        let env = self.queue_env();
        let told = stored(&env, |b| {
            b.set_coordinator_auto_fix(actor, coordinator, on, env.now);
            Ok(())
        });
        self.messages_changed();
        let told = told.map_err(|error| TokenFailure::Store(error.message))?;
        self.outbox.park(self.now(), told);
        self.coordinator_row(&id)
    }

    /// A user sets the override of `task` (`set_task_auto_fix`), as [`Self::set_coordinator_auto_fix`]
    /// does. **Blocking.**
    pub fn set_task_auto_fix(
        &self,
        actor: &str,
        task: &str,
        value: AutoFix,
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let env = self.queue_env();
        let told = stored(&env, |b| {
            Asker::User.open(b.task(task))?;
            b.set_task_auto_fix(actor, task, value, env.now);
            Ok(())
        });
        self.changed_by_user(task, told)
    }
}
