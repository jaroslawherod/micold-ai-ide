//! The settings of a coordinator (#3247): its values, what its tasks get per project, and what a
//! change of the approval reaches. Only a user changes them.

use std::collections::BTreeSet;

use micold_core::coordination::coordinator::CoordinatorError;
use micold_core::coordination::settings::approval::{
    apply, preview, ApprovalChange, ApprovalPreview,
};
use micold_core::coordination::settings::{
    resolve, Approval, CoordinatorSetting, CoordinatorSettings, InForce,
};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::store::CoordinatorStore as _;
use micold_core::platform::client_api::messages::{
    ApprovalConfirmation, CoordinatorRow, CoordinatorSettingRow, CoordinatorSettingsRow,
    SettingInProject, TaskRow,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::board_store::Loaded;
use super::holds::stored;
use super::operations::Asker;
use super::queue::{in_force, internal};
use crate::coordination::messages::Pointer;
use crate::coordination::service::CoordinationService;
use crate::trackers::tokens::TokenFailure;

/// The audit action of a changed value of a coordinator's setting.
pub const COORDINATOR_SETTING_SET: &str = "coordinator.setting_set";

/// The audit action of a changed override of a task.
pub const TASK_SETTING_SET: &str = "task.setting_set";

/// Whether `confirm` names the projects that `shown` reaches and, for a lift, the tasks.
pub(super) fn confirms(confirm: Option<&ApprovalConfirmation>, shown: &ApprovalPreview) -> bool {
    let set = |ids: &[String]| ids.iter().cloned().collect::<BTreeSet<_>>();
    confirm.is_some_and(|c| {
        set(&c.projects) == set(&shown.projects)
            && (!shown.lift || set(&c.tasks) == set(&shown.tasks))
    })
}

/// How the audit log names a value of the approval, or that there is none.
fn approval_text(value: Option<Approval>) -> &'static str {
    value.map_or("none", Approval::as_str)
}

impl Loaded {
    /// Sets `value` at the open task `id` with what follows from it, and audits it. Where that
    /// lets a merge go without approval, or lifts a requirement, `confirm` has to name what is
    /// reached: else nothing changes and this is what it reaches now. `at_ms` dates a
    /// requirement, `now` the audit entry.
    fn set_task_approval(
        &mut self,
        (actor, id): (&str, &str),
        value: Option<Approval>,
        confirm: Option<&ApprovalConfirmation>,
        (at_ms, now): (i64, i64),
    ) -> Option<ApprovalPreview> {
        let change = ApprovalChange::Task {
            task: id.to_owned(),
            value,
        };
        let mut tasks = self.approval_tasks();
        let shown = preview(&change, &tasks, &self.approval);
        if shown.needs_confirm && !confirms(confirm, &shown) {
            return Some(shown);
        }
        let before = self.approval_shown(id).and_then(|s| s.choice);
        let done = apply(&mut tasks, &self.approval, id, value, at_ms);
        if done.changed.is_empty() {
            return None;
        }
        for (t, after) in self.tasks.iter_mut().zip(tasks) {
            if done.changed.contains(&t.task.id) {
                t.settings.approval_required = after.required;
                t.settings.approval_waived = after.waived;
            }
        }
        self.refresh_approvals();
        let mut detail = format!(
            "setting=approval before={} after={}",
            approval_text(before),
            approval_text(value)
        );
        let others = done.changed.iter().filter(|other| *other != id);
        let lifted: Vec<&str> = others.map(String::as_str).collect();
        if done.lift && !lifted.is_empty() {
            detail = format!("{detail} lifted={}", lifted.join(","));
        }
        self.audit(actor, TASK_SETTING_SET, id, &detail, now);
        None
    }
}

