//! The settings of a coordinator (#3247): its values, what its tasks get per project, and what a
//! change of the approval reaches. Only a user changes them.

use std::collections::BTreeSet;

use micold_core::coordination::coordinator::CoordinatorError;
use micold_core::coordination::settings::approval::{preview, ApprovalChange, ApprovalPreview};
use micold_core::coordination::settings::{resolve, Approval, CoordinatorSetting};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::store::CoordinatorStore as _;
use micold_core::platform::client_api::messages::{
    ApprovalConfirmation, CoordinatorRow, CoordinatorSettingRow, CoordinatorSettingsRow,
    SettingInProject,
};

use super::board_store::Loaded;
use super::holds::stored;
use crate::coordination::service::CoordinationService;
use crate::trackers::tokens::TokenFailure;

/// The audit action of a changed value of a coordinator's setting.
pub const COORDINATOR_SETTING_SET: &str = "coordinator.setting_set";

/// Whether `confirm` names the projects that `shown` reaches.
pub(super) fn confirms(confirm: Option<&ApprovalConfirmation>, shown: &ApprovalPreview) -> bool {
    let set = |ids: &[String]| ids.iter().cloned().collect::<BTreeSet<_>>();
    confirm.is_some_and(|c| set(&c.projects) == set(&shown.projects))
}

/// What [`CoordinatorRow::settings`] says of coordinator `id`, which may use `projects`.
pub(super) fn settings_row(
    id: &str,
    projects: &[String],
    loaded: &Loaded,
) -> CoordinatorSettingsRow {
    let own = loaded.settings.get(id).cloned().unwrap_or_default();
    let approval = projects.iter().map(|project| {
        let value = loaded.approval.in_force(id, project);
        SettingInProject {
            project: project.clone(),
            in_force: value.value,
            source: value.source,
        }
    });
    let auto_fix = projects.iter().map(|project| {
        let value = resolve(None, own.auto_fix, None, true);
        SettingInProject {
            project: project.clone(),
            in_force: value.value,
            source: value.source,
        }
    });
    CoordinatorSettingsRow {
        approval: CoordinatorSettingRow {
            value: own.approval,
            projects: approval.collect(),
        },
        auto_fix: CoordinatorSettingRow {
            value: own.auto_fix,
            projects: auto_fix.collect(),
        },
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
            let text = |v: Option<Approval>| v.map_or("none", Approval::as_str);
            let setting = CoordinatorSetting::Approval(value.unwrap_or_default()).name();
            let detail = format!(
                "setting={setting} before={} after={}",
                text(before),
                text(value)
            );
            b.audit(actor, COORDINATOR_SETTING_SET, coordinator, &detail, now);
        })?;
        Ok(match outdated {
            Some(shown) => Err(shown),
            None => Ok(row),
        })
    }

    /// Stub for the red run (T018).
    pub fn set_task_setting(
        &self,
        _actor: &str,
        _task: &str,
        _value: Option<Approval>,
        _confirm: Option<&ApprovalConfirmation>,
    ) -> Result<
        Result<
            (
                micold_core::platform::client_api::messages::TaskRow,
                Option<crate::coordination::messages::Pointer>,
            ),
            ApprovalPreview,
        >,
        micold_core::platform::protocol::messages::CoordinatorCallError,
    > {
        unimplemented!("T020")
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
            // An unknown task reaches nothing.
            ApprovalChange::Task { .. } => {}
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
