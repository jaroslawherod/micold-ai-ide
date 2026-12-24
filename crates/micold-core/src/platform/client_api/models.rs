//! A structured session's model list and resolved model on `/api/ws` (#1737): the wire shape of
//! one listed model, and the tracker an open transcript's relay keeps to tell when either changed.
//! Provider-neutral: the rows come from the agent's report (Claude Code's `initialize` answer
//! today), and the resolved id from what the agent says it runs (`system/init`, an accepted
//! `set_model`); the client parses the version from that id.

use crate::sessions::structured::{ReportedModel, SequencedEvent, StructuredEvent};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One model the agent reported it accepts. No effort support: the effort chip has its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReportedModelRow {
    /// What `set_model` takes (`default`, `sonnet`, ...).
    pub value: String,
    /// Its name for a person, when the agent gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// What it is, when the agent said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl From<&ReportedModel> for ReportedModelRow {
    fn from(m: &ReportedModel) -> Self {
        Self {
            value: m.value.clone(),
            display_name: m.display_name.clone(),
            description: m.description.clone(),
        }
    }
}

/// The session's model state as an open transcript shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelState {
    /// The last reported list; empty when never reported.
    pub models: Vec<ReportedModelRow>,
    /// The full id of the model it runs now.
    pub resolved: Option<String>,
}

/// One open transcript's view of its session's model state.
#[derive(Debug, Default)]
pub struct ModelTracker {
    state: ModelState,
    sent: Option<ModelState>,
}

impl ModelTracker {
    /// Takes in a batch of the session's events. Returns the state when the batch changed it from
    /// the last one returned (the first call returns any non-empty state).
    pub fn observe(&mut self, events: &[SequencedEvent]) -> Option<ModelState> {
        for event in events {
            match &event.event {
                StructuredEvent::CommandsReported { models, .. } => {
                    self.state.models = models.iter().map(ReportedModelRow::from).collect();
                }
                StructuredEvent::Init { model: Some(m), .. }
                | StructuredEvent::ModelChanged { model: m } => {
                    self.state.resolved = Some(m.clone());
                }
                _ => {}
            }
        }
        let empty = self.state == ModelState::default();
        if self.sent.as_ref() == Some(&self.state) || (empty && self.sent.is_none()) {
            return None;
        }
        self.sent = Some(self.state.clone());
        Some(self.state.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::structured::parse_line;
    use serde_json::json;

    fn at(seq: u64, event: StructuredEvent) -> SequencedEvent {
        SequencedEvent { seq, event }
    }

    fn init(model: &str) -> StructuredEvent {
        parse_line(
            &json!({"type":"system","subtype":"init","session_id":"s","model":model}).to_string(),
        )
    }

    fn report(values: &[&str]) -> StructuredEvent {
        StructuredEvent::CommandsReported {
            commands: vec![],
            models: values
                .iter()
                .map(|v| ReportedModel {
                    value: (*v).into(),
                    display_name: Some(v.to_uppercase()),
                    description: None,
                    effort: None,
                })
                .collect(),
        }
    }

    #[test]
    fn nothing_known_is_not_sent() {
        let mut t = ModelTracker::default();
        assert_eq!(t.observe(&[]), None);
        assert_eq!(t.observe(&[at(1, StructuredEvent::InterruptAsked)]), None);
    }

    #[test]
    fn the_resolved_id_comes_from_init_and_from_an_accepted_change() {
        let mut t = ModelTracker::default();
        let s = t
            .observe(&[at(1, init("claude-sonnet-5-5"))])
            .expect("state");
        assert_eq!(s.resolved.as_deref(), Some("claude-sonnet-5-5"));
        assert_eq!(t.observe(&[at(2, StructuredEvent::InterruptAsked)]), None);
        let s = t
            .observe(&[at(
                3,
                StructuredEvent::ModelChanged {
                    model: "claude-sonnet-5-6".into(),
                },
            )])
            .expect("changed");
        assert_eq!(s.resolved.as_deref(), Some("claude-sonnet-5-6"));
    }

    #[test]
    fn the_list_is_the_last_report_without_effort() {
        let mut t = ModelTracker::default();
        let s = t
            .observe(&[at(1, report(&["default", "sonnet"]))])
            .expect("state");
        assert_eq!(
            s.models
                .iter()
                .map(|m| m.value.as_str())
                .collect::<Vec<_>>(),
            ["default", "sonnet"]
        );
        assert_eq!(s.models[0].display_name.as_deref(), Some("DEFAULT"));
        assert_eq!(
            t.observe(&[at(2, report(&["default", "sonnet"]))]),
            None,
            "same list"
        );
        let s = t.observe(&[at(3, report(&["haiku"]))]).expect("a new list");
        assert_eq!(s.models.len(), 1);
    }

    #[test]
    fn the_models_row_round_trips_and_skips_absent_fields() {
        let row = ReportedModelRow {
            value: "opus".into(),
            display_name: None,
            description: None,
        };
        assert_eq!(serde_json::to_value(&row).unwrap(), json!({"value":"opus"}));
    }
}