/// The values of the pace that `own` holds, each under its setting's name.
pub(super) fn pace_values(
    own: &CoordinatorSettings,
) -> [(&'static str, Option<CoordinatorSetting>); 4] {
    use CoordinatorSetting as Value;
    [
        (
            "max_ci_bounces",
            own.max_ci_bounces.map(Value::MaxCiBounces),
        ),
        ("auto_start", own.auto_start.map(Value::AutoStart)),
        (
            "max_waiting_in_plan",
            own.max_waiting_in_plan.map(Value::MaxWaitingInPlan),
        ),
        (
            "review_reminder_hours",
            own.review_reminder_hours.map(Value::ReviewReminderHours),
        ),
    ]
}

/// Puts `value` of the setting `name` of the pace into `own`; `None` removes it.
fn put_pace(own: &mut CoordinatorSettings, name: &str, value: Option<CoordinatorSetting>) {
    use CoordinatorSetting as Value;
    match (name, value) {
        ("max_ci_bounces", Some(Value::MaxCiBounces(n))) => own.max_ci_bounces = Some(n),
        ("max_ci_bounces", _) => own.max_ci_bounces = None,
        ("auto_start", Some(Value::AutoStart(on))) => own.auto_start = Some(on),
        ("auto_start", _) => own.auto_start = None,
        ("max_waiting_in_plan", Some(Value::MaxWaitingInPlan(n))) => {
            own.max_waiting_in_plan = Some(n);
        }
        ("max_waiting_in_plan", _) => own.max_waiting_in_plan = None,
        ("review_reminder_hours", Some(Value::ReviewReminderHours(n))) => {
            own.review_reminder_hours = Some(n);
        }
        ("review_reminder_hours", _) => own.review_reminder_hours = None,
        _ => {}
    }
}

/// One setting of a coordinator: its `value`, and what `of` gives per project.
fn coordinator_setting<T>(
    value: Option<T>,
    projects: &[String],
    of: impl Fn(&str) -> InForce<T>,
) -> CoordinatorSettingRow<T> {
    let in_project = |project: &String| {
        let shown = in_force(of(project));
        SettingInProject {
            project: project.clone(),
            in_force: shown.in_force,
            source: shown.source,
        }
    };
    CoordinatorSettingRow {
        value,
        projects: projects.iter().map(in_project).collect(),
    }
}

/// What [`CoordinatorRow::settings`] says of coordinator `id`, which may use `projects`.
pub(super) fn settings_row(
    id: &str,
    projects: &[String],
    loaded: &Loaded,
) -> CoordinatorSettingsRow {
    let own = loaded.settings.get(id).cloned().unwrap_or_default();
    let pace = |project: &str| loaded.pace_in_force(id, project);
    CoordinatorSettingsRow {
        approval: coordinator_setting(own.approval, projects, |project| {
            loaded.approval.in_force(id, project)
        }),
        auto_fix: coordinator_setting(own.auto_fix, projects, |_| {
            resolve(None, own.auto_fix, None, true)
        }),
        max_ci_bounces: coordinator_setting(own.max_ci_bounces, projects, |p| {
            pace(p).max_ci_bounces
        }),
        auto_start: coordinator_setting(own.auto_start, projects, |p| pace(p).auto_start),
        max_waiting_in_plan: coordinator_setting(own.max_waiting_in_plan, projects, |p| {
            pace(p).max_waiting_in_plan
        }),
        review_reminder_hours: coordinator_setting(own.review_reminder_hours, projects, |p| {
            pace(p).review_reminder_hours
        }),
    }
}

impl CoordinationService {
    /// Makes `change` to the board's values of `coordinator`: the rules run with it in the same
    /// transaction, and the feed wakes. Refused for `implicit` and an unknown id. **Blocking.**
    pub(super) fn change_coordinator(
        &self,
        coordinator: &str,
        change: impl FnOnce(&mut Loaded, i64),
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
            change(b, env.now);
            Ok(())
        });
        self.messages_changed();
        let told = told.map_err(|error| TokenFailure::Store(error.message))?;
        self.outbox.park(self.now(), told);
        self.coordinator_row(&id)
    }

    /// A user sets or removes the approval of `coordinator` (`set_coordinator_setting`). Where it
    /// lets merges go without approval, `confirm` has to name the projects reached, else nothing
    /// is changed and the inner error is what it reaches now. The caller has checked that the user
    /// may approve. **Blocking.**
    pub fn set_coordinator_setting(
        &self,
        actor: &str,
        coordinator: &str,
        value: Option<Approval>,
        confirm: Option<&ApprovalConfirmation>,
    ) -> Result<Result<CoordinatorRow, ApprovalPreview>, TokenFailure> {
        let mut outdated = None;
        let row = self.change_coordinator(coordinator, |b, now| {
            let own = b.approval.coordinators.get(coordinator);
            let before = own.and_then(|c| c.approval);
            if before == value {
                return;
            }
            let change = ApprovalChange::Coordinator {
                coordinator: coordinator.to_owned(),
                value,
            };
            let shown = preview(&change, &b.approval_tasks(), &b.approval);
            if shown.needs_confirm && !confirms(confirm, &shown) {
                outdated = Some(shown);
                return;
            }
            b.set_approval(coordinator, value);
            let setting = CoordinatorSetting::Approval(value.unwrap_or_default()).name();
            let detail = format!(
                "setting={setting} before={} after={}",
                approval_text(before),
                approval_text(value)
            );
            b.audit(actor, COORDINATOR_SETTING_SET, coordinator, &detail, now);
        })?;
        Ok(match outdated {
            Some(shown) => Err(shown),
            None => Ok(row),
        })
    }

    /// A user sets or removes the own approval of the open task `task` (`set_task_setting`).
    /// Where `confirm` has to name what the change reaches and does not, nothing is changed and
    /// the inner error is what it reaches now. The caller has checked that the user may approve.
    /// **Blocking.**
    pub fn set_task_setting(
        &self,
        actor: &str,
        task: &str,
        value: Option<Approval>,
        confirm: Option<&ApprovalConfirmation>,
    ) -> Result<Result<(TaskRow, Option<Pointer>), ApprovalPreview>, CoordinatorCallError> {
        let env = self.queue_env();
        let mut outdated = None;
        let told = stored(&env, |b| {
            Asker::User.open(b.task(task))?;
            let at = (super::board::wall_ms(), env.now);
            outdated = b.set_task_approval((actor, task), value, confirm, at);
            Ok(())
        });
        let Some(shown) = outdated else {
            return self.changed_by_user(task, told).map(Ok);
        };
        self.messages_changed();
        self.outbox.park(self.now(), told?);
        Ok(Err(shown))
    }

    /// A user sets or removes the value `name` of the pace of `coordinator`
    /// (`set_coordinator_setting`). **Blocking.**
    pub fn set_coordinator_value(
        &self,
        actor: &str,
        coordinator: &str,
        name: &str,
        value: Option<CoordinatorSetting>,
    ) -> Result<CoordinatorRow, TokenFailure> {
        let mut changed = false;
        let row = self.change_coordinator(coordinator, |b, now| {
            let Some(own) = b.settings.get_mut(coordinator) else {
                return;
            };
            let held = |own: &CoordinatorSettings| {
                let found = pace_values(own).into_iter().find(|(n, _)| *n == name);
                found.and_then(|(_, value)| value)
            };
            let before = held(own);
            put_pace(own, name, value);
            if held(own) == before {
                return;
            }
            changed = true;
            let text = |value: Option<CoordinatorSetting>| {
                value.map_or("none".into(), CoordinatorSetting::value_text)
            };
            let detail = format!(
                "setting={name} before={} after={}",
                text(before),
                text(value)
            );
            b.audit(actor, COORDINATOR_SETTING_SET, coordinator, &detail, now);
        })?;
        if changed {
            let bumped = self.queue_env().queue.bump_capacity();
            bumped.map_err(|error| TokenFailure::Store(error.to_string()))?;
            self.messages_changed();
        }
        Ok(row)
    }

    /// A user sets or removes the own limit of failed attempts of the open task `task`
    /// (`set_task_setting`). **Blocking.**
    pub fn set_task_max_ci_bounces(
        &self,
        actor: &str,
        task: &str,
        value: Option<u32>,
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let env = self.queue_env();
        let mut changed = false;
        let told = stored(&env, |b| {
            Asker::User.open(b.task(task))?;
            let Some(t) = b.tasks.iter_mut().find(|t| t.task.id == task) else {
                return Ok(());
            };
            let before = std::mem::replace(&mut t.settings.max_ci_bounces, value);
            if before != value {
                changed = true;
                let text = |v: Option<u32>| v.map_or("none".to_owned(), |v| v.to_string());
                let detail = format!(
                    "setting=max_ci_bounces before={} after={}",
                    text(before),
                    text(value)
                );
                b.audit(actor, TASK_SETTING_SET, task, &detail, env.now);
            }
            Ok(())
        });
        if changed && told.is_ok() {
            env.queue.bump_capacity().map_err(internal)?;
        }
        self.changed_by_user(task, told)
    }

    /// What `change` reaches as the values are now (`preview_approval`); nothing is changed.
    /// **Blocking.**
    pub fn preview_approval(
        &self,
        change: &ApprovalChange,
    ) -> Result<ApprovalPreview, TokenFailure> {
        let loaded = self.loaded_values()?;
        let values = &loaded.approval;
        match change {
            ApprovalChange::Task { task, .. } => match loaded.task(task) {
                None => return Err(TokenFailure::UnknownTask),
                Some(task) if !task.is_open() => return Err(TokenFailure::TaskFinished),
                Some(_) => {}
            },
            ApprovalChange::Coordinator { coordinator, .. }
            | ApprovalChange::Projects { coordinator, .. } => {
                if !values.coordinators.contains_key(coordinator) {
                    return Err(TokenFailure::UnknownCoordinator);
                }
            }
            ApprovalChange::Project { project, .. } => {
                if !values.projects.contains_key(project) {
                    return Err(TokenFailure::UnknownProject);
                }
            }
        }
        Ok(preview(change, &loaded.approval_tasks(), values))
    }

    /// The board as stored, for the values of the settings. **Blocking.**
    pub(super) fn loaded_values(&self) -> Result<Loaded, TokenFailure> {
        let loaded = self.queue.board(&[]);
        loaded.map_err(|error| TokenFailure::Store(error.to_string()))
    }
}
