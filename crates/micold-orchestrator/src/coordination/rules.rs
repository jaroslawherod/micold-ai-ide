//! Implementation rules (#3160): the user's reads and changes of them, and who is told.

use micold_core::coordination::unit::UnitState;
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::fleet::store::{CoordinatorStore as _, UnitStore as _};
use micold_core::platform::client_api::messages::{ImplementationRules, MAX_RULES_BYTES};

use super::messages::{store_event_about, store_worker_event, MessageEnv, Pointer};
use super::queue_store::StoredTask;
use super::service::CoordinationService;
use crate::trackers::tokens::TokenFailure;

/// The audit action of a change.
pub const RULES_SET: &str = "implementation_rules.set";

/// The event a coordinator and a running worker get when the rules of a project change.
pub const RULES_EVENT: &str = "rules_changed";

impl CoordinationService {
    /// The rules of `project`. **Blocking.**
    pub fn implementation_rules(&self, project: &str) -> Result<ImplementationRules, TokenFailure> {
        Ok(self.rules.read(project)?)
    }

    /// Store `text` as the rules of `project` for `actor`, if they are still the version `base`:
    /// whether it was stored, and the rules now. **Blocking.**
    pub fn set_implementation_rules(
        &self,
        actor: &str,
        project: &str,
        text: &str,
        base: &str,
    ) -> Result<(bool, ImplementationRules), TokenFailure> {
        if text.len() > MAX_RULES_BYTES {
            return Err(TokenFailure::Invalid("the rules are longer than 16 KiB"));
        }
        let text = text.trim();
        let changed = self.rules.replace(project, text, base, actor, self.now())?;
        if changed.0 {
            let detail = format!("version={}", changed.1.version);
            self.audit(actor, RULES_SET, project, &detail);
        }
        Ok(changed)
    }

    /// `(project, rules)` of those of `projects` that have rules. One that cannot be read is logged
    /// and left out: a start does not fail over it. **Blocking.**
    pub fn rules_of_projects(&self, projects: &[String]) -> Vec<(String, String)> {
        let read = |project: &String| match self.rules.read(project) {
            Ok(rules) => Some((project.clone(), rules.text)).filter(|(_, text)| !text.is_empty()),
            Err(error) => {
                tracing::warn!(project, %error, "rules not read");
                None
            }
        };
        projects.iter().filter_map(read).collect()
    }

    /// The rules that the worker of `task` starts with; `None` where there are none.
    /// **Blocking.**
    pub fn rules_of_task(&self, task: &str) -> Result<Option<String>, TokenFailure> {
        self.rules_in_force(self.queue.get(task)?)
    }

    /// See [`Self::rules_of_task`], of the task whose worker is `unit`. **Blocking.**
    pub fn rules_of_unit(&self, unit: &str) -> Result<Option<String>, TokenFailure> {
        self.rules_in_force(self.queue.of_unit(unit)?)
    }

    fn rules_in_force(&self, task: Option<StoredTask>) -> Result<Option<String>, TokenFailure> {
        let Some(task) = task else {
            return Ok(None);
        };
        let text = self.rules.read(&task.task.project)?.text;
        Ok(Some(text).filter(|text| !text.is_empty()))
    }

    /// Store a `rules_changed` event for every coordinator that selects `project` and every running
    /// worker of its units; the pointers to type. An event that cannot be stored is logged: the
    /// rules hold all the same, and each next session starts with them. **Blocking.**
    pub fn tell_rules_changed(&self, project: &str) -> Vec<Pointer> {
        let rules = match self.rules.read(project) {
            Ok(rules) => rules,
            Err(error) => {
                tracing::warn!(project, %error, "changed rules not read");
                return Vec::new();
            }
        };
        let env = MessageEnv {
            messages: &*self.messages,
            units: &*self.units,
            now: self.now(),
        };
        let key = format!("rules_changed:{}:{}", rules.version, env.now);
        let subject = "The user changed the implementation rules";
        let body = serde_json::json!({
            "project": project,
            "rules": rules.text,
            "next": "from now on these are the user's rules for tasks of this project (none when \
                     empty): follow them, and put nothing in a brief that goes against them",
        })
        .to_string();
        let mut pointers = Vec::new();
        let mut tell = |coordinator: &str, session: Option<&str>, unit: Option<&str>| {
            let request = format!("{key}:{}", unit.unwrap_or(coordinator));
            let stored = match session {
                Some(session) => store_worker_event(
                    &env,
                    coordinator,
                    session,
                    unit,
                    &request,
                    RULES_EVENT,
                    subject,
                    &body,
                ),
                None => store_event_about(
                    &env,
                    coordinator,
                    unit,
                    &request,
                    CoordinatorEvent::RulesChanged,
                    subject,
                    &body,
                ),
            };
            match stored {
                Ok((_, pointer)) => pointers.extend(pointer),
                Err(error) => {
                    tracing::warn!(project, error = %error.message, "changed rules not told");
                }
            }
        };
        match self.coordinators.list() {
            Ok(all) => {
                for record in all
                    .iter()
                    .filter(|c| c.projects.iter().any(|p| p == project))
                {
                    tell(record.id.as_str(), None, None);
                }
            }
            Err(error) => tracing::warn!(project, %error, "coordinators not read"),
        }
        match self.units.units() {
            Ok(units) => {
                for unit in units
                    .iter()
                    .filter(|u| u.record.project == project && u.record.state == UnitState::Running)
                {
                    if let Some(session) = unit.session_id.as_deref() {
                        tell(
                            unit.record.coordinator.as_str(),
                            Some(session),
                            Some(unit.record.id.as_str()),
                        );
                    }
                }
            }
            Err(error) => tracing::warn!(project, %error, "units not read"),
        }
        pointers
    }
}
